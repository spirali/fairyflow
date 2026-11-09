//! The document as the console language sees it: a private working copy.

use ff2_core::eval::evaluate_after;
use ff2_core::ids::is_available_for_new_name;
use ff2_core::{
    Document, Element, ElementId, ElementKind, IdAllocator, Op, OpError, Part, Placement,
    ResolvedScene, Scene, SceneId, WorkingDocument, bake_dependents,
};
use ff2_project::random::new_scene_id;
use ff2_raster::RenderContext;
use pyo3::exceptions::{PyLookupError, PyValueError};
use pyo3::prelude::*;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[pyclass]
pub struct ConsoleDocument {
    working: WorkingDocument,
    current: SceneId,
    selection: Vec<ElementId>,
    copy_history: Vec<(SceneId, SceneId)>,
    context: Arc<RenderContext>,
    /// Scenes evaluated since the last edit.
    evaluated: Mutex<HashMap<SceneId, Arc<ResolvedScene>>>,
    /// The latest evaluation of each scene, even if stale.
    previous: Mutex<HashMap<SceneId, Arc<ResolvedScene>>>,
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

/// Gives every element of a copied tree a fresh ID, keeping relations inside it.
fn assign_fresh_ids(
    value: &mut Value,
    ids: &mut impl FnMut(&str) -> PyResult<String>,
) -> PyResult<()> {
    let mapping = &mut HashMap::new();
    fn visit(
        value: &mut Value,
        ids: &mut impl FnMut(&str) -> PyResult<String>,
        mapping: &mut HashMap<String, String>,
    ) -> PyResult<()> {
        let object = value.as_object_mut().expect("elements are objects");
        object.remove("name");
        let old = object["id"].as_str().expect("IDs are text").to_string();
        let prefix = ElementId::parse(&old)
            .map_err(value_error)?
            .prefix()
            .to_string();
        let fresh = ids(&prefix)?;
        mapping.insert(old, fresh.clone());
        object.insert("id".to_string(), Value::String(fresh));
        if let Some(Value::Array(children)) = object.get_mut("children") {
            for child in children {
                visit(child, ids, mapping)?;
            }
        }
        Ok(())
    }
    fn remap(value: &mut Value, mapping: &HashMap<String, String>) {
        let object = value.as_object_mut().expect("elements are objects");
        if let Some(Value::Object(at)) = object.get_mut("at")
            && let Some(fresh) = at
                .get("ref")
                .and_then(Value::as_str)
                .and_then(|r| mapping.get(r))
        {
            at.insert("ref".to_string(), Value::String(fresh.clone()));
        }
        if let Some(Value::Array(children)) = object.get_mut("children") {
            for child in children {
                remap(child, mapping);
            }
        }
    }
    visit(value, ids, mapping)?;
    remap(value, mapping);
    Ok(())
}

impl ConsoleDocument {
    pub fn new(
        document: Document,
        allocator: IdAllocator,
        current: SceneId,
        selection: Vec<ElementId>,
        context: Arc<RenderContext>,
        previous: Option<ResolvedScene>,
    ) -> ConsoleDocument {
        let previous = previous
            .map(|resolved| HashMap::from([(current.clone(), Arc::new(resolved))]))
            .unwrap_or_default();
        ConsoleDocument {
            working: WorkingDocument::new(document, allocator),
            current,
            selection,
            copy_history: Vec::new(),
            context,
            evaluated: Mutex::new(HashMap::new()),
            previous: Mutex::new(previous),
        }
    }

    /// The collected ops, allocator state and history copies.
    pub fn finish(&mut self) -> (Vec<Op>, IdAllocator, Vec<(SceneId, SceneId)>) {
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
        let previous = self.previous.lock().unwrap().get(scene).cloned();
        let resolved = Arc::new(evaluate_after(
            previous.as_deref(),
            target,
            self.working.document().settings(),
            0,
            0.0,
            &*self.context,
        ));
        self.evaluated
            .lock()
            .unwrap()
            .insert(scene.clone(), resolved.clone());
        self.previous
            .lock()
            .unwrap()
            .insert(scene.clone(), resolved.clone());
        Ok(resolved)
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

    /// The project's defaults, as `{name: value}` JSON.
    fn defaults_json(&self) -> String {
        let defaults = &self.working.document().settings().defaults;
        serde_json::json!({
            "fill": defaults.fill.to_string(),
            "stroke": defaults.stroke.map(|c| c.to_string()),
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
            if let Some(name) = e.name() {
                names.push((name.to_string(), e.id().to_string()));
            }
        });
        Ok(names)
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
        if name.is_some() {
            self.apply(Op::RenameElement {
                scene,
                id: id.clone(),
                name,
            })?;
        }
        Ok(id.to_string())
    }

    /// Copies an element next to the original and returns the copy's ID.
    fn duplicate_element(&mut self, scene: &str, id: &str) -> PyResult<String> {
        let source = self.find(scene, id)?;
        let mut value = serde_json::to_value(source).map_err(value_error)?;
        let (parent, index) = self.locate(scene, id)?;
        let scene = scene_id(scene)?;
        let mut ids = |prefix: &str| -> PyResult<String> {
            self.working
                .next_element_id(&scene, prefix)
                .map(|id| id.to_string())
                .map_err(py_error)
        };
        assign_fresh_ids(&mut value, &mut ids)?;
        let element: Element = serde_json::from_value(value).map_err(value_error)?;
        let fresh = element.id().to_string();
        let parent = parent.as_deref().map(element_id).transpose()?;
        self.insert_at(&scene, parent, Some(index + 1), element)?;
        Ok(fresh)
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

    /// The position `x` and `y` report, on the slide.
    fn position(&self, scene: &str, id: &str) -> PyResult<(f64, f64)> {
        let id_value = element_id(id)?;
        let resolved = self.resolved(&scene_id(scene)?)?;
        resolved
            .get(&id_value)
            .map(|e| e.slide_position())
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))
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

    /// Fixes an element so `x` and `y` report this position on the slide.
    fn place(&mut self, scene: &str, id: &str, x: f64, y: f64) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let id_value = element_id(id)?;
        let resolved = self.resolved(&scene_value)?;
        let current = resolved
            .get(&id_value)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let (from_x, from_y) = current.slide_position();
        let (dx, dy) = resolved.delta_to_parent(&id_value, x - from_x, y - from_y);
        let placement = Placement::at(coord(current.local.x + dx)?, coord(current.local.y + dy)?);
        self.apply(Op::SetPlacement {
            scene: scene_value,
            id: id_value,
            placement,
        })
    }

    /// Moves by a distance on the slide. A relation keeps itself and changes its offset.
    fn move_by(&mut self, scene: &str, id: &str, dx: f64, dy: f64) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let id_value = element_id(id)?;
        let resolved = self.resolved(&scene_value)?;
        let (local_dx, local_dy) = resolved.delta_to_parent(&id_value, dx, dy);
        let placement = match self.find(scene, id)?.placement().clone() {
            Placement::Absolute { x, y } => {
                Placement::at(coord(x.to_f64() + local_dx)?, coord(y.to_f64() + local_dy)?)
            }
            Placement::Relative(mut relative) => {
                relative.dx = coord(relative.dx.to_f64() + local_dx)?;
                relative.dy = coord(relative.dy.to_f64() + local_dy)?;
                Placement::Relative(relative)
            }
        };
        self.apply(Op::SetPlacement {
            scene: scene_value,
            id: id_value,
            placement,
        })
    }

    /// Removes an element, fixing anything that related to it where it is now.
    fn remove_element(&mut self, scene: &str, id: &str) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let id_value = element_id(id)?;
        let resolved = self.resolved(&scene_value)?;
        let ops = bake_dependents(
            self.scene(&scene_value)?,
            &resolved,
            std::slice::from_ref(&id_value),
        );
        for op in ops {
            self.apply(op)?;
        }
        self.apply(Op::RemoveElement {
            scene: scene_value,
            id: id_value,
        })
    }

    #[pyo3(signature = (scene, id, name=None))]
    fn rename_element(&mut self, scene: &str, id: &str, name: Option<String>) -> PyResult<()> {
        check_new_name(name.as_deref())?;
        self.apply(Op::RenameElement {
            scene: scene_id(scene)?,
            id: element_id(id)?,
            name,
        })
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
