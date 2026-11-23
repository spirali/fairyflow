//! The document as the console language sees it: a private working copy.

use ff2_core::Calls;
use ff2_core::PropKey;
use ff2_core::ids::is_available_for_new_name;
use ff2_core::timeline::{
    EditContext, add_cue, born_here, delete_cue, edit_properties, put_key, value_at,
};
use ff2_core::track::Value as TrackValue;
use ff2_core::{
    Document, Ease, Element, ElementId, ElementKind, IdAllocator, Key, Lifetime, Op, OpError, Part,
    Placement, Property, Ratio, ResolvedScene, Scene, SceneId, SegmentId, Track, Transform,
    WorkingDocument, evaluate_with,
};
use ff2_project::random::new_scene_id;
use ff2_raster::RenderContext;
use pyo3::exceptions::{PyLookupError, PySyntaxError, PyValueError};
use pyo3::prelude::*;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[pyclass]
pub struct ConsoleDocument {
    working: WorkingDocument,
    /// The document as the command started, to keep fallbacks honest when it ends.
    before: Document,
    current: SceneId,
    selection: Vec<ElementId>,
    copy_history: Vec<(SceneId, SceneId)>,
    /// Image elements to open once the command has succeeded.
    edits: Vec<(SceneId, ElementId)>,
    /// Files this command created, deleted if it fails.
    created: Vec<std::path::PathBuf>,
    context: Arc<RenderContext>,
    /// The Python functions expressions may call.
    calls: Arc<crate::calls::PyCalls>,
    /// Scenes evaluated since the last edit.
    evaluated: Mutex<HashMap<SceneId, Arc<ResolvedScene>>>,
    playhead: (usize, f64),
    start_playhead: (usize, f64),
    record: bool,
    /// The editor clipboard as the command starts, and the one it sets, as `Clip` JSON.
    clipboard_in: Option<String>,
    clipboard_out: Option<String>,
    /// `force=True` was given where regenerating would break references (feature 023).
    allow_break: bool,
}

fn py_error(error: OpError) -> PyErr {
    match error {
        OpError::UnknownScene(_) | OpError::UnknownElement(_) => {
            PyLookupError::new_err(error.to_string())
        }
        other => PyValueError::new_err(other.to_string()),
    }
}

fn value_error(error: impl ToString) -> PyErr {
    PyValueError::new_err(error.to_string())
}

fn coord(value: f64) -> PyResult<ff2_core::Coord> {
    ff2_core::Coord::from_f64(value).map_err(value_error)
}

fn scene_id(text: &str) -> PyResult<SceneId> {
    SceneId::parse(text).map_err(|_| PyLookupError::new_err(format!("no scene with ID {text}")))
}

fn fade_side(side: &str) -> PyResult<ff2_core::timeline::FadeSide> {
    match side {
        "in" => Ok(ff2_core::timeline::FadeSide::In),
        "out" => Ok(ff2_core::timeline::FadeSide::Out),
        _ => Err(PyValueError::new_err(format!("unknown fade side {side}"))),
    }
}

fn element_id(text: &str) -> PyResult<ElementId> {
    ElementId::parse(text).map_err(|_| PyLookupError::new_err(format!("no element with ID {text}")))
}

fn check_new_name(name: Option<&str>) -> PyResult<()> {
    match name {
        Some(name) if !is_available_for_new_name(name) => {
            Err(py_error(OpError::InvalidName(name.to_string())))
        }
        _ => Ok(()),
    }
}

fn prop_key(name: &str) -> PyResult<PropKey> {
    PropKey::ALL
        .into_iter()
        .find(|k| k.name() == name)
        .ok_or_else(|| PyValueError::new_err(format!("unknown property {name}")))
}

/// A refused expression as the error the console shows: a `SyntaxError` with the position for
/// text that does not parse, otherwise a `ValueError` naming the problem.
fn check_error(text: &str, error: ff2_core::expr::scope::CheckError) -> PyErr {
    let message = format!("{} (at position {})", error.message, error.start);
    if error.unknown_name || error.message.contains("cannot be") || error.message.contains("is a ")
    {
        return PyValueError::new_err(message);
    }
    PySyntaxError::new_err((
        message,
        ("<expression>", 1, error.start + 1, text.to_string()),
    ))
}

fn property(name: &str) -> PyResult<Property> {
    Property::ALL
        .into_iter()
        .find(|p| p.name() == name)
        .ok_or_else(|| PyValueError::new_err(format!("{name} cannot be animated")))
}

fn easing(name: &str) -> PyResult<Ease> {
    let text = name.replace('-', "_");
    serde_json::from_value(Value::String(text))
        .map_err(|_| PyValueError::new_err(format!("unknown easing \"{name}\"")))
}

fn track_value(property: Property, value: &Value) -> PyResult<TrackValue> {
    if property == Property::Shape {
        let shape: ff2_core::Shape = serde_json::from_value(value.clone()).map_err(value_error)?;
        return Ok(TrackValue::Shape(Arc::new(shape)));
    }
    if property.is_color() {
        let text = value
            .as_str()
            .ok_or_else(|| PyValueError::new_err(format!("{} needs a color", property.name())))?;
        return ff2_core::ColorRef::parse(text)
            .map(TrackValue::Color)
            .map_err(value_error);
    }
    let number = value
        .as_f64()
        .ok_or_else(|| PyValueError::new_err(format!("{} needs a number", property.name())))?;
    Ratio::from_f64(number)
        .map(TrackValue::Number)
        .map_err(value_error)
}

/// A shape passed through `map`: positions by the whole transform, handles by
/// its linear part, rounded to stored coordinates.
fn mapped_shape(shape: &ff2_core::Shape, map: kurbo::Affine) -> PyResult<ff2_core::Shape> {
    let origin = map * kurbo::Point::ORIGIN;
    let vector = |(x, y): (ff2_core::Coord, ff2_core::Coord)| -> PyResult<(ff2_core::Coord, ff2_core::Coord)> {
        let p = map * kurbo::Point::new(x.to_f64(), y.to_f64()) - origin;
        Ok((coord(p.x)?, coord(p.y)?))
    };
    let nodes = shape
        .nodes()
        .iter()
        .map(|n| {
            let p = map * n.point();
            Ok(ff2_core::Node::new(
                (coord(p.x)?, coord(p.y)?),
                n.in_handle().map(vector).transpose()?,
                n.out_handle().map(vector).transpose()?,
                n.is_smooth(),
            ))
        })
        .collect::<PyResult<Vec<_>>>()?;
    Ok(ff2_core::Shape::new(nodes, shape.is_closed()))
}

fn parse_object(json: &str) -> PyResult<Map<String, Value>> {
    match serde_json::from_str(json).map_err(value_error)? {
        Value::Object(object) => Ok(object),
        _ => Err(PyValueError::new_err("expected an object")),
    }
}

fn part(tag: Option<String>, lines: Option<(u32, u32)>) -> PyResult<Part> {
    match (tag, lines) {
        (Some(tag), _) => Ok(Part::Tag(tag)),
        (None, Some((first, last))) => Ok(Part::Lines(first, last)),
        (None, None) => Err(PyValueError::new_err("expected a tag or lines")),
    }
}

impl ConsoleDocument {
    pub fn new(
        document: Document,
        allocator: IdAllocator,
        current: SceneId,
        selection: Vec<ElementId>,
        context: Arc<RenderContext>,
        playhead: (usize, f64),
        record: bool,
    ) -> ConsoleDocument {
        ConsoleDocument {
            before: document.clone(),
            working: WorkingDocument::new(document, allocator),
            current,
            selection,
            copy_history: Vec::new(),
            edits: Vec::new(),
            created: Vec::new(),
            context,
            calls: Arc::default(),
            evaluated: Mutex::new(HashMap::new()),
            playhead,
            start_playhead: playhead,
            record,
            clipboard_in: None,
            clipboard_out: None,
            allow_break: false,
        }
    }

    /// Gives the command the functions its expressions may call.
    pub fn with_calls(mut self, calls: Arc<crate::calls::PyCalls>) -> ConsoleDocument {
        self.calls = calls;
        self
    }

    /// The top-level elements `ids` of `scene`, in that order, for a generator's output. Fails
    /// naming the first that is missing or inside another element.
    pub fn top_level(&self, scene: &SceneId, ids: &[String]) -> Result<Vec<Element>, String> {
        let scene = self
            .working
            .document()
            .scene(scene)
            .ok_or_else(|| format!("no scene with ID {scene}"))?;
        ids.iter()
            .map(|id| {
                scene
                    .elements()
                    .iter()
                    .find(|e| e.id().as_str() == id)
                    .cloned()
                    .ok_or_else(|| {
                        format!(
                            "c.add() took {id}, which is inside another element; add the outermost element"
                        )
                    })
            })
            .collect()
    }

    /// The files the command created.
    pub fn take_created(&mut self) -> Vec<std::path::PathBuf> {
        std::mem::take(&mut self.created)
    }

    /// Gives the command the editor clipboard as it is when the command starts.
    pub fn with_clipboard(mut self, clipboard: Option<String>) -> ConsoleDocument {
        self.clipboard_in = clipboard;
        self
    }

    /// The clipboard the command set, if it set one.
    pub fn take_clipboard_out(&mut self) -> Option<String> {
        self.clipboard_out.take()
    }

    /// The image elements the command asked to open.
    pub fn take_edits(&mut self) -> Vec<(SceneId, ElementId)> {
        std::mem::take(&mut self.edits)
    }

    /// Whether the command was told to go ahead where regenerating breaks references.
    pub fn break_allowed(&self) -> bool {
        self.allow_break
    }

    /// Where the command left the playhead, if it moved it.
    pub fn moved_playhead(&self) -> Option<(usize, f64)> {
        (self.playhead != self.start_playhead).then_some(self.playhead)
    }

    fn edit_context<'a>(&'a self, resolved: Option<&'a ResolvedScene>) -> EditContext<'a> {
        EditContext {
            playhead: self.playhead,
            record: self.record,
            defaults: &self.working.document().settings().defaults,
            colors: &self.working.document().settings().colors,
            preview: false,
            resolved,
        }
    }

    fn apply_all(&mut self, ops: Vec<Op>) -> PyResult<()> {
        for op in ops {
            self.apply(op)?;
        }
        Ok(())
    }

    /// Applies changes to the numbers a placement stores, under the editing rules.
    fn edit_values(
        &mut self,
        scene: &SceneId,
        edits: Vec<(ElementId, Property, TrackValue)>,
    ) -> PyResult<()> {
        let resolved = self.resolved(scene)?;
        let context = self.edit_context(Some(&resolved));
        let edit = edit_properties(self.scene(scene)?, &edits, context).map_err(py_error)?;
        self.apply_all(edit.ops)?;
        if let Some(ms) = edit.moved_ms.filter(|_| *scene == self.current) {
            self.playhead.1 = f64::from(ms);
            self.evaluated.lock().unwrap().clear();
        }
        Ok(())
    }

    /// A row or column places its children, so moving one is refused with the reason.
    fn refuse_in_run(&self, scene: &SceneId, id: &ElementId) -> PyResult<()> {
        let in_run = self
            .scene(scene)?
            .locate(id)
            .and_then(|(parent, _)| parent)
            .is_some_and(|parent| parent.kind().lays_out());
        if in_run {
            return Err(py_error(OpError::PlacementInStack));
        }
        Ok(())
    }

    /// Before a group's width or height is keyed: an unsized axis is fixed at its size now, and a
    /// relative size is refused, as it cannot be animated.
    fn fix_group_size(
        &mut self,
        scene: &SceneId,
        id: &ElementId,
        property: Property,
    ) -> PyResult<()> {
        let ElementKind::Group(group) = self
            .scene(scene)?
            .element(id)
            .map(Element::kind)
            .cloned()
            .ok_or_else(|| PyValueError::new_err(format!("no element {id}")))?
        else {
            return Ok(());
        };
        let length = if property == Property::W {
            group.w()
        } else {
            group.h()
        };
        if length.is_some() {
            return Ok(());
        }
        let resolved = self.resolved(scene)?;
        let Some(shown) = resolved.get(id) else {
            return Ok(());
        };
        let size = if property == Property::W {
            shown.local_bounds.w
        } else {
            shown.local_bounds.h
        };
        let now = Some(coord(size)?);
        let (w, h) = if property == Property::W {
            (now, group.h())
        } else {
            (group.w(), now)
        };
        self.apply(Op::SetElementKind {
            scene: scene.clone(),
            id: id.clone(),
            kind: ElementKind::Group(group.with_size(w, h)),
        })
    }

    /// The transform from a path's stored nodes to the slide: its own coordinates, or for a
    /// pinned path the similarity of research R-02 first.
    fn shape_frame(&self, scene: &SceneId, id: &ElementId) -> PyResult<kurbo::Affine> {
        let resolved = self.resolved(scene)?;
        let element = resolved
            .get(id)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let t = element.transform;
        let world = kurbo::Affine::new([t.a, t.b, t.c, t.d, t.e, t.f]);
        match &element.kind {
            ff2_core::ResolvedKind::Path {
                ends: Some(ends), ..
            } if ends.pinned => {
                let scene_value = self.scene(scene)?;
                let stored_element = scene_value
                    .element(id)
                    .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
                let shape = ff2_core::timeline::value_at(
                    scene_value,
                    stored_element,
                    Property::Shape,
                    resolved.at,
                    &[],
                );
                let shape = shape
                    .as_shape()
                    .ok_or_else(|| PyValueError::new_err(format!("{id} has no nodes")))?;
                let point = |n: &ff2_core::Node| kurbo::Point::new(n.x().to_f64(), n.y().to_f64());
                let nodes = shape.nodes();
                let frame = ff2_core::path_end::stored_frame(
                    (point(&nodes[0]), point(&nodes[nodes.len() - 1])),
                    (
                        kurbo::Point::new(ends.chord.0.0, ends.chord.0.1),
                        kurbo::Point::new(ends.chord.1.0, ends.chord.1.1),
                    ),
                )
                .ok_or_else(|| {
                    PyValueError::new_err(format!(
                        "{id} has no length, so its nodes cannot be placed"
                    ))
                })?;
                Ok(world * frame)
            }
            ff2_core::ResolvedKind::Path { .. } => Ok(world),
            _ => Err(PyValueError::new_err(format!("{id} has no nodes"))),
        }
    }

    /// An expression that this command broke keeps the value it had (R-11).
    fn refresh_fallbacks(&mut self) {
        // Only scenes the command changed can have broken an expression.
        let mut scenes: Vec<SceneId> = Vec::new();
        for op in self.working.ops() {
            if let Some(scene) = op.scene()
                && !scenes.contains(scene)
            {
                scenes.push(scene.clone());
            }
        }
        for scene in scenes {
            let at = self.at_for(&scene);
            let ops = ff2_core::expr::edit::refresh_fallbacks(
                &self.before,
                self.working.document(),
                &scene,
                at,
                &*self.context,
            );
            for op in ops {
                let _ = self.working.apply(op);
            }
        }
        self.evaluated.lock().unwrap().clear();
    }

    /// The collected ops, allocator state and history copies.
    pub fn finish(&mut self) -> (Vec<Op>, IdAllocator, Vec<(SceneId, SceneId)>) {
        self.refresh_fallbacks();
        let placeholder =
            WorkingDocument::new(self.working.document().clone(), IdAllocator::default());
        let working = std::mem::replace(&mut self.working, placeholder);
        let (ops, allocator) = working.finish();
        (ops, allocator, std::mem::take(&mut self.copy_history))
    }

    fn scene(&self, id: &SceneId) -> PyResult<&Scene> {
        self.working
            .document()
            .scene(id)
            .ok_or_else(|| PyLookupError::new_err(format!("no scene with ID {id}")))
    }

    fn find(&self, scene: &str, id: &str) -> PyResult<&Element> {
        self.scene(&scene_id(scene)?)?
            .element(&element_id(id)?)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))
    }

    fn apply(&mut self, op: Op) -> PyResult<()> {
        self.working.apply(op).map_err(py_error)?;
        self.evaluated.lock().unwrap().clear();
        Ok(())
    }

    fn scene_position(&self, id: &SceneId) -> PyResult<usize> {
        self.working
            .document()
            .scenes()
            .iter()
            .position(|s| s.id() == id)
            .ok_or_else(|| PyLookupError::new_err(format!("no scene with ID {id}")))
    }

    /// The scene's geometry, evaluated at most once between edits.
    fn resolved(&self, scene: &SceneId) -> PyResult<Arc<ResolvedScene>> {
        if let Some(found) = self.evaluated.lock().unwrap().get(scene) {
            return Ok(found.clone());
        }
        let target = self.scene(scene)?;
        let (segment, ms) = if *scene == self.current {
            self.playhead
        } else {
            (0, 0.0)
        };
        let resolved = Arc::new(evaluate_with(
            target,
            self.working.document().settings(),
            segment,
            ms,
            &*self.context,
            &*self.calls,
            &self.working.document().place_for(target),
        ));
        self.evaluated
            .lock()
            .unwrap()
            .insert(scene.clone(), resolved.clone());
        Ok(resolved)
    }

    /// The moment an edit in this scene happens at.
    fn at_for(&self, scene: &SceneId) -> (usize, f64) {
        if *scene == self.current {
            self.playhead
        } else {
            (0, 0.0)
        }
    }

    fn position_is_animated(&self, scene: &SceneId, id: &ElementId) -> PyResult<bool> {
        let element = self
            .scene(scene)?
            .element(id)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        Ok(self.record
            || element.track(Property::X).is_some()
            || element.track(Property::Y).is_some())
    }

    fn move_animated(
        &mut self,
        scene: &SceneId,
        id: &ElementId,
        local_dx: f64,
        local_dy: f64,
    ) -> PyResult<()> {
        let at = self.at_for(scene);
        let target = self.scene(scene)?;
        let element = target
            .element(id)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let slot = |p| {
            value_at(
                target,
                element,
                p,
                at,
                &self.working.document().settings().colors,
            )
            .as_number()
            .unwrap_or_default()
        };
        let number = |value: f64| {
            Ratio::from_f64(value)
                .map(TrackValue::Number)
                .map_err(value_error)
        };
        let mut edits = Vec::new();
        if local_dx != 0.0 {
            edits.push((
                id.clone(),
                Property::X,
                number(slot(Property::X) + local_dx)?,
            ));
        }
        if local_dy != 0.0 {
            edits.push((
                id.clone(),
                Property::Y,
                number(slot(Property::Y) + local_dy)?,
            ));
        }
        self.edit_values(scene, edits)
    }

    fn insert_at(
        &mut self,
        scene: &SceneId,
        parent: Option<ElementId>,
        index: Option<usize>,
        element: Element,
    ) -> PyResult<()> {
        let target = self.scene(scene)?;
        let index = match (&parent, index) {
            (_, Some(index)) => index,
            (None, None) => target.elements().len(),
            (Some(id), None) => target.element(id).map_or(0, |e| e.children().len()),
        };
        self.apply(Op::InsertElement {
            scene: scene.clone(),
            parent,
            index,
            element,
        })
    }
}

#[pymethods]
impl ConsoleDocument {
    /// Lets this command go ahead where regenerating a component would break references
    /// (`force=True`).
    fn allow_break(&mut self) {
        self.allow_break = true;
    }

    /// The name of the component `id` is inside of, if it is inside one.
    fn inside_component(&self, scene: &str, id: &str) -> PyResult<Option<String>> {
        let scene = self.scene(&scene_id(scene)?)?;
        let id = element_id(id)?;
        let mut at = id;
        while let Some((Some(parent), _)) = scene.locate(&at) {
            if matches!(parent.kind(), ElementKind::Component(_)) {
                return Ok(Some(parent.name().to_string()));
            }
            at = parent.id().clone();
        }
        Ok(None)
    }

    /// The editor clipboard as `Clip` JSON: what this command copied, else what was there.
    fn clipboard(&self) -> Option<String> {
        self.clipboard_out
            .clone()
            .or_else(|| self.clipboard_in.clone())
    }

    /// Replaces the editor clipboard when the command succeeds.
    fn set_clipboard(&mut self, clip: String) {
        self.clipboard_out = Some(clip);
    }

    fn current_scene(&self) -> String {
        self.current.to_string()
    }

    fn selection(&self) -> Vec<String> {
        self.selection.iter().map(ToString::to_string).collect()
    }

    fn op_count(&self) -> usize {
        self.working.ops().len()
    }

    fn set_read_only(&mut self, read_only: bool) {
        self.working.set_read_only(read_only);
    }

    fn resolution(&self) -> (u32, u32) {
        self.working.document().settings().resolution
    }

    /// The project's own editor settings, as `{extension: [program, args...]}` JSON.
    fn editors(&self) -> PyResult<String> {
        serde_json::to_string(&self.working.document().settings().editors).map_err(value_error)
    }

    /// Replaces the editor settings from `{extension: program or [program, args...]}` JSON.
    fn set_editors(&mut self, json: &str) -> PyResult<()> {
        let raw: std::collections::BTreeMap<String, serde_json::Value> =
            serde_json::from_str(json).map_err(value_error)?;
        let mut editors = std::collections::BTreeMap::new();
        for (key, value) in raw {
            let extension = ff2_core::model::normalize_extension(&key)
                .ok_or_else(|| value_error(format!("\"{key}\" is not a file extension")))?;
            let program: Vec<String> = match value {
                serde_json::Value::String(name) => vec![name],
                serde_json::Value::Array(items) => items
                    .into_iter()
                    .map(|item| item.as_str().map(str::to_string))
                    .collect::<Option<_>>()
                    .ok_or_else(|| {
                        value_error(format!("the program for .{extension} must be text"))
                    })?,
                _ => {
                    return Err(value_error(format!(
                        "the program for .{extension} must be a name or a list"
                    )));
                }
            };
            if program.first().is_none_or(String::is_empty) {
                return Err(value_error(format!(
                    "the program for .{extension} is empty"
                )));
            }
            editors.insert(extension, program);
        }
        let mut settings = self.working.document().settings().clone();
        if settings.editors == editors {
            return Ok(());
        }
        settings.editors = editors;
        self.apply(Op::SetProjectSettings { settings })
    }

    /// The project's defaults, as `{name: value}` JSON: the shape defaults, the complete styles
    /// new text and code get, and the project colors.
    fn defaults_json(&self) -> String {
        let settings = self.working.document().settings();
        let defaults = &settings.defaults;
        let style_json = |style: &ff2_core::TextStyle| {
            serde_json::json!({
                "font": style.font,
                "size": style.size.to_f64(),
                "weight": style.weight,
                "italic": style.italic,
                "color": style.color.to_string(),
            })
        };
        let (code_style, theme) = defaults.code_style();
        let mut code = style_json(&code_style);
        code["theme"] = theme.into();
        let colors: serde_json::Map<String, Value> = settings
            .colors
            .iter()
            .map(|(name, color)| (name.clone(), color.to_string().into()))
            .collect();
        serde_json::json!({
            "background": defaults.background.to_string(),
            "text": style_json(&defaults.text_style()),
            "code": code,
            "colors": colors,
            "fill": defaults.fill.to_string(),
            "stroke": defaults.stroke.as_ref().map(|c| c.to_string()),
            "stroke_width": defaults.stroke_width.to_f64(),
            "corner_radius": defaults.corner_radius.to_f64(),
        })
        .to_string()
    }

    fn scene_ids(&self) -> Vec<String> {
        self.working
            .document()
            .scenes()
            .iter()
            .map(|s| s.id().to_string())
            .collect()
    }

    fn scene_name(&self, scene: &str) -> PyResult<String> {
        Ok(self.scene(&scene_id(scene)?)?.name().to_string())
    }

    /// The top-level elements of a scene.
    fn element_ids(&self, scene: &str) -> PyResult<Vec<String>> {
        Ok(self
            .scene(&scene_id(scene)?)?
            .elements()
            .iter()
            .map(|e| e.id().to_string())
            .collect())
    }

    /// Every element of a scene, however deeply nested.
    fn all_element_ids(&self, scene: &str) -> PyResult<Vec<String>> {
        let mut ids = Vec::new();
        self.scene(&scene_id(scene)?)?
            .walk(&mut |e| ids.push(e.id().to_string()));
        Ok(ids)
    }

    fn element_names(&self, scene: &str) -> PyResult<Vec<(String, String)>> {
        let mut names = Vec::new();
        self.scene(&scene_id(scene)?)?.walk(&mut |e| {
            names.push((e.name().to_string(), e.id().to_string()));
        });
        Ok(names)
    }

    /// The element at a dotted path of names from the top level, such as `card.box`.
    fn element_by_path(&self, scene: &str, path: &str) -> PyResult<Option<String>> {
        let scene = self.scene(&scene_id(scene)?)?;
        let mut level = scene.elements();
        let mut found = None;
        for name in path.split('.') {
            let Some(next) = level.iter().find(|e| e.name() == name) else {
                return Ok(None);
            };
            level = next.children();
            found = Some(next);
        }
        Ok(found.map(|e| e.id().to_string()))
    }

    /// Every element called `name` anywhere in the scene, with its path, in tree order.
    fn elements_named(&self, scene: &str, name: &str) -> PyResult<Vec<(String, String)>> {
        let scene = self.scene(&scene_id(scene)?)?;
        let mut found = Vec::new();
        let mut path = Vec::new();
        fn visit(
            elements: &[Element],
            name: &str,
            path: &mut Vec<String>,
            found: &mut Vec<(String, String)>,
        ) {
            for element in elements {
                path.push(element.name().to_string());
                if element.name() == name {
                    found.push((element.id().to_string(), path.join(".")));
                }
                visit(element.children(), name, path, found);
                path.pop();
            }
        }
        visit(scene.elements(), name, &mut path, &mut found);
        Ok(found)
    }

    /// The path of names from the top level to an element.
    fn path_of(&self, scene: &str, id: &str) -> PyResult<String> {
        let scene = self.scene(&scene_id(scene)?)?;
        let target = element_id(id)?;
        if scene.element(&target).is_none() {
            return Err(PyLookupError::new_err(format!("no element with ID {id}")));
        }
        let mut names = Vec::new();
        let mut cursor = target;
        while let Some((parent, _)) = scene.locate(&cursor) {
            names.push(
                scene
                    .element(&cursor)
                    .map(|e| e.name().to_string())
                    .unwrap_or_default(),
            );
            match parent {
                Some(p) => cursor = p.id().clone(),
                None => break,
            }
        }
        names.reverse();
        Ok(names.join("."))
    }

    /// An element's own fields as JSON, without its children.
    fn element_json(&self, scene: &str, id: &str) -> PyResult<String> {
        let element = self.find(scene, id)?.clone().with_children(Vec::new());
        serde_json::to_string(&element).map_err(value_error)
    }

    fn children(&self, scene: &str, id: &str) -> PyResult<Vec<String>> {
        Ok(self
            .find(scene, id)?
            .children()
            .iter()
            .map(|c| c.id().to_string())
            .collect())
    }

    /// The containing element and the position within it.
    fn locate(&self, scene: &str, id: &str) -> PyResult<(Option<String>, usize)> {
        let target = element_id(id)?;
        let (parent, index) = self
            .scene(&scene_id(scene)?)?
            .locate(&target)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        Ok((parent.map(|p| p.id().to_string()), index))
    }

    /// Merges `changes` into an element's fields. A null removes a field.
    fn set_fields(&mut self, scene: &str, id: &str, changes: &str) -> PyResult<()> {
        let element = self.find(scene, id)?;
        let mut fields = match serde_json::to_value(element.kind()).map_err(value_error)? {
            Value::Object(object) => object,
            _ => unreachable!("a kind is always an object"),
        };
        for (key, value) in parse_object(changes)? {
            if value.is_null() {
                fields.remove(&key);
            } else {
                fields.insert(key, value);
            }
        }
        let kind: ElementKind =
            serde_json::from_value(Value::Object(fields)).map_err(value_error)?;
        self.apply(Op::SetElementKind {
            scene: scene_id(scene)?,
            id: element_id(id)?,
            kind,
        })
    }

    /// Merges `changes` into an element's scale, rotation, opacity and pivot.
    fn set_transform(&mut self, scene: &str, id: &str, changes: &str) -> PyResult<()> {
        let element = self.find(scene, id)?;
        let mut fields = match serde_json::to_value(element.transform()).map_err(value_error)? {
            Value::Object(object) => object,
            _ => unreachable!("a transform is always an object"),
        };
        for (key, value) in parse_object(changes)? {
            if value.is_null() {
                fields.remove(&key);
            } else {
                fields.insert(key, value);
            }
        }
        let transform: Transform =
            serde_json::from_value(Value::Object(fields)).map_err(value_error)?;
        self.apply(Op::SetTransform {
            scene: scene_id(scene)?,
            id: element_id(id)?,
            transform,
        })
    }

    /// Replaces how an element is placed, from `{"x", "y"}` or `{"at": {...}}` JSON.
    fn set_placement(&mut self, scene: &str, id: &str, placement: &str) -> PyResult<()> {
        let placement: Placement = serde_json::from_str(placement).map_err(value_error)?;
        self.apply(Op::SetPlacement {
            scene: scene_id(scene)?,
            id: element_id(id)?,
            placement,
        })
    }

    /// Adds an element from its JSON fields and returns its ID.
    #[pyo3(signature = (scene, fields, name=None, parent=None, index=None))]
    fn insert(
        &mut self,
        scene: &str,
        fields: &str,
        name: Option<String>,
        parent: Option<String>,
        index: Option<usize>,
    ) -> PyResult<String> {
        check_new_name(name.as_deref())?;
        let scene = scene_id(scene)?;
        let mut object = parse_object(fields)?;
        // A new text or code element copies every style member it is not given from the
        // project defaults, once (feature 015, R-03).
        fill_style(&mut object, &self.working.document().settings().defaults);
        let kind: ElementKind =
            serde_json::from_value(Value::Object(object.clone())).map_err(value_error)?;
        let id = self
            .working
            .next_element_id(&scene, kind.id_prefix())
            .map_err(py_error)?;
        object.insert("id".to_string(), Value::String(id.to_string()));
        let element: Element =
            serde_json::from_value(Value::Object(object)).map_err(value_error)?;
        let parent = parent.as_deref().map(element_id).transpose()?;
        self.insert_at(&scene, parent, index, element)?;
        if let Some(name) = name {
            self.apply(Op::RenameElement {
                scene,
                id: id.clone(),
                name,
            })?;
        }
        Ok(id.to_string())
    }

    /// Copies an element next to the original, sharing its drawing files, and returns the copy's
    /// ID.
    fn duplicate_element(&mut self, scene: &str, id: &str) -> PyResult<String> {
        let clip = self.copy_snapshot(scene, vec![id.to_string()])?;
        let (ids, _) = self.instantiate_into(scene, &clip, None, None, "share", false, true)?;
        Ok(ids.into_iter().next().expect("one root gives one copy"))
    }

    /// A snapshot of the elements `ids` as a clip, in JSON. Roots inside other roots are dropped.
    fn copy_snapshot(&self, scene: &str, ids: Vec<String>) -> PyResult<String> {
        let scene_value = scene_id(scene)?;
        let ids = ids
            .iter()
            .map(|id| element_id(id))
            .collect::<PyResult<Vec<_>>>()?;
        let resolved = self.resolved(&scene_value)?;
        let clip = ff2_core::copy::snapshot(self.scene(&scene_value)?, &ids, &*resolved)
            .map_err(py_error)?;
        serde_json::to_string(&clip).map_err(value_error)
    }

    /// Inserts the copies of a clip into `scene` and returns their IDs and the report text.
    /// They go at `index` and after it in `parent` (the end of `parent`, or of the top level,
    /// without `index`). With `after_source` each goes right after its own source instead, in
    /// the source's parent, and `parent` and `index` are ignored. `drawings` is "copy" or
    /// "share".
    #[pyo3(signature = (scene, clip, parent=None, index=None, drawings="copy", keep_names=true, after_source=false))]
    #[allow(clippy::too_many_arguments)]
    fn instantiate_into(
        &mut self,
        scene: &str,
        clip: &str,
        parent: Option<String>,
        index: Option<usize>,
        drawings: &str,
        keep_names: bool,
        after_source: bool,
    ) -> PyResult<(Vec<String>, String)> {
        use ff2_core::copy::{CopyOptions, DrawingsChoice};
        let clip: ff2_core::copy::Clip = serde_json::from_str(clip).map_err(value_error)?;
        let scene_value = scene_id(scene)?;
        let parent = parent.as_deref().map(element_id).transpose()?;
        let drawings = match drawings {
            "copy" => DrawingsChoice::Copy,
            "share" => DrawingsChoice::Share,
            other => {
                return Err(PyValueError::new_err(format!(
                    "drawings must be \"copy\" or \"share\", not {other:?}"
                )));
            }
        };
        let target = self.scene(&scene_value)?.clone();
        let mut options = CopyOptions::new(scene_value.clone());
        options.drawings = drawings;
        options.keep_names = keep_names;
        options.in_place = after_source;
        if !after_source && let Some(parent) = &parent {
            let element = target
                .element(parent)
                .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {parent}")))?;
            if !element.kind().can_have_children() {
                return Err(py_error(OpError::CannotHaveChildren(
                    element.kind().name().to_string(),
                )));
            }
            let resolved = self.resolved(&scene_value)?;
            options.parent_origin = resolved
                .get(parent)
                .map_or((0.0, 0.0), |e| e.transform.apply(0.0, 0.0));
            options.parent = Some(parent.clone());
        }
        let working = &mut self.working;
        let mut next = |prefix: &str| working.next_element_id(&scene_value, prefix);
        let mut made =
            ff2_core::copy::instantiate(&clip, &target, &mut next, &options).map_err(py_error)?;
        if !made.drawing_paths.is_empty() {
            let mut copies = Vec::new();
            for path in &made.drawing_paths {
                copies.push(self.copy_drawing_file(path)?);
            }
            ff2_core::copy::rewrite_drawing_paths(&mut made.roots, &copies);
        }
        let ids: Vec<String> = made.roots.iter().map(|r| r.id().to_string()).collect();
        for (offset, element) in made.roots.into_iter().enumerate() {
            if after_source {
                let source = clip.roots[offset].element.id().clone();
                let (source_parent, source_index) = self
                    .scene(&scene_value)?
                    .locate(&source)
                    .map(|(p, i)| (p.map(|p| p.id().clone()), i))
                    .ok_or_else(|| {
                        PyLookupError::new_err(format!("no element with ID {source}"))
                    })?;
                self.insert_at(&scene_value, source_parent, Some(source_index + 1), element)?;
            } else {
                let at = index.map(|i| i + offset);
                self.insert_at(&scene_value, parent.clone(), at, element)?;
            }
        }
        Ok((ids, made.report.to_string()))
    }

    /// Copies a drawing's `.kra` file to the first free `name2.kra`, `name3.kra`, ... beside it,
    /// and returns the new project path. A command that fails removes the copy.
    fn copy_drawing_file(&mut self, path: &str) -> PyResult<String> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let source = ff2_raster::image_cache::image_file(&self.context, path);
        if !source.is_file() {
            return Err(PyValueError::new_err(format!("{path} does not exist")));
        }
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let (stem, extension) = name.rsplit_once('.').unwrap_or((name, "kra"));
        let base = match stem.trim_end_matches(|c: char| c.is_ascii_digit()) {
            "" => stem,
            trimmed => trimmed,
        };
        let temporary = source.with_file_name(format!(
            ".copy-{}-{}.{extension}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::copy(&source, &temporary).map_err(|e| {
            pyo3::exceptions::PyOSError::new_err(format!("could not copy {path}: {e}"))
        })?;
        let claimed = ff2_server::assets::claim_first_free(
            &self.context,
            |n| {
                let file = format!("{base}{}.{extension}", n + 1);
                if folder.is_empty() {
                    file
                } else {
                    format!("{folder}/{file}")
                }
            },
            &temporary,
        );
        let _ = std::fs::remove_file(&temporary);
        let created = claimed.map_err(pyo3::exceptions::PyOSError::new_err)?;
        self.created
            .push(ff2_raster::image_cache::image_file(&self.context, &created));
        Ok(created)
    }

    #[pyo3(signature = (scene, id, parent=None, index=None))]
    fn reparent(
        &mut self,
        scene: &str,
        id: &str,
        parent: Option<String>,
        index: Option<usize>,
    ) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let parent = parent.as_deref().map(element_id).transpose()?;
        let index = match index {
            Some(index) => index,
            None => match &parent {
                None => self.scene(&scene_value)?.elements().len(),
                Some(target) => self
                    .scene(&scene_value)?
                    .element(target)
                    .map_or(0, |e| e.children().len()),
            },
        };
        self.apply(Op::ReparentElement {
            scene: scene_value,
            id: element_id(id)?,
            parent,
            index,
        })
    }

    /// The box around an element on the slide, as `(x, y, w, h)`.
    fn bounds(&self, scene: &str, id: &str) -> PyResult<(f64, f64, f64, f64)> {
        let id_value = element_id(id)?;
        let b = self
            .resolved(&scene_id(scene)?)?
            .bounds_of(&id_value)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        Ok((b.x, b.y, b.w, b.h))
    }

    /// How many slide pixels one unit of an element's own width and height covers, as `(x, y)`:
    /// the stretch of its transform, which turning does not change.
    fn size_scale(&self, scene: &str, id: &str) -> PyResult<(f64, f64)> {
        let id_value = element_id(id)?;
        let resolved = self.resolved(&scene_id(scene)?)?;
        let transform = resolved
            .get(&id_value)
            .map(|e| e.transform)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        Ok((
            transform.a.hypot(transform.b),
            transform.c.hypot(transform.d),
        ))
    }

    /// An element's content box, in its own coordinates.
    fn local_bounds(&self, scene: &str, id: &str) -> PyResult<(f64, f64, f64, f64)> {
        let id_value = element_id(id)?;
        let resolved = self.resolved(&scene_id(scene)?)?;
        resolved
            .get(&id_value)
            .map(|e| {
                let b = e.local_bounds;
                (b.x, b.y, b.w, b.h)
            })
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))
    }

    /// Where a component's port is on the slide, now.
    fn port_point(&self, scene: &str, id: &str, name: &str) -> PyResult<(f64, f64)> {
        use ff2_core::{Anchor, PortAt};
        let scene_value = scene_id(scene)?;
        let id_value = element_id(id)?;
        let found = self.scene(&scene_value)?;
        let element = found
            .element(&id_value)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let ElementKind::Component(component) = element.kind() else {
            return Err(PyValueError::new_err(format!(
                "{} is not a component",
                element.name()
            )));
        };
        let port = component.ports.iter().find(|p| p.name == name).ok_or_else(|| {
            PyLookupError::new_err(format!("{} has no port {name:?}", element.name()))
        })?;
        let resolved = self.resolved(&scene_value)?;
        let place = |target: &ElementId, fx: f64, fy: f64| -> PyResult<(f64, f64)> {
            let current = resolved
                .get(target)
                .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {target}")))?;
            let b = current.local_bounds;
            Ok(current.transform.apply(b.x + fx * b.w, b.y + fy * b.h))
        };
        match &port.at {
            PortAt::Point { at: (x, y) } => {
                let current = resolved
                    .get(&id_value)
                    .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
                Ok(current.transform.apply(x.to_f64(), y.to_f64()))
            }
            PortAt::Anchor { child, anchor } => {
                let mut at = element;
                for step in child {
                    at = at
                        .children()
                        .iter()
                        .find(|c| c.name() == step)
                        .ok_or_else(|| {
                            PyLookupError::new_err(format!("port {name} names a missing child"))
                        })?;
                }
                let (fx, fy) = match anchor {
                    Anchor::Left => (0.0, 0.5),
                    Anchor::Right => (1.0, 0.5),
                    Anchor::Top => (0.5, 0.0),
                    Anchor::Bottom => (0.5, 1.0),
                    Anchor::TopLeft => (0.0, 0.0),
                    Anchor::TopRight => (1.0, 0.0),
                    Anchor::BottomLeft => (0.0, 1.0),
                    Anchor::BottomRight => (1.0, 1.0),
                    Anchor::Fraction(fx, fy) => (fx.to_f64(), fy.to_f64()),
                    _ => (0.5, 0.5),
                };
                place(at.id(), fx, fy)
            }
        }
    }

    /// The position `x` and `y` report, on the slide.
    fn position(&self, scene: &str, id: &str) -> PyResult<(f64, f64)> {
        let id_value = element_id(id)?;
        let resolved = self.resolved(&scene_id(scene)?)?;
        resolved
            .get(&id_value)
            .map(|e| e.slide_position())
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))
    }

    /// An element's shape at the playhead, on the slide, as JSON.
    fn shape_on_slide(&self, scene: &str, id: &str) -> PyResult<String> {
        let (scene_value, id_value) = (scene_id(scene)?, element_id(id)?);
        let element = self.find(scene, id)?;
        let at = self.at_for(&scene_value);
        let current = value_at(self.scene(&scene_value)?, element, Property::Shape, at, &[]);
        let shape = current
            .as_shape()
            .ok_or_else(|| PyValueError::new_err(format!("{id} has no nodes")))?;
        let frame = self.shape_frame(&scene_value, &id_value)?;
        serde_json::to_string(&mapped_shape(shape, frame)?).map_err(value_error)
    }

    /// A shape given on the slide, in an element's shape frame, as JSON.
    fn shape_from_slide(&self, scene: &str, id: &str, shape: &str) -> PyResult<String> {
        let (scene_value, id_value) = (scene_id(scene)?, element_id(id)?);
        let shape: ff2_core::Shape = serde_json::from_str(shape).map_err(value_error)?;
        let frame = self.shape_frame(&scene_value, &id_value)?;
        let local = mapped_shape(&shape, frame.inverse())?;
        serde_json::to_string(&local).map_err(value_error)
    }

    /// Changes an element's shape, given on the slide, under the editing rules. On a pinned path,
    /// a moved first or last node moves that end and the other nodes stay put (FR-007a).
    fn set_shape(&mut self, scene: &str, id: &str, shape: &str) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let element = self.find(scene, id)?.clone();
        if let ff2_core::ElementKind::Path(path) = element.kind()
            && path.is_pinned()
        {
            let on_slide: ff2_core::Shape = serde_json::from_str(shape).map_err(value_error)?;
            let current: ff2_core::Shape =
                serde_json::from_str(&self.shape_on_slide(scene, id)?).map_err(value_error)?;
            let point = |s: &ff2_core::Shape, i: usize| {
                let n = &s.nodes()[i];
                (n.x().to_f64(), n.y().to_f64())
            };
            let count = current.nodes().len();
            let moved = on_slide.nodes().len() == count
                && [0, count - 1].iter().any(|&i| {
                    let (a, b) = (point(&on_slide, i), point(&current, i));
                    (a.0 - b.0).hypot(a.1 - b.1) > 0.005
                });
            if moved {
                let resolved = self.resolved(&scene_value)?;
                let ops = ff2_core::timeline::move_pinned_nodes(
                    self.scene(&scene_value)?,
                    &element,
                    &resolved,
                    &on_slide,
                )
                .map_err(py_error)?;
                return self.apply_all(ops);
            }
        }
        let local = self.shape_from_slide(scene, id, shape)?;
        let local: ff2_core::Shape = serde_json::from_str(&local).map_err(value_error)?;
        self.edit_values(
            &scene_id(scene)?,
            vec![(
                element_id(id)?,
                Property::Shape,
                TrackValue::Shape(Arc::new(local)),
            )],
        )
    }

    /// Adds a node on `segment` at `t` in the shape and every shape key.
    fn insert_node(&mut self, scene: &str, id: &str, segment: usize, t: f64) -> PyResult<()> {
        let element = self.find(scene, id)?.clone();
        let ops =
            ff2_core::timeline::insert_node(self.scene(&scene_id(scene)?)?, &element, segment, t)
                .map_err(py_error)?;
        self.apply_all(ops)
    }

    /// Removes node `index` from the shape and every shape key.
    fn delete_node(&mut self, scene: &str, id: &str, index: usize) -> PyResult<()> {
        let element = self.find(scene, id)?.clone();
        let ops = ff2_core::timeline::delete_node(self.scene(&scene_id(scene)?)?, &element, index)
            .map_err(py_error)?;
        self.apply_all(ops)
    }

    /// Unpins a path: drops its end and bakes the current mapping into its nodes (feature 012).
    fn unpin(&mut self, scene: &str, id: &str) -> PyResult<()> {
        let element = self.find(scene, id)?.clone();
        let scene_value = scene_id(scene)?;
        let resolved = self.resolved(&scene_value)?;
        let ops = ff2_core::timeline::unpin(self.scene(&scene_value)?, &element, &resolved)
            .map_err(py_error)?;
        self.apply_all(ops)
    }

    /// An open path's resolved start and end on the slide, after clipping.
    fn arrow_points(&self, scene: &str, id: &str) -> PyResult<((f64, f64), (f64, f64))> {
        let id_value = element_id(id)?;
        let resolved = self.resolved(&scene_id(scene)?)?;
        let element = resolved
            .get(&id_value)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let ff2_core::ResolvedKind::Path {
            ends: Some(ends), ..
        } = &element.kind
        else {
            return Err(PyValueError::new_err(format!("{id} is not an open path")));
        };
        let t = element.transform;
        Ok((
            t.apply(ends.start.0, ends.start.1),
            t.apply(ends.end.0, ends.end.1),
        ))
    }

    /// A point on the slide in the coordinates of an element's parent.
    fn slide_to_parent(&self, scene: &str, id: &str, x: f64, y: f64) -> PyResult<(f64, f64)> {
        let id_value = element_id(id)?;
        let resolved = self.resolved(&scene_id(scene)?)?;
        let element = resolved
            .get(&id_value)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        Ok(resolved
            .parent_transform(element)
            .inverse()
            .map_or((x, y), |i| i.apply(x, y)))
    }

    /// An element's evaluated position in its parent.
    fn local_position(&self, scene: &str, id: &str) -> PyResult<(f64, f64)> {
        let id_value = element_id(id)?;
        let resolved = self.resolved(&scene_id(scene)?)?;
        resolved
            .get(&id_value)
            .map(|e| (e.local.x, e.local.y))
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))
    }

    /// The box of a tag or of some lines on the slide, or `None` if absent.
    #[pyo3(signature = (scene, id, tag=None, lines=None))]
    fn part_bounds(
        &self,
        scene: &str,
        id: &str,
        tag: Option<String>,
        lines: Option<(u32, u32)>,
    ) -> PyResult<Option<(f64, f64, f64, f64)>> {
        let id_value = element_id(id)?;
        let wanted = part(tag, lines)?;
        Ok(self
            .resolved(&scene_id(scene)?)?
            .part_bounds(&id_value, &wanted)
            .map(|b| (b.x, b.y, b.w, b.h)))
    }

    fn tag_baseline(&self, scene: &str, id: &str, tag: &str) -> PyResult<Option<(f64, f64)>> {
        let id_value = element_id(id)?;
        Ok(self
            .resolved(&scene_id(scene)?)?
            .tag_baseline(&id_value, tag))
    }

    /// The segments of a scene, as `(cue, milliseconds)`.
    fn segments(&self, scene: &str) -> PyResult<Vec<(Option<String>, u32)>> {
        let target = self.scene(&scene_id(scene)?)?;
        Ok(target
            .segments()
            .iter()
            .zip(target.durations())
            .map(|(s, duration)| (s.cue().map(str::to_string), duration))
            .collect())
    }

    fn playhead(&self) -> (usize, f64) {
        self.playhead
    }

    fn set_playhead(&mut self, index: usize, ms: f64) -> PyResult<()> {
        let scene = self.scene(&self.current)?;
        if index >= scene.segments().len() {
            return Err(PyValueError::new_err(format!(
                "this scene has only {} segments",
                scene.segments().len()
            )));
        }
        let duration = f64::from(scene.durations()[index]);
        self.playhead = (index, ms.clamp(0.0, duration));
        self.evaluated.lock().unwrap().clear();
        Ok(())
    }

    #[pyo3(signature = (name=None))]
    fn add_cue(&mut self, name: Option<String>) -> PyResult<()> {
        let current = self.current.clone();
        let scene = self.scene(&current)?;
        let (index, ms) = self.playhead;
        let edit = add_cue(
            scene,
            &self.working.document().settings().colors,
            index,
            ms,
            name,
        )
        .map_err(py_error)?;
        self.apply_all(edit.ops)?;
        if let Some(new) = edit.moved_to {
            let position = self.scene(&current)?.segment_index(&new).unwrap_or(index);
            self.playhead = (position, 0.0);
            self.evaluated.lock().unwrap().clear();
        }
        Ok(())
    }

    /// Inserts (`insert`) or removes time at `ms` into segment `index`, both defaulting to the
    /// playhead, as one change. Returns whether anything changed.
    #[pyo3(signature = (scene, insert, amount_ms, index=None, ms=None))]
    fn change_time(
        &mut self,
        scene: &str,
        insert: bool,
        amount_ms: f64,
        index: Option<usize>,
        ms: Option<f64>,
    ) -> PyResult<bool> {
        let scene_value = scene_id(scene)?;
        let target = self.scene(&scene_value)?;
        let (playhead_index, playhead_ms) = self.at_for(&scene_value);
        let index = index.unwrap_or(playhead_index);
        if index >= target.segments().len() {
            return Err(PyValueError::new_err("that segment does not exist"));
        }
        let at = ms.unwrap_or(playhead_ms);
        let ops = if insert {
            ff2_core::timeline::insert_time(
                target,
                &self.working.document().settings().colors,
                index,
                at,
                amount_ms,
            )
        } else {
            ff2_core::timeline::remove_time(target, index, at, amount_ms)
        }
        .map_err(py_error)?;
        let changed = !ops.is_empty();
        self.apply_all(ops)?;
        Ok(changed)
    }

    /// Adds an empty segment at the end of the scene.
    fn append_segment(&mut self, scene: &str) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let target = self.scene(&scene_value)?;
        let last = target.segments().len() - 1;
        let at = f64::from(target.durations()[last]);
        let edit = add_cue(
            target,
            &self.working.document().settings().colors,
            last,
            at,
            None,
        )
        .map_err(py_error)?;
        self.apply_all(edit.ops)
    }

    fn delete_cue(&mut self, scene: &str, index: usize) -> PyResult<()> {
        let ops = delete_cue(self.scene(&scene_id(scene)?)?, index).map_err(py_error)?;
        self.apply_all(ops)
    }

    #[pyo3(signature = (scene, index, name=None))]
    fn rename_cue(&mut self, scene: &str, index: usize, name: Option<String>) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let id = self
            .scene(&scene_value)?
            .segments()
            .get(index)
            .ok_or_else(|| PyLookupError::new_err("no such segment"))?
            .id()
            .clone();
        self.apply(Op::RenameCue {
            scene: scene_value,
            id,
            name,
        })
    }

    /// The segment positions an element is born in and dies at the end of.
    fn lifetime(&self, scene: &str, id: &str) -> PyResult<(Option<usize>, Option<usize>)> {
        let target = self.scene(&scene_id(scene)?)?;
        let lifetime = self.find(scene, id)?.lifetime();
        let index =
            |segment: &Option<SegmentId>| segment.as_ref().and_then(|s| target.segment_index(s));
        Ok((index(&lifetime.from), index(&lifetime.to)))
    }

    #[pyo3(signature = (scene, id, from=None, to=None))]
    fn set_lifetime(
        &mut self,
        scene: &str,
        id: &str,
        from: Option<usize>,
        to: Option<usize>,
    ) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let target = self.scene(&scene_value)?;
        let segment = |index: Option<usize>| -> PyResult<Option<SegmentId>> {
            index
                .map(|i| {
                    target
                        .segments()
                        .get(i)
                        .map(|s| s.id().clone())
                        .ok_or_else(|| PyValueError::new_err("that segment does not exist"))
                })
                .transpose()
        };
        let lifetime = Lifetime {
            from: segment(from)?,
            to: segment(to)?,
        };
        self.apply(Op::SetLifetime {
            scene: scene_value,
            id: element_id(id)?,
            lifetime,
        })
    }

    fn alive(&self, scene: &str, id: &str) -> PyResult<bool> {
        let id_value = element_id(id)?;
        let resolved = self.resolved(&scene_id(scene)?)?;
        resolved
            .get(&id_value)
            .map(|e| e.alive)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))
    }

    #[pyo3(signature = (scene, id, fade_ms=None))]
    fn born_here(&mut self, scene: &str, id: &str, fade_ms: Option<u32>) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let index = self.playhead.0;
        let ops = born_here(
            self.scene(&scene_value)?,
            &[element_id(id)?],
            index,
            fade_ms,
            &self.working.document().settings().defaults,
        )
        .map_err(py_error)?;
        self.apply_all(ops)
    }

    /// Whether changes to these properties go through the animation rules.
    fn is_animated(&self, scene: &str, id: &str, properties: Vec<String>) -> PyResult<bool> {
        if self.record {
            return Ok(true);
        }
        let element = self.find(scene, id)?;
        for name in properties {
            if element.track(property(&name)?).is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Changes properties at the playhead, from a `{property: value}` JSON object.
    fn edit(&mut self, scene: &str, id: &str, changes: &str) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let id_value = element_id(id)?;
        let mut edits = Vec::new();
        for (name, value) in parse_object(changes)? {
            let property = property(&name)?;
            edits.push((id_value.clone(), property, track_value(property, &value)?));
        }
        self.edit_values(&scene_value, edits)
    }

    /// A property's value as JSON: at the playhead, or at `ms` into segment `index` when
    /// either is given (the other defaults to the playhead's).
    #[pyo3(signature = (scene, id, name, index=None, ms=None))]
    fn value_of(
        &self,
        scene: &str,
        id: &str,
        name: &str,
        index: Option<usize>,
        ms: Option<f64>,
    ) -> PyResult<String> {
        let scene_value = scene_id(scene)?;
        let target = self.scene(&scene_value)?;
        let (playhead_index, playhead_ms) = self.at_for(&scene_value);
        let index = index.unwrap_or(playhead_index);
        if index >= target.segments().len() {
            return Err(PyValueError::new_err("that segment does not exist"));
        }
        let ms = ms.unwrap_or(playhead_ms);
        let wanted = property(name)?;
        let element = self.find(scene, id)?;
        // A bound property has the value its expression gives.
        if let Some(key) = wanted.as_prop_key()
            && element.expr(key).is_some()
            && let Some(bound) = ff2_core::eval::evaluate_binding_with(
                target,
                self.working.document().settings(),
                index,
                ms,
                &*self.context,
                &*self.calls,
                &self.working.document().place_for(target),
                element.id(),
                key,
            )
        {
            return serde_json::to_string(&bound).map_err(value_error);
        }
        let value = value_at(
            target,
            self.find(scene, id)?,
            property(name)?,
            (index, ms),
            &self.working.document().settings().colors,
        );
        serde_json::to_string(&value).map_err(value_error)
    }

    /// Keys one property at a moment with the value of the last key before it, so it stays
    /// still until then. A key already there takes that value and keeps its easing.
    #[pyo3(signature = (scene, id, name, index=None, ms=None, ease=None))]
    fn hold_key(
        &mut self,
        scene: &str,
        id: &str,
        name: &str,
        index: Option<usize>,
        ms: Option<f64>,
        ease: Option<&str>,
    ) -> PyResult<()> {
        use ff2_core::key_edit::{KeyEdit, apply};
        let scene_value = scene_id(scene)?;
        let target = self.scene(&scene_value)?;
        let (playhead_index, playhead_ms) = self.at_for(&scene_value);
        let segment = target
            .segments()
            .get(index.unwrap_or(playhead_index))
            .ok_or_else(|| PyValueError::new_err("that segment does not exist"))?
            .id()
            .clone();
        let at = ms.unwrap_or(playhead_ms);
        if !at.is_finite() || at < 0.0 || at > f64::from(u32::MAX) {
            return Err(PyValueError::new_err("that time is out of range"));
        }
        let ease = match ease {
            Some(text) => easing(text)?,
            None => self.working.document().settings().defaults.transition_ease,
        };
        let edit = KeyEdit::HoldHere {
            element: element_id(id)?,
            property: property(name)?,
            segment,
            at: at.round() as u32,
            ease,
        };
        let result = apply(
            target,
            &self.working.document().settings().colors,
            &[],
            &edit,
        )
        .map_err(py_error)?;
        for op in result.ops {
            self.apply(op)?;
        }
        Ok(())
    }

    /// Edits existing keys of one element in one segment, as one change per track.
    ///
    /// `names` are property names (all of the element's animated properties if empty);
    /// `times` are milliseconds into the segment (every key in it if `None`), matched to the
    /// nearest millisecond. `kind` is `shift` (`amount` = ms), `stretch` (`amount` = factor,
    /// `about` = ms, default the earliest chosen key), `ease` (`ease`) or `delete`.
    /// Returns how many keys were chosen; nothing changes when that is 0. With `strict`, a
    /// time that has no key is an error; without it, such times are skipped.
    #[pyo3(signature = (scene, id, names, times, index, kind, amount=None, about=None, ease=None, strict=true))]
    #[allow(clippy::too_many_arguments)]
    fn edit_keys(
        &mut self,
        scene: &str,
        id: &str,
        names: Vec<String>,
        times: Option<Vec<f64>>,
        index: Option<usize>,
        kind: &str,
        amount: Option<f64>,
        about: Option<f64>,
        ease: Option<&str>,
        strict: bool,
    ) -> PyResult<usize> {
        use ff2_core::key_edit::{KeyEdit, KeyPick, apply};
        let scene_value = scene_id(scene)?;
        let id_value = element_id(id)?;
        let target = self.scene(&scene_value)?;
        let element = self.find(scene, id)?;
        let (playhead_index, _) = self.at_for(&scene_value);
        let position = index.unwrap_or(playhead_index);
        let segment = target
            .segments()
            .get(position)
            .ok_or_else(|| PyValueError::new_err("that segment does not exist"))?
            .id()
            .clone();
        let named = !names.is_empty();
        let properties: Vec<Property> = if named {
            names.iter().map(|n| property(n)).collect::<PyResult<_>>()?
        } else {
            element.tracks().keys().copied().collect()
        };
        let wanted: Option<Vec<u32>> = times.map(|list| {
            list.into_iter()
                .map(|ms| {
                    if ms.is_finite() && ms > 0.0 {
                        ms.round() as u32
                    } else {
                        0
                    }
                })
                .collect()
        });
        let seconds = |ms: u32| {
            let text = format!("{:.3}", f64::from(ms) / 1000.0);
            text.trim_end_matches('0').trim_end_matches('.').to_string()
        };
        let mut picks = Vec::new();
        for &property in &properties {
            let keys: Vec<u32> = element
                .track(property)
                .unwrap_or(&[])
                .iter()
                .filter(|k| k.seg == segment)
                .map(|k| k.at)
                .collect();
            let chosen: Vec<u32> = match &wanted {
                None => keys.clone(),
                Some(list) => {
                    if named
                        && strict
                        && let Some(missing) = list.iter().find(|at| !keys.contains(at))
                    {
                        return Err(PyLookupError::new_err(format!(
                            "no {} keyframe at {} s in segment {}",
                            property.name(),
                            seconds(*missing),
                            position + 1
                        )));
                    }
                    list.iter()
                        .copied()
                        .filter(|at| keys.contains(at))
                        .collect()
                }
            };
            picks.extend(chosen.into_iter().map(|at| KeyPick {
                element: id_value.clone(),
                property,
                variable: None,
                segment: segment.clone(),
                at,
            }));
        }
        if let (false, true, Some(list)) = (named, strict, &wanted)
            && let Some(missing) = list.iter().find(|at| !picks.iter().any(|p| p.at == **at))
        {
            return Err(PyLookupError::new_err(format!(
                "{id} has no keyframe at {} s in segment {}",
                seconds(*missing),
                position + 1
            )));
        }
        if picks.is_empty() {
            return Ok(0);
        }
        let edit = match kind {
            "shift" => KeyEdit::Shift {
                by_ms: amount.unwrap_or(0.0).round() as i64,
            },
            "stretch" => KeyEdit::Stretch {
                factor: amount.unwrap_or(1.0),
                about_ms: match about {
                    Some(ms) if ms.is_finite() && ms > 0.0 => ms.round() as u32,
                    Some(_) => 0,
                    None => picks.iter().map(|p| p.at).min().unwrap_or(0),
                },
            },
            "ease" => KeyEdit::Ease {
                ease: easing(ease.unwrap_or("linear"))?,
            },
            "delete" => KeyEdit::Delete,
            other => return Err(PyValueError::new_err(format!("unknown key edit {other}"))),
        };
        let count = picks.len();
        let result = apply(
            target,
            &self.working.document().settings().colors,
            &picks,
            &edit,
        )
        .map_err(py_error)?;
        for op in result.ops {
            self.apply(op)?;
        }
        Ok(count)
    }

    /// The numbers a placement should store to move by a distance on the slide,
    /// and whether each axis changes.
    fn position_slots(
        &self,
        scene: &str,
        id: &str,
        dx: f64,
        dy: f64,
    ) -> PyResult<(f64, f64, bool, bool)> {
        let scene_value = scene_id(scene)?;
        let id_value = element_id(id)?;
        let resolved = self.resolved(&scene_value)?;
        let (local_dx, local_dy) = resolved.delta_to_parent(&id_value, dx, dy);
        let target = self.scene(&scene_value)?;
        let element = self.find(scene, id)?;
        let slot = |p| {
            value_at(
                target,
                element,
                p,
                self.at_for(&scene_value),
                &self.working.document().settings().colors,
            )
            .as_number()
            .unwrap_or_default()
        };
        Ok((
            slot(Property::X) + local_dx,
            slot(Property::Y) + local_dy,
            local_dx != 0.0,
            local_dy != 0.0,
        ))
    }

    /// Sets one key, at the playhead unless a position and time are given.
    #[pyo3(signature = (scene, id, name, value, index=None, ms=None, ease=None))]
    #[allow(clippy::too_many_arguments)]
    fn set_key(
        &mut self,
        scene: &str,
        id: &str,
        name: &str,
        value: &str,
        index: Option<usize>,
        ms: Option<f64>,
        ease: Option<&str>,
    ) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let id_value = element_id(id)?;
        let property = property(name)?;
        let value: Value = serde_json::from_str(value).map_err(value_error)?;
        let v = track_value(property, &value)?;
        if matches!(property, Property::W | Property::H) {
            self.fix_group_size(&scene_value, &id_value, property)?;
        }
        let target = self.scene(&scene_value)?;
        let (playhead_index, playhead_ms) = self.at_for(&scene_value);
        let segment = target
            .segments()
            .get(index.unwrap_or(playhead_index))
            .ok_or_else(|| PyValueError::new_err("that segment does not exist"))?
            .id()
            .clone();
        let at = ms.unwrap_or(playhead_ms);
        if !at.is_finite() || at < 0.0 || at > f64::from(u32::MAX) {
            return Err(PyValueError::new_err("that time is out of range"));
        }
        let default_ease = self.working.document().settings().defaults.transition_ease;
        let ease = match ease {
            Some(text) => easing(text)?,
            None => default_ease,
        };
        let mut track = self
            .find(scene, id)?
            .track(property)
            .map(<[Key]>::to_vec)
            .unwrap_or_default();
        put_key(
            target,
            &mut track,
            Key {
                seg: segment,
                at: at.round() as u32,
                v,
                ease,
            },
            false,
        );
        self.apply(Op::SetTrack {
            scene: scene_value,
            id: id_value,
            property,
            track,
        })
    }

    /// The keys of one property, as `(segment position, ms, value JSON, easing)`.
    fn keys(
        &self,
        scene: &str,
        id: &str,
        name: &str,
    ) -> PyResult<Vec<(usize, u32, String, String)>> {
        let target = self.scene(&scene_id(scene)?)?;
        let track = self.find(scene, id)?.track(property(name)?).unwrap_or(&[]);
        track
            .iter()
            .map(|key| {
                let ease = serde_json::to_value(key.ease).map_err(value_error)?;
                Ok((
                    target.segment_index(&key.seg).unwrap_or(0),
                    key.at,
                    serde_json::to_string(&key.v).map_err(value_error)?,
                    ease.as_str().unwrap_or_default().to_string(),
                ))
            })
            .collect()
    }

    /// Removes one key of a property, or its whole track.
    #[pyo3(signature = (scene, id, name, index=None, ms=None))]
    fn clear_key(
        &mut self,
        scene: &str,
        id: &str,
        name: &str,
        index: Option<usize>,
        ms: Option<f64>,
    ) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let property = property(name)?;
        let target = self.scene(&scene_value)?;
        let track: Track = self
            .find(scene, id)?
            .track(property)
            .unwrap_or(&[])
            .to_vec();
        // What the property keeps as its static value when no key is left: the value of the key
        // that goes, or the value at the playhead when the whole track goes.
        let mut kept_value = None;
        let kept: Track = match ms {
            None => {
                if !track.is_empty() {
                    let element = self.find(scene, id)?;
                    kept_value = Some(value_at(
                        target,
                        element,
                        property,
                        self.at_for(&scene_value),
                        &self.working.document().settings().colors,
                    ));
                }
                Vec::new()
            }
            Some(ms) => {
                let (playhead_index, _) = self.at_for(&scene_value);
                let segment = target
                    .segments()
                    .get(index.unwrap_or(playhead_index))
                    .ok_or_else(|| PyValueError::new_err("that segment does not exist"))?
                    .id();
                let at = ms.round() as u32;
                let kept: Track = track
                    .iter()
                    .filter(|k| !(&k.seg == segment && k.at == at))
                    .cloned()
                    .collect();
                if kept.len() == track.len() {
                    return Err(PyLookupError::new_err("no key at that moment"));
                }
                if kept.is_empty() {
                    kept_value = track
                        .iter()
                        .find(|k| &k.seg == segment && k.at == at)
                        .map(|k| k.v.clone());
                }
                kept
            }
        };
        self.apply(Op::SetTrack {
            scene: scene_value.clone(),
            id: element_id(id)?,
            property,
            track: kept,
        })?;
        if let Some(value) = kept_value {
            let element = self.find(scene, id)?;
            let op =
                ff2_core::timeline::static_op(self.scene(&scene_value)?, element, property, value)
                    .map_err(py_error)?;
            self.apply(op)?;
        }
        Ok(())
    }

    /// Fixes an element so `x` and `y` report this position on the slide.
    fn place(&mut self, scene: &str, id: &str, x: f64, y: f64) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let id_value = element_id(id)?;
        self.refuse_in_run(&scene_value, &id_value)?;
        let resolved = self.resolved(&scene_value)?;
        let current = resolved
            .get(&id_value)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let (from_x, from_y) = current.slide_position();
        let (dx, dy) = resolved.delta_to_parent(&id_value, x - from_x, y - from_y);
        if self.position_is_animated(&scene_value, &id_value)? {
            return self.move_animated(&scene_value, &id_value, dx, dy);
        }
        let placement = Placement::at(coord(current.local.x + dx)?, coord(current.local.y + dy)?);
        self.apply(Op::SetPlacement {
            scene: scene_value,
            id: id_value,
            placement,
        })
    }

    /// A fade-in or fade-out as `("none", 0)`, `("ms", length)` or `("custom", 0)`.
    fn fade(&self, scene: &str, id: &str, side: &str) -> PyResult<(String, u32)> {
        use ff2_core::timeline::{FadeState, fade_state};
        let element = self.find(scene, id)?;
        let state = fade_state(self.scene(&scene_id(scene)?)?, element, fade_side(side)?);
        Ok(match state {
            FadeState::None => ("none".to_string(), 0),
            FadeState::Ms(ms) => ("ms".to_string(), ms),
            FadeState::Custom => ("custom".to_string(), 0),
        })
    }

    /// Sets or removes a fade, as opacity keys (G3).
    #[pyo3(signature = (scene, id, side, ms=None))]
    fn set_fade(&mut self, scene: &str, id: &str, side: &str, ms: Option<u32>) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let element = self.find(scene, id)?;
        let ops = ff2_core::timeline::set_fade(
            self.scene(&scene_value)?,
            element,
            fade_side(side)?,
            ms,
            &self.working.document().settings().defaults,
        )
        .map_err(|error| match error {
            OpError::InvalidBinding(text) => PyValueError::new_err(text),
            other => py_error(other),
        })?;
        self.apply_all(ops)
    }

    /// The pivot on the slide: the fractions of the element's box.
    fn pivot_on_slide(&self, scene: &str, id: &str) -> PyResult<Option<(f64, f64)>> {
        let scene_value = scene_id(scene)?;
        let element = self.find(scene, id)?;
        let (fx, fy) = element.transform().pivot();
        let resolved = self.resolved(&scene_value)?;
        let current = resolved
            .get(&element_id(id)?)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let b = current.local_bounds;
        Ok(Some(
            current
                .transform
                .apply(b.x + fx.to_f64() * b.w, b.y + fy.to_f64() * b.h),
        ))
    }

    /// Stores a pivot given on the slide (or none, for the center) as fractions of the box,
    /// moving the element's own position so it stays where it is at the playhead.
    #[pyo3(signature = (scene, id, pivot=None))]
    fn set_pivot(&mut self, scene: &str, id: &str, pivot: Option<(f64, f64)>) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let id_value = element_id(id)?;
        let element = self.find(scene, id)?.clone();
        if !matches!(element.placement(), Placement::Absolute { .. }) {
            return Err(PyValueError::new_err(format!(
                "give {id} a fixed position first"
            )));
        }
        if element.track(Property::X).is_some() || element.track(Property::Y).is_some() {
            return Err(PyValueError::new_err(
                "x and y are animated; a pivot change would move the element",
            ));
        }
        let resolved = self.resolved(&scene_value)?;
        let current = resolved
            .get(&id_value)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let local = current.local;
        let b = current.local_bounds;
        if b.w <= 0.0 || b.h <= 0.0 {
            return Err(PyValueError::new_err(format!(
                "{id} has no size to turn about"
            )));
        }
        let (ofx, ofy) = element.transform().pivot();
        let old = (b.x + ofx.to_f64() * b.w, b.y + ofy.to_f64() * b.h);
        let new = match pivot {
            Some((x, y)) => current
                .transform
                .inverse()
                .ok_or_else(|| PyValueError::new_err(format!("{id} has no size to turn about")))?
                .apply(x, y),
            None => b.center(),
        };
        // M(v) = pos + c + RS(v − c), so keeping M with a new pivot q needs
        // pos' = pos + (I − RS)(c − q).
        let (dx, dy) = (old.0 - new.0, old.1 - new.1);
        let (sx, sy) = (dx * local.scale_x, dy * local.scale_y);
        let (sin, cos) = local.rotation.to_radians().sin_cos();
        let (rx, ry) = (sx * cos - sy * sin, sx * sin + sy * cos);
        let placement = Placement::at(coord(local.x + dx - rx)?, coord(local.y + dy - ry)?);
        let fraction = |v: f64| Ratio::from_f64(v).map_err(value_error);
        let fractions = (
            fraction((new.0 - b.x) / b.w)?,
            fraction((new.1 - b.y) / b.h)?,
        );
        self.apply(Op::SetPlacement {
            scene: scene_value.clone(),
            id: id_value.clone(),
            placement,
        })?;
        self.apply(Op::SetTransform {
            scene: scene_value,
            id: id_value,
            transform: element.transform().with_pivot(fractions),
        })
    }

    /// Moves by a distance on the slide.
    fn move_by(&mut self, scene: &str, id: &str, dx: f64, dy: f64) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let id_value = element_id(id)?;
        self.refuse_in_run(&scene_value, &id_value)?;
        let resolved = self.resolved(&scene_value)?;
        let (local_dx, local_dy) = resolved.delta_to_parent(&id_value, dx, dy);
        if self.position_is_animated(&scene_value, &id_value)? {
            return self.move_animated(&scene_value, &id_value, local_dx, local_dy);
        }
        let placement = match self.find(scene, id)?.placement().clone() {
            Placement::Absolute { x, y } => {
                Placement::at(coord(x.to_f64() + local_dx)?, coord(y.to_f64() + local_dy)?)
            }
            // An automatically placed element stays where it is now, plus the move.
            Placement::Auto { .. } => {
                let local = resolved.get(&id_value).map(|e| e.local);
                let (x, y) = local.map_or((0.0, 0.0), |l| (l.x, l.y));
                Placement::at(coord(x + local_dx)?, coord(y + local_dy)?)
            }
        };
        self.apply(Op::SetPlacement {
            scene: scene_value,
            id: id_value,
            placement,
        })
    }

    /// Removes an element. Expressions that read it use their fallbacks.
    fn remove_element(&mut self, scene: &str, id: &str) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let id_value = element_id(id)?;
        self.apply(Op::RemoveElement {
            scene: scene_value,
            id: id_value,
        })
    }

    /// Writes a new, empty drawing file for a drawing to be named `name` in
    /// `scene`, and returns its project path, its size and the position that
    /// centers it on the slide. The element is made by the caller. A bad name
    /// or size is refused before anything is written.
    fn create_drawing(
        &mut self,
        scene: &str,
        name: Option<String>,
        w: f64,
        h: f64,
    ) -> PyResult<(String, f64, f64, f64, f64)> {
        let settings = self.working.document().settings().clone();
        let target = self
            .working
            .document()
            .scene(&scene_id(scene)?)
            .ok_or_else(|| value_error(format!("no scene {scene}")))?;
        ff2_server::drawing::check_name(target, name.as_deref()).map_err(py_error)?;
        let size = ff2_server::drawing::drawing_size(w, h).map_err(value_error)?;
        let (x, y) = ff2_server::drawing::centered(&settings, &size);
        let path = ff2_server::drawing::create_file(&self.context, name.as_deref(), &size)
            .map_err(pyo3::exceptions::PyOSError::new_err)?;
        self.created
            .push(ff2_raster::image_cache::image_file(&self.context, &path));
        Ok((path, size.w, size.h, x, y))
    }

    /// Asks for an image element to be opened in its program after the command.
    fn request_edit(&mut self, scene: &str, id: &str) -> PyResult<()> {
        let element = self.find(scene, id)?;
        if !matches!(element.kind(), ff2_core::model::ElementKind::Image(_)) {
            return Err(pyo3::exceptions::PyTypeError::new_err(format!(
                "only an image can be opened in a program, and {id} is a {}",
                element.kind().name()
            )));
        }
        let entry = (scene_id(scene)?, element_id(id)?);
        if !self.edits.contains(&entry) {
            self.edits.push(entry);
        }
        Ok(())
    }

    /// Checks expression text for a property without storing it. `None` when it is fine,
    /// otherwise `(start, end, message, unknown_name)` for the field to point at.
    fn check_expression(
        &self,
        scene: &str,
        id: &str,
        key: &str,
        text: &str,
    ) -> PyResult<Option<(usize, usize, String, bool)>> {
        let scene_value = scene_id(scene)?;
        let element = element_id(id)?;
        let key = prop_key(key)?;
        let document = self.working.document();
        let target = self.scene(&scene_value)?;
        let text = match ff2_core::expr::scope::relativize(target, &element, text) {
            Ok(text) => text,
            Err(message) => return Err(PyValueError::new_err(message)),
        };
        Ok(ff2_core::expr::scope::check_with_functions(
            target,
            document.settings(),
            &element,
            key,
            &text,
            &|name| self.calls.has(name),
        )
        .err()
        .map(|e| (e.start, e.end, e.message, e.unknown_name)))
    }

    /// The names an element or variable cannot have.
    #[staticmethod]
    fn reserved_names() -> Vec<String> {
        ff2_core::ids::RESERVED
            .iter()
            .map(|n| n.to_string())
            .collect()
    }

    /// The elements an element's expressions read, as `(property, element ID)`.
    fn references(&self, scene: &str, id: &str) -> PyResult<Vec<(String, String)>> {
        let target = self.scene(&scene_id(scene)?)?;
        Ok(ff2_core::expr::scope::references(target, &element_id(id)?)
            .into_iter()
            .map(|(key, to)| (key.name().to_string(), to.to_string()))
            .collect())
    }

    // ----- Variables (feature 017) -----

    /// The variables of a group (`owner` an element ID) or of the slide (`None`), as
    /// `(name, type, kind)` where kind is `const`, `keys` or `expr`.
    #[pyo3(signature = (scene, owner=None))]
    fn variables(
        &self,
        scene: &str,
        owner: Option<&str>,
    ) -> PyResult<Vec<(String, String, String)>> {
        let target = self.scene(&scene_id(scene)?)?;
        let vars = match owner {
            None => target.vars(),
            Some(id) => self.find(scene, id)?.vars(),
        };
        Ok(vars
            .iter()
            .map(|(name, var)| {
                let kind = match &var.value {
                    ff2_core::VarValue::Const(_) => "const",
                    ff2_core::VarValue::Keys(_) => "keys",
                    ff2_core::VarValue::Expr(_) => "expr",
                };
                (name.clone(), var.ty.name().to_string(), kind.to_string())
            })
            .collect())
    }

    /// One variable as the JSON a scene file holds, or `None`.
    #[pyo3(signature = (scene, name, owner=None))]
    fn variable(&self, scene: &str, name: &str, owner: Option<&str>) -> PyResult<Option<String>> {
        let target = self.scene(&scene_id(scene)?)?;
        let vars = match owner {
            None => target.vars(),
            Some(id) => self.find(scene, id)?.vars(),
        };
        vars.get(name)
            .map(|v| serde_json::to_string(v).map_err(value_error))
            .transpose()
    }

    /// Sets or replaces a variable from its file JSON.
    #[pyo3(signature = (scene, name, json, owner=None))]
    fn set_variable(
        &mut self,
        scene: &str,
        name: &str,
        json: &str,
        owner: Option<&str>,
    ) -> PyResult<()> {
        let var: ff2_core::Variable = serde_json::from_str(json).map_err(value_error)?;
        self.apply(Op::SetVariable {
            scene: scene_id(scene)?,
            owner: owner.map(element_id).transpose()?,
            name: name.to_string(),
            var: Some(var),
        })
    }

    #[pyo3(signature = (scene, name, owner=None))]
    fn remove_variable(&mut self, scene: &str, name: &str, owner: Option<&str>) -> PyResult<()> {
        self.apply(Op::SetVariable {
            scene: scene_id(scene)?,
            owner: owner.map(element_id).transpose()?,
            name: name.to_string(),
            var: None,
        })
    }

    /// The value of a variable at the playhead, as JSON.
    #[pyo3(signature = (scene, name, owner=None))]
    fn variable_value(&self, scene: &str, name: &str, owner: Option<&str>) -> PyResult<String> {
        let scene_value = scene_id(scene)?;
        let owner = owner.map(element_id).transpose()?;
        let (segment, ms) = self.at_for(&scene_value);
        let target = self.scene(&scene_value)?;
        let value = ff2_core::eval::evaluate_variable_with(
            target,
            self.working.document().settings(),
            segment,
            ms,
            &*self.context,
            &*self.calls,
            &self.working.document().place_for(target),
            owner.as_ref(),
            name,
        )
        .ok_or_else(|| PyLookupError::new_err(format!("no variable called {name}")))?;
        serde_json::to_string(&value).map_err(value_error)
    }

    /// Binds a variable to expression text. The expression is checked, and its fallback is the
    /// value it gives now.
    #[pyo3(signature = (scene, name, text, owner=None))]
    fn set_variable_expression(
        &mut self,
        scene: &str,
        name: &str,
        text: &str,
        owner: Option<&str>,
    ) -> PyResult<String> {
        let scene_value = scene_id(scene)?;
        let owner_id = owner.map(element_id).transpose()?;
        let target = self.scene(&scene_value)?;
        let vars = match &owner_id {
            None => target.vars(),
            Some(id) => target
                .element(id)
                .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?
                .vars(),
        };
        let check = |ty| {
            ff2_core::expr::scope::check_variable_with_functions(
                target,
                self.working.document().settings(),
                owner_id.as_ref(),
                ty,
                text,
                &|name| self.calls.has(name),
            )
        };
        // A new variable takes the type the expression has.
        let (ty, expr) = match vars.get(name) {
            Some(existing) => (
                existing.ty,
                check(existing.ty).map_err(|e| check_error(text, e))?,
            ),
            None => {
                use ff2_core::VarType::*;
                let mut found = None;
                let mut first_error = None;
                for ty in [Number, Point, Bool, Str, Color] {
                    match check(ty) {
                        Ok(expr) => {
                            found = Some((ty, expr));
                            break;
                        }
                        Err(e) => {
                            first_error.get_or_insert(e);
                        }
                    }
                }
                match (found, first_error) {
                    (Some(found), _) => found,
                    (None, Some(e)) => return Err(check_error(text, e)),
                    (None, None) => unreachable!(),
                }
            }
        };
        let first = ff2_core::Variable {
            ty,
            value: ff2_core::VarValue::Expr(expr.clone()),
        };
        let op = |var: ff2_core::Variable| Op::SetVariable {
            scene: scene_value.clone(),
            owner: owner_id.clone(),
            name: name.to_string(),
            var: Some(var),
        };
        let preview = self
            .working
            .document()
            .preview_scene(&scene_value, &[op(first.clone())])
            .map_err(py_error)?;
        let (segment, ms) = self.at_for(&scene_value);
        let value = ff2_core::eval::evaluate_variable_with(
            &preview,
            self.working.document().settings(),
            segment,
            ms,
            &*self.context,
            &*self.calls,
            &self.working.document().place_for(&preview),
            owner_id.as_ref(),
            name,
        );
        let expr = match value {
            Some(value) => expr.with_fallback(value),
            None => expr,
        };
        self.apply(op(ff2_core::Variable {
            ty,
            value: ff2_core::VarValue::Expr(expr),
        }))?;
        Ok(text.to_string())
    }

    /// Keys a variable at a moment (the playhead's segment and time by default).
    #[pyo3(signature = (scene, name, value, ease, owner=None, segment=None, ms=None))]
    #[allow(clippy::too_many_arguments)]
    fn key_variable(
        &mut self,
        scene: &str,
        name: &str,
        value: &str,
        ease: &str,
        owner: Option<&str>,
        segment: Option<usize>,
        ms: Option<f64>,
    ) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let owner_id = owner.map(element_id).transpose()?;
        let target = self.scene(&scene_value)?;
        let vars = match &owner_id {
            None => target.vars(),
            Some(id) => target
                .element(id)
                .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?
                .vars(),
        };
        let var = vars
            .get(name)
            .ok_or_else(|| PyLookupError::new_err(format!("no variable called {name}")))?;
        let json: Value = serde_json::from_str(value).map_err(value_error)?;
        let value = var
            .ty
            .value_from_json(json)
            .map_err(PyValueError::new_err)?;
        let (playhead_segment, playhead_ms) = self.at_for(&scene_value);
        let index = segment.unwrap_or(playhead_segment);
        let seg = target
            .segments()
            .get(index)
            .ok_or_else(|| PyValueError::new_err("that segment does not exist"))?
            .id()
            .clone();
        let at = ff2_core::timeline::round_to_frame(ms.unwrap_or(playhead_ms));
        let mut keys = match &var.value {
            ff2_core::VarValue::Keys(keys) => keys.clone(),
            // The value it has now is kept as the first key, so keying adds a change.
            ff2_core::VarValue::Const(old) => vec![Key {
                seg: target.segments()[0].id().clone(),
                at: 0,
                v: old.clone(),
                ease: Ease::Linear,
            }],
            ff2_core::VarValue::Expr(_) => {
                return Err(PyValueError::new_err(format!(
                    "{name} is bound to an expression; unbind it first"
                )));
            }
        };
        keys.retain(|k| !(k.seg == seg && k.at == at));
        keys.push(Key {
            seg,
            at,
            v: value,
            ease: easing(ease)?,
        });
        keys.sort_by_key(|k| (target.segment_index(&k.seg).unwrap_or(0), k.at));
        let existing = matches!(var.value, ff2_core::VarValue::Keys(_));
        if existing {
            self.apply(Op::SetVariableTrack {
                scene: scene_value,
                owner: owner_id,
                name: name.to_string(),
                track: keys,
            })
        } else {
            self.apply(Op::SetVariable {
                scene: scene_value,
                owner: owner_id,
                name: name.to_string(),
                var: Some(ff2_core::Variable {
                    ty: var.ty,
                    value: ff2_core::VarValue::Keys(keys),
                }),
            })
        }
    }

    /// Removes the key of a variable at `ms` in segment `segment` (0-based), or changes its
    /// easing. `action` is `remove` or `ease`.
    #[pyo3(signature = (scene, name, action, segment, ms, ease=None, owner=None))]
    #[allow(clippy::too_many_arguments)]
    fn edit_variable_key(
        &mut self,
        scene: &str,
        name: &str,
        action: &str,
        segment: usize,
        ms: f64,
        ease: Option<&str>,
        owner: Option<&str>,
    ) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let owner_id = owner.map(element_id).transpose()?;
        let target = self.scene(&scene_value)?;
        let vars = match &owner_id {
            None => target.vars(),
            Some(id) => target
                .element(id)
                .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?
                .vars(),
        };
        let var = vars
            .get(name)
            .ok_or_else(|| PyLookupError::new_err(format!("no variable called {name}")))?;
        let ff2_core::VarValue::Keys(keys) = &var.value else {
            return Err(PyValueError::new_err(format!("{name} has no keys")));
        };
        let seg = target
            .segments()
            .get(segment)
            .ok_or_else(|| PyValueError::new_err("that segment does not exist"))?
            .id()
            .clone();
        let at = ff2_core::timeline::round_to_frame(ms);
        let mut keys = keys.clone();
        let Some(index) = keys.iter().position(|k| k.seg == seg && k.at == at) else {
            return Err(PyLookupError::new_err("there is no key there"));
        };
        match action {
            "remove" => {
                keys.remove(index);
            }
            "ease" => keys[index].ease = easing(ease.unwrap_or("linear"))?,
            other => return Err(PyValueError::new_err(format!("unknown action {other}"))),
        }
        if keys.is_empty() {
            // Without keys it holds the value it had at the last one.
            let last = var.clone();
            let value = match &last.value {
                ff2_core::VarValue::Keys(old) => old.first().map(|k| k.v.clone()),
                _ => None,
            };
            return self.apply(Op::SetVariable {
                scene: scene_value,
                owner: owner_id,
                name: name.to_string(),
                var: value.map(|v| ff2_core::Variable::constant(var.ty, v)),
            });
        }
        self.apply(Op::SetVariableTrack {
            scene: scene_value,
            owner: owner_id,
            name: name.to_string(),
            track: keys,
        })
    }

    /// The project's constants as `(name, JSON value)`.
    fn constants(&self) -> PyResult<Vec<(String, String)>> {
        self.working
            .document()
            .settings()
            .constants
            .iter()
            .map(|(name, value)| {
                serde_json::to_string(&value.to_value())
                    .map(|json| (name.clone(), json))
                    .map_err(value_error)
            })
            .collect()
    }

    /// Binds a property to expression text. Element references may be written as `⟨id⟩`
    /// tokens, which become names the property's element can use. Returns the stored text.
    fn set_expression(&mut self, scene: &str, id: &str, key: &str, text: &str) -> PyResult<String> {
        let scene_value = scene_id(scene)?;
        let element = element_id(id)?;
        let key = prop_key(key)?;
        let target = self.scene(&scene_value)?;
        let text = ff2_core::expr::scope::relativize(target, &element, text)
            .map_err(PyValueError::new_err)?;
        let expr = ff2_core::expr::scope::check_with_functions(
            target,
            self.working.document().settings(),
            &element,
            key,
            &text,
            &|name| self.calls.has(name),
        )
        .map_err(|e| check_error(&text, e))?;
        // The fallback is what the expression gives now, so it can only differ from the live
        // value when something later breaks the expression (R-11).
        let ops = ff2_core::expr::edit::set_expression_ops(target, &element, key, expr.clone())
            .map_err(py_error)?;
        let preview = self
            .working
            .document()
            .preview_scene(&scene_value, &ops)
            .map_err(py_error)?;
        let (segment, ms) = self.at_for(&scene_value);
        let value = ff2_core::eval::evaluate_binding_with(
            &preview,
            self.working.document().settings(),
            segment,
            ms,
            &*self.context,
            &*self.calls,
            &self.working.document().place_for(&preview),
            &element,
            key,
        );
        let expr = match value {
            Some(value) => expr.with_fallback(value),
            None => expr,
        };
        let ops = ff2_core::expr::edit::set_expression_ops(
            self.scene(&scene_value)?,
            &element,
            key,
            expr,
        )
        .map_err(py_error)?;
        self.apply_all(ops)?;
        Ok(text)
    }

    /// How a property is set: `("expr", text)`, `("keys", count)` or `("const", None)`.
    fn definition(&self, scene: &str, id: &str, key: &str) -> PyResult<(String, Option<String>)> {
        let element = self.find(scene, id)?;
        let key = prop_key(key)?;
        if let Some(expr) = element.expr(key) {
            return Ok(("expr".to_string(), Some(expr.text().to_string())));
        }
        if let Some(track) = key.as_property().and_then(|p| element.track(p)) {
            return Ok(("keys".to_string(), Some(track.len().to_string())));
        }
        Ok(("const".to_string(), None))
    }

    /// Replaces a binding by the value it gives now.
    fn unbind(&mut self, scene: &str, id: &str, key: &str) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let element = element_id(id)?;
        let key = prop_key(key)?;
        let (segment, ms) = self.at_for(&scene_value);
        let target = self.scene(&scene_value)?;
        let value = ff2_core::eval::evaluate_binding_with(
            target,
            self.working.document().settings(),
            segment,
            ms,
            &*self.context,
            &*self.calls,
            &self.working.document().place_for(target),
            &element,
            key,
        )
        .ok_or_else(|| PyValueError::new_err(format!("{id}.{} is not bound", key.name())))?;
        let resolved = self.resolved(&scene_value)?;
        let current = resolved
            .get(&element)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let b = current.local_bounds;
        let now = ff2_core::expr::edit::Current {
            value,
            position: (current.local.x, current.local.y),
            bounds: (b.x, b.y, b.w, b.h),
        };
        let ops =
            ff2_core::expr::edit::unbind_ops(target, &element, key, &now).map_err(py_error)?;
        self.apply_all(ops)
    }

    #[pyo3(signature = (scene, id, name=None))]
    fn rename_element(&mut self, scene: &str, id: &str, name: Option<String>) -> PyResult<()> {
        check_new_name(name.as_deref())?;
        let id = element_id(id)?;
        // No name goes back to the automatic one, the ID's text.
        let name = name.unwrap_or_else(|| id.to_string());
        let scene_value = scene_id(scene)?;
        let ops = ff2_core::expr::edit::rename_ops(
            self.scene(&scene_value)?,
            &ff2_core::expr::edit::RenameTarget::Element(id),
            &name,
        )
        .map_err(py_error)?;
        for op in ops {
            self.apply(op)?;
        }
        Ok(())
    }

    /// Renames a variable and rewrites what reads it.
    #[pyo3(signature = (scene, name, new_name, owner=None))]
    fn rename_variable(
        &mut self,
        scene: &str,
        name: &str,
        new_name: &str,
        owner: Option<&str>,
    ) -> PyResult<()> {
        check_new_name(Some(new_name))?;
        let scene_value = scene_id(scene)?;
        let target = ff2_core::expr::edit::RenameTarget::Variable(
            owner.map(element_id).transpose()?,
            name.to_string(),
        );
        let ops = ff2_core::expr::edit::rename_ops(self.scene(&scene_value)?, &target, new_name)
            .map_err(py_error)?;
        for op in ops {
            self.apply(op)?;
        }
        Ok(())
    }

    /// The diagnostics of a scene, as text.
    fn diagnostics(&self, scene: &str) -> PyResult<Vec<String>> {
        Ok(self
            .resolved(&scene_id(scene)?)?
            .diagnostics
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    #[pyo3(signature = (after, name=None))]
    fn add_scene(&mut self, after: &str, name: Option<String>) -> PyResult<String> {
        let index = self.scene_position(&scene_id(after)?)? + 1;
        let name = name.unwrap_or_else(|| self.working.document().next_scene_name());
        let scene = Scene::new(new_scene_id(), name, Vec::new());
        let id = scene.id().to_string();
        self.apply(Op::InsertScene { index, scene })?;
        Ok(id)
    }

    #[pyo3(signature = (source, name=None, with_history=false))]
    fn duplicate_scene(
        &mut self,
        source: &str,
        name: Option<String>,
        with_history: bool,
    ) -> PyResult<String> {
        let source = scene_id(source)?;
        let index = self.scene_position(&source)? + 1;
        let original = self.scene(&source)?;
        let name = name.unwrap_or_else(|| self.working.document().copy_scene_name(original.name()));
        let scene = Scene::new(new_scene_id(), name, original.elements().to_vec());
        let id = scene.id().clone();
        self.apply(Op::InsertScene { index, scene })?;
        if with_history {
            self.copy_history.push((source, id.clone()));
        }
        Ok(id.to_string())
    }

    fn rename_scene(&mut self, id: &str, name: String) -> PyResult<()> {
        self.apply(Op::RenameScene {
            id: scene_id(id)?,
            name,
        })
    }

    /// A scene's own background as `#rrggbbaa`, or `None` when it uses the project's.
    fn scene_background(&self, id: &str) -> PyResult<Option<String>> {
        Ok(self
            .scene(&scene_id(id)?)?
            .background()
            .map(|c| c.to_string()))
    }

    /// Gives a group a direction (`row`, `column` or `None`), keeping its children where they are
    /// when it is turned off. Returns how many children lost a relation.
    #[pyo3(signature = (scene, id, direction))]
    fn set_direction(&mut self, scene: &str, id: &str, direction: Option<&str>) -> PyResult<usize> {
        let scene_value = scene_id(scene)?;
        let direction = match direction {
            None => None,
            Some("row") => Some(ff2_core::Direction::Row),
            Some("column") => Some(ff2_core::Direction::Column),
            Some(other) => return Err(value_error(format!("unknown direction {other}"))),
        };
        let resolved = self.resolved(&scene_value)?;
        let (ops, dropped) = ff2_core::layout::direction_ops(
            self.scene(&scene_value)?,
            &resolved,
            &element_id(id)?,
            direction,
        )
        .map_err(py_error)?;
        self.apply_all(ops)?;
        Ok(dropped)
    }

    /// Sets a scene's own background from a CSS color, or `None` for the project's.
    #[pyo3(signature = (id, color))]
    fn set_scene_background(&mut self, id: &str, color: Option<&str>) -> PyResult<()> {
        let id = scene_id(id)?;
        let background = color
            .map(|text| ff2_core::ColorRef::parse(text).map_err(value_error))
            .transpose()?;
        if self.scene(&id)?.background() == background.as_ref() {
            return Ok(());
        }
        self.apply(Op::SetSceneBackground { id, background })
    }

    /// Sets the project's default background from a CSS color.
    fn set_project_background(&mut self, color: &str) -> PyResult<()> {
        let background = ff2_core::ColorRef::parse(color).map_err(value_error)?;
        let mut settings = self.working.document().settings().clone();
        if settings.defaults.background == background {
            return Ok(());
        }
        settings.defaults.background = background;
        self.apply(Op::SetProjectSettings { settings })
    }

    fn move_scene(&mut self, id: &str, index: usize) -> PyResult<()> {
        self.apply(Op::MoveScene {
            id: scene_id(id)?,
            index,
        })
    }

    fn delete_scene(&mut self, id: &str) -> PyResult<()> {
        self.apply(Op::RemoveScene { id: scene_id(id)? })
    }
}

/// Adds the style members a new text or code body leaves out, from the project defaults.
fn fill_style(object: &mut serde_json::Map<String, Value>, defaults: &ff2_core::Defaults) {
    let (style, theme) = match object.get("kind").and_then(Value::as_str) {
        Some("text") => (defaults.text_style(), None),
        Some("code") => {
            let (style, theme) = defaults.code_style();
            (style, Some(theme))
        }
        _ => return,
    };
    let mut fill = |key: &str, value: Value| {
        if object.get(key).is_none_or(Value::is_null) {
            object.insert(key.to_string(), value);
        }
    };
    fill("font", style.font.into());
    fill("size", serde_json::json!(style.size.to_f64()));
    fill("weight", style.weight.into());
    fill("italic", style.italic.into());
    fill("color", style.color.to_string().into());
    if let Some(theme) = theme {
        fill("theme", theme.into());
    }
}
