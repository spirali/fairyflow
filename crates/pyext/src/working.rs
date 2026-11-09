//! The document as the console language sees it: a private working copy.

use ff2_core::{
    Color, Coord, Document, Element, ElementId, ElementKind, IdAllocator, Op, OpError, Rect, Scene,
    SceneId, Stroke, WorkingDocument,
};
use ff2_project::random::new_scene_id;
use pyo3::exceptions::{PyLookupError, PyValueError};
use pyo3::prelude::*;

type ElementData = (
    String,
    Option<String>,
    &'static str,
    f64,
    f64,
    f64,
    f64,
    String,
    Option<String>,
    f64,
    f64,
);

#[pyclass]
pub struct ConsoleDocument {
    working: WorkingDocument,
    current: SceneId,
    selection: Vec<ElementId>,
    copy_history: Vec<(SceneId, SceneId)>,
}

fn py_error(error: OpError) -> PyErr {
    match error {
        OpError::UnknownScene(_) | OpError::UnknownElement(_) => {
            PyLookupError::new_err(error.to_string())
        }
        other => PyValueError::new_err(other.to_string()),
    }
}

fn coord(value: f64) -> PyResult<Coord> {
    Coord::from_f64(value).map_err(|e| PyValueError::new_err(e.to_string()))
}

fn color(text: &str) -> PyResult<Color> {
    Color::parse(text).map_err(|e| PyValueError::new_err(e.to_string()))
}

fn scene_id(text: &str) -> PyResult<SceneId> {
    SceneId::parse(text).map_err(|_| PyLookupError::new_err(format!("no scene with ID {text}")))
}

fn element_id(text: &str) -> PyResult<ElementId> {
    ElementId::parse(text).map_err(|_| PyLookupError::new_err(format!("no element with ID {text}")))
}

impl ConsoleDocument {
    pub fn new(
        document: Document,
        allocator: IdAllocator,
        current: SceneId,
        selection: Vec<ElementId>,
    ) -> ConsoleDocument {
        ConsoleDocument {
            working: WorkingDocument::new(document, allocator),
            current,
            selection,
            copy_history: Vec::new(),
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

    fn apply(&mut self, op: Op) -> PyResult<()> {
        self.working.apply(op).map_err(py_error)
    }

    fn scene_position(&self, id: &SceneId) -> PyResult<usize> {
        self.working
            .document()
            .scenes()
            .iter()
            .position(|s| s.id() == id)
            .ok_or_else(|| PyLookupError::new_err(format!("no scene with ID {id}")))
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

    fn element_ids(&self, scene: &str) -> PyResult<Vec<String>> {
        Ok(self
            .scene(&scene_id(scene)?)?
            .elements()
            .iter()
            .map(|e| e.id().to_string())
            .collect())
    }

    fn element_names(&self, scene: &str) -> PyResult<Vec<(String, String)>> {
        Ok(self
            .scene(&scene_id(scene)?)?
            .elements()
            .iter()
            .filter_map(|e| e.name().map(|n| (n.to_string(), e.id().to_string())))
            .collect())
    }

    fn element(&self, scene: &str, id: &str) -> PyResult<ElementData> {
        let element_id_value = element_id(id)?;
        let element = self
            .scene(&scene_id(scene)?)?
            .element(&element_id_value)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let ElementKind::Rect(rect) = element.kind();
        let (stroke_color, stroke_width) = match rect.stroke() {
            Some(stroke) => (Some(stroke.color.to_string()), stroke.width.to_f64()),
            None => (None, 0.0),
        };
        Ok((
            element.id().to_string(),
            element.name().map(str::to_string),
            element.kind().name(),
            rect.x().to_f64(),
            rect.y().to_f64(),
            rect.w().to_f64(),
            rect.h().to_f64(),
            rect.fill().to_string(),
            stroke_color,
            stroke_width,
            rect.corner_radius().to_f64(),
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn set_rect(
        &mut self,
        scene: &str,
        id: &str,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        fill: &str,
        stroke: Option<(String, f64)>,
        corner_radius: f64,
    ) -> PyResult<()> {
        let stroke = match stroke {
            Some((stroke_color, width)) => Some(Stroke {
                color: color(&stroke_color)?,
                width: coord(width)?,
            }),
            None => None,
        };
        let rect = Rect::new(
            (coord(x)?, coord(y)?),
            (coord(w)?, coord(h)?),
            color(fill)?,
            stroke,
            coord(corner_radius)?,
        );
        self.apply(Op::SetRect {
            scene: scene_id(scene)?,
            id: element_id(id)?,
            rect,
        })
    }

    fn set_position(&mut self, scene: &str, id: &str, x: f64, y: f64) -> PyResult<()> {
        self.apply(Op::SetElementPosition {
            scene: scene_id(scene)?,
            id: element_id(id)?,
            x: coord(x)?,
            y: coord(y)?,
        })
    }

    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (scene, x, y, w, h, fill=None, stroke=None, stroke_width=None, corner_radius=None, name=None))]
    fn insert_rect(
        &mut self,
        scene: &str,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        fill: Option<&str>,
        stroke: Option<&str>,
        stroke_width: Option<f64>,
        corner_radius: Option<f64>,
        name: Option<String>,
    ) -> PyResult<String> {
        let scene = scene_id(scene)?;
        let defaults = self.working.document().settings().defaults.clone();
        let stroke_color = match stroke {
            Some(text) => Some(color(text)?),
            None => defaults.stroke,
        };
        let width = match stroke_width {
            Some(value) => coord(value)?,
            None => defaults.stroke_width,
        };
        let stroke = stroke_color
            .filter(|_| width > Coord::ZERO)
            .map(|color| Stroke { color, width });
        let fill = match fill {
            Some(text) => color(text)?,
            None => defaults.fill,
        };
        let radius = match corner_radius {
            Some(value) => coord(value)?,
            None => defaults.corner_radius,
        };
        let rect = Rect::new(
            (coord(x)?, coord(y)?),
            (coord(w)?, coord(h)?),
            fill,
            stroke,
            radius,
        );
        let index = self.scene(&scene)?.elements().len();
        let id = self
            .working
            .next_element_id(&scene, "rect")
            .map_err(py_error)?;
        self.apply(Op::InsertElement {
            scene: scene.clone(),
            index,
            element: Element::new(id.clone(), ElementKind::Rect(rect)),
        })?;
        if name.is_some() {
            self.apply(Op::RenameElement {
                scene,
                id: id.clone(),
                name,
            })?;
        }
        Ok(id.to_string())
    }

    fn remove_element(&mut self, scene: &str, id: &str) -> PyResult<()> {
        self.apply(Op::RemoveElement {
            scene: scene_id(scene)?,
            id: element_id(id)?,
        })
    }

    #[pyo3(signature = (scene, id, name=None))]
    fn rename_element(&mut self, scene: &str, id: &str, name: Option<String>) -> PyResult<()> {
        self.apply(Op::RenameElement {
            scene: scene_id(scene)?,
            id: element_id(id)?,
            name,
        })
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
