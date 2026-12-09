//! The document as the console language sees it: a private working copy.

mod bindings;
mod export;
mod keys;
mod params;
mod scenes;
mod shapes;
mod styles;
mod timing;
mod variables;

pub use export::ExportError;
use fairyflow_core::Calls;
use fairyflow_core::PropKey;
use fairyflow_core::ids::is_available_for_new_name;
use fairyflow_core::moving::{Mover, move_elements};
use fairyflow_core::timeline::{
    EditContext, add_cue, born_here, delete_cue, edit_properties, set_key_ops, value_at,
};
use fairyflow_core::track::Value as TrackValue;
use fairyflow_core::{
    Document, Ease, Element, ElementId, ElementKind, IdAllocator, Key, Lifetime, Op, OpError, Part,
    Placement, Property, Ratio, ResolvedScene, Scene, SceneId, SegmentId, Track, Transform,
    WorkingDocument, evaluate_with,
};
use fairyflow_project::random::new_scene_id;
use fairyflow_raster::RenderContext;
use pyo3::exceptions::{PyLookupError, PySyntaxError, PyValueError};
use pyo3::prelude::*;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};

#[pyclass]
pub struct ConsoleDocument {
    working: WorkingDocument,
    /// The document as the command started, to keep fallbacks honest when it ends.
    /// The document as the command found it, shared with the editor (feature 024).
    before: Arc<Document>,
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
    /// The project folder.
    root: std::path::PathBuf,
    /// Counts the interrupts asked for, so that an export can stop.
    interrupts: Arc<AtomicU64>,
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
    /// The components the editor marks stale, with the reason (feature 023).
    stale: Vec<(SceneId, ElementId, String)>,
    /// Components to generate again once the command succeeds.
    regenerate: Vec<(SceneId, ElementId)>,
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

fn coord(value: f64) -> PyResult<fairyflow_core::Coord> {
    fairyflow_core::Coord::from_f64(value).map_err(value_error)
}

fn scene_id(text: &str) -> PyResult<SceneId> {
    SceneId::parse(text).map_err(|_| PyLookupError::new_err(format!("no scene with ID {text}")))
}

fn fade_side(side: &str) -> PyResult<fairyflow_core::timeline::FadeSide> {
    match side {
        "in" => Ok(fairyflow_core::timeline::FadeSide::In),
        "out" => Ok(fairyflow_core::timeline::FadeSide::Out),
        _ => Err(PyValueError::new_err(format!("unknown fade side {side}"))),
    }
}

fn wipe_direction(name: &str) -> PyResult<fairyflow_core::timeline::WipeDirection> {
    fairyflow_core::timeline::WipeDirection::parse(name).ok_or_else(|| {
        let names: Vec<&str> = fairyflow_core::timeline::WipeDirection::ALL
            .iter()
            .map(|d| d.name())
            .collect();
        PyValueError::new_err(format!(
            "unknown wipe direction \"{name}\"; use one of {}",
            names.join(", ")
        ))
    })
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
    PropKey::from_name(name)
        .ok_or_else(|| PyValueError::new_err(format!("unknown property {name}")))
}

/// A refused expression as the error the console shows: a `SyntaxError` with the position for
/// text that does not parse, otherwise a `ValueError` naming the problem.
fn check_error(text: &str, error: fairyflow_core::expr::scope::CheckError) -> PyErr {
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
    Property::from_name(name)
        .ok_or_else(|| PyValueError::new_err(format!("{name} cannot be animated")))
}

fn easing(name: &str) -> PyResult<Ease> {
    Ease::parse(name).ok_or_else(|| PyValueError::new_err(format!("unknown easing \"{name}\"")))
}

fn track_value(property: Property, value: &Value) -> PyResult<TrackValue> {
    if property == Property::Shape {
        let shape: fairyflow_core::Shape =
            serde_json::from_value(value.clone()).map_err(value_error)?;
        return Ok(TrackValue::Shape(Arc::new(shape)));
    }
    // By property, never by the value's shape: two numbers are also a point.
    if property == Property::Dash {
        let lengths: Vec<fairyflow_core::Coord> = serde_json::from_value(value.clone())
            .map_err(|_| PyValueError::new_err("dash needs a list of numbers"))?;
        return Ok(TrackValue::Dash(lengths.into()));
    }
    // A focus is a point (feature 036); a zoom is a number above 0.
    if property == Property::Focus {
        let pair = value
            .as_array()
            .filter(|pair| pair.len() == 2)
            .and_then(|pair| Some((pair[0].as_f64()?, pair[1].as_f64()?)))
            .ok_or_else(|| {
                py_error(fairyflow_core::OpError::InvalidValue {
                    member: "focus",
                    reason: "expected a point".to_string(),
                })
            })?;
        let coord = |v: f64| fairyflow_core::Coord::from_f64(v).map_err(value_error);
        return Ok(TrackValue::Point(coord(pair.0)?, coord(pair.1)?));
    }
    if property == Property::Zoom && value.as_f64().is_some_and(|z| z <= 0.0) {
        return Err(py_error(fairyflow_core::OpError::InvalidValue {
            member: "zoom",
            reason: "must be greater than 0".to_string(),
        }));
    }
    // A fill may be a gradient (feature 033); other colors refuse one.
    if value.is_object() && property.is_color() {
        if property != Property::Fill {
            return Err(py_error(fairyflow_core::OpError::InvalidValue {
                member: property.name(),
                reason: "expected a color, not a gradient".to_string(),
            }));
        }
        let gradient = fairyflow_core::Gradient::from_json(value).map_err(py_error)?;
        return Ok(TrackValue::Linear(Arc::new(gradient)));
    }
    if property.is_color() {
        let text = value
            .as_str()
            .ok_or_else(|| PyValueError::new_err(format!("{} needs a color", property.name())))?;
        return fairyflow_core::ColorRef::parse(text)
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

/// A keyed value as the console reads it: a dash pattern is its list of lengths.
fn console_json(value: &TrackValue) -> PyResult<String> {
    match value {
        TrackValue::Dash(lengths) => serde_json::to_string(lengths.as_ref()),
        other => serde_json::to_string(other),
    }
    .map_err(value_error)
}

/// A shape passed through `map`: positions by the whole transform, handles by
/// its linear part, rounded to stored coordinates.
fn mapped_shape(
    shape: &fairyflow_core::Shape,
    map: kurbo::Affine,
) -> PyResult<fairyflow_core::Shape> {
    shape
        .mapped(map)
        .ok_or_else(|| value_error(fairyflow_core::coord::CoordError))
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
        document: Arc<Document>,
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
            root: std::path::PathBuf::new(),
            interrupts: Arc::default(),
            evaluated: Mutex::new(HashMap::new()),
            playhead,
            start_playhead: playhead,
            record,
            clipboard_in: None,
            clipboard_out: None,
            allow_break: false,
            stale: Vec::new(),
            regenerate: Vec::new(),
        }
    }

    /// Gives the command the components the editor marks stale.
    pub fn with_stale(mut self, stale: Vec<(SceneId, ElementId, String)>) -> ConsoleDocument {
        self.stale = stale;
        self
    }

    /// The components the command asked to generate again.
    pub fn take_regenerate(&mut self) -> Vec<(SceneId, ElementId)> {
        std::mem::take(&mut self.regenerate)
    }

    /// The marks, as the export reports them (feature 014, FR-035).
    pub fn stale_components(&self) -> Vec<fairyflow_export::StaleComponent> {
        self.stale
            .iter()
            .filter(|(scene, id, _)| !self.regenerate.contains(&(scene.clone(), *id)))
            .map(|(scene, id, reason)| fairyflow_export::StaleComponent {
                scene: scene.clone(),
                element: *id,
                reason: reason.clone(),
            })
            .collect()
    }

    /// Gives the command the functions its expressions may call.
    pub fn with_calls(mut self, calls: Arc<crate::calls::PyCalls>) -> ConsoleDocument {
        self.calls = calls;
        self
    }

    /// Gives the command its project folder and the count of interrupts asked for.
    pub fn with_project(
        mut self,
        root: std::path::PathBuf,
        interrupts: Arc<AtomicU64>,
    ) -> ConsoleDocument {
        self.root = root;
        self.interrupts = interrupts;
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
                    .find(|e| Some(e.id()) == ElementId::parse(id).ok().as_ref())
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
            settings: self.working.document().settings(),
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

    /// The transform from a path's stored nodes to the slide: its own coordinates, or for a
    /// pinned path the similarity of research R-02 first.
    fn shape_frame(&self, scene: &SceneId, id: &ElementId) -> PyResult<kurbo::Affine> {
        let resolved = self.resolved(scene)?;
        let element = resolved
            .get(id)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let world = kurbo::Affine::from(element.transform);
        match &element.kind {
            fairyflow_core::ResolvedKind::Path {
                ends: Some(ends), ..
            } if ends.pinned => {
                let scene_value = self.scene(scene)?;
                let stored_element = scene_value
                    .element(id)
                    .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
                let shape = fairyflow_core::timeline::value_at(
                    scene_value,
                    stored_element,
                    Property::Shape,
                    resolved.at,
                    &[],
                );
                let shape = shape
                    .as_shape()
                    .ok_or_else(|| PyValueError::new_err(format!("{id} has no nodes")))?;
                let frame =
                    fairyflow_core::path_end::frame_of(shape, ends.chord).ok_or_else(|| {
                        PyValueError::new_err(format!(
                            "{id} has no length, so its nodes cannot be placed"
                        ))
                    })?;
                Ok(world * frame)
            }
            fairyflow_core::ResolvedKind::Path { .. } => Ok(world),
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
            let ops = fairyflow_core::expr::edit::refresh_fallbacks(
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
        let working = std::mem::take(&mut self.working);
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

    /// Refuses an op that adds a formula which does not typeset, before it is applied, so
    /// the command fails at its line and changes nothing (feature 031, FR-016).
    fn check_math(&self, op: &Op) -> PyResult<()> {
        let held = [&*self.before, self.working.document()];
        let ops = std::slice::from_ref(op);
        match fairyflow_server::math_gate::first_failure(&self.context, &held, ops) {
            None => Ok(()),
            Some((op, error)) => {
                let label = match op {
                    Op::SetElementKind { .. } => "source",
                    _ => "Math()",
                };
                Err(value_error(format!("{label}: {}", OpError::from(&error))))
            }
        }
    }

    fn apply(&mut self, op: Op) -> PyResult<()> {
        self.check_math(&op)?;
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
            false,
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
        Ok(self.record || element.has_position_track())
    }

    /// Moves an element by `(dx, dy)` in its parent's coordinates, from where it is at `local`:
    /// its position keys when the position is animated, else a new fixed placement.
    fn place_by(
        &mut self,
        scene: SceneId,
        id: ElementId,
        local: (f64, f64),
        (dx, dy): (f64, f64),
    ) -> PyResult<()> {
        if self.position_is_animated(&scene, &id)? {
            return self.move_animated(&scene, &id, dx, dy);
        }
        let placement = Placement::at(coord(local.0 + dx)?, coord(local.1 + dy)?);
        self.apply(Op::SetPlacement {
            scene,
            id,
            placement,
        })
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
                &self.working.document().settings().constants,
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
            edits.push((*id, Property::X, number(slot(Property::X) + local_dx)?));
        }
        if local_dy != 0.0 {
            edits.push((*id, Property::Y, number(slot(Property::Y) + local_dy)?));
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

    /// Why the editor marks a component stale (`"code changed"`, `"not pure"`, `"failed"`),
    /// or `None`. A component asked to regenerate in this command is no longer marked.
    fn stale_reason(&self, scene: &str, id: &str) -> Option<String> {
        let (scene, id) = (SceneId::parse(scene).ok()?, ElementId::parse(id).ok()?);
        if self.regenerate.contains(&(scene.clone(), id)) {
            return None;
        }
        self.stale
            .iter()
            .find(|(s, i, _)| *s == scene && *i == id)
            .map(|(_, _, reason)| reason.clone())
    }

    /// The marked components of `scene`, in the editor's order, leaving out failures: those
    /// have no update to offer.
    fn stale_in(&self, scene: &str) -> Vec<String> {
        let Ok(scene) = SceneId::parse(scene) else {
            return Vec::new();
        };
        self.stale
            .iter()
            .filter(|(s, id, reason)| {
                *s == scene && reason != "failed" && !self.regenerate.contains(&(s.clone(), *id))
            })
            .filter(|(_, id, _)| {
                self.working
                    .document()
                    .scene(&scene)
                    .is_some_and(|sc| sc.element(id).is_some())
            })
            .map(|(_, id, _)| id.to_string())
            .collect()
    }

    /// Asks for the component to be generated again with the current code when the command
    /// succeeds, in the same undo step as its other changes. Refused for anything but a
    /// component whose generator is registered.
    fn regenerate(&mut self, scene: &str, id: &str) -> PyResult<()> {
        let scene = SceneId::parse(scene).map_err(value_error)?;
        let id = ElementId::parse(id).map_err(value_error)?;
        let key = (scene, id);
        if !self.regenerate.contains(&key) {
            self.regenerate.push(key);
        }
        Ok(())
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
            let extension = fairyflow_core::model::normalize_extension(&key)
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
            if let Some(name) = e.name() {
                names.push((name.to_string(), e.id().to_string()));
            }
        });
        Ok(names)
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
                path.push(element.label().to_string());
                if element.name() == Some(name) {
                    found.push((element.id().to_string(), path.join(".")));
                }
                visit(element.children(), name, path, found);
                path.pop();
            }
        }
        visit(scene.elements(), name, &mut path, &mut found);
        Ok(found)
    }

    /// How an expression names an element from the top level: the path of names, or `ids.<id>`
    /// when an element on the way has no name.
    fn path_of(&self, scene: &str, id: &str) -> PyResult<String> {
        let scene = self.scene(&scene_id(scene)?)?;
        let target = element_id(id)?;
        if scene.element(&target).is_none() {
            return Err(PyLookupError::new_err(format!("no element with ID {id}")));
        }
        let mut names = Vec::new();
        let mut cursor = target;
        while let Some((parent, _)) = scene.locate(&cursor) {
            let Some(name) = scene.element(&cursor).and_then(|e| e.name()) else {
                return Ok(format!("{}.{target}", fairyflow_core::ids::IDS));
            };
            names.push(name.to_string());
            match parent {
                Some(p) => cursor = *p.id(),
                None => break,
            }
        }
        names.reverse();
        Ok(names.join("."))
    }

    /// An element's own fields as JSON, without its children.
    fn element_json(&self, scene: &str, id: &str) -> PyResult<String> {
        let view = styles::element_view(self.find(scene, id)?)?;
        serde_json::to_string(&view).map_err(value_error)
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
        fairyflow_server::drawing::check_name(target, name.as_deref()).map_err(py_error)?;
        let size = fairyflow_server::drawing::drawing_size(w, h).map_err(value_error)?;
        let (x, y) = fairyflow_server::drawing::centered(&settings, &size);
        let path = fairyflow_server::drawing::create_file(&self.context, name.as_deref(), &size)
            .map_err(pyo3::exceptions::PyOSError::new_err)?;
        self.created.push(fairyflow_raster::image_cache::image_file(
            &self.context,
            &path,
        ));
        Ok((path, size.w, size.h, x, y))
    }

    /// The project folder.
    fn project_root(&self) -> std::path::PathBuf {
        self.root.clone()
    }

    /// Asks for an image element to be opened in its program after the command.
    fn request_edit(&mut self, scene: &str, id: &str) -> PyResult<()> {
        let element = self.find(scene, id)?;
        if !matches!(element.kind(), fairyflow_core::model::ElementKind::Image(_)) {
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

    /// The names an element or variable cannot have.
    #[staticmethod]
    fn reserved_names() -> Vec<String> {
        fairyflow_core::ids::RESERVED
            .iter()
            .map(|n| n.to_string())
            .collect()
    }

    /// The elements an element's expressions read, as `(property, element ID)`.
    fn references(&self, scene: &str, id: &str) -> PyResult<Vec<(String, String)>> {
        let target = self.scene(&scene_id(scene)?)?;
        Ok(
            fairyflow_core::expr::scope::references(target, &element_id(id)?)
                .into_iter()
                .map(|(key, to)| (key.name().to_string(), to.to_string()))
                .collect(),
        )
    }

    // ----- Variables (feature 017) -----
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dash_key_takes_a_list_of_numbers() {
        let value = |json: &str| serde_json::from_str::<Value>(json).unwrap();
        let TrackValue::Dash(lengths) = track_value(Property::Dash, &value("[12, 6]")).unwrap()
        else {
            panic!("a list for dash is a pattern, not a point");
        };
        assert_eq!(lengths.len(), 2);
        for wrong in ["12", "\"12 6\"", "[12, \"x\"]", "[12, null]", "[1e300]"] {
            assert!(
                track_value(Property::Dash, &value(wrong)).is_err(),
                "{wrong}"
            );
        }
    }
}
