//! Scenes of the console document.

use super::*;

#[pymethods]
impl ConsoleDocument {
    #[pyo3(signature = (after, name=None))]
    pub(super) fn add_scene(&mut self, after: &str, name: Option<String>) -> PyResult<String> {
        let index = self.scene_position(&scene_id(after)?)? + 1;
        let name = name.unwrap_or_else(|| self.working.document().next_scene_name());
        let scene = Scene::new(new_scene_id(), name, Vec::new());
        let id = scene.id().to_string();
        self.apply(Op::InsertScene { index, scene })?;
        Ok(id)
    }

    #[pyo3(signature = (source, name=None, with_history=false))]
    pub(super) fn duplicate_scene(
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

    pub(super) fn rename_scene(&mut self, id: &str, name: String) -> PyResult<()> {
        self.apply(Op::RenameScene {
            id: scene_id(id)?,
            name,
        })
    }

    /// A scene's own background as `#rrggbbaa`, or `None` when it uses the project's.
    pub(super) fn scene_background(&self, id: &str) -> PyResult<Option<String>> {
        Ok(self
            .scene(&scene_id(id)?)?
            .background()
            .map(|c| c.to_string()))
    }

    /// Gives a group a direction (`row`, `column` or `None`), keeping its children where they are
    /// when it is turned off. Returns how many children lost a relation.
    #[pyo3(signature = (scene, id, direction))]
    pub(super) fn set_direction(
        &mut self,
        scene: &str,
        id: &str,
        direction: Option<&str>,
    ) -> PyResult<Vec<(String, String)>> {
        let scene_value = scene_id(scene)?;
        let direction = match direction {
            None => None,
            Some("row") => Some(fairyflow_core::Direction::Row),
            Some("column") => Some(fairyflow_core::Direction::Column),
            Some(other) => return Err(value_error(format!("unknown direction {other}"))),
        };
        let resolved = self.resolved(&scene_value)?;
        let (ops, dropped) = fairyflow_core::layout::direction_ops(
            self.scene(&scene_value)?,
            &resolved,
            &element_id(id)?,
            direction,
        )
        .map_err(py_error)?;
        self.apply_all(ops)?;
        // What the command dropped without naming it, as `(element, member)` pairs.
        Ok(dropped
            .into_iter()
            .map(
                |fairyflow_core::SideEffect::BindingDropped { element, member }| {
                    (element.to_string(), member)
                },
            )
            .collect())
    }

    /// Sets a scene's own background from a CSS color, or `None` for the project's.
    #[pyo3(signature = (id, color))]
    pub(super) fn set_scene_background(&mut self, id: &str, color: Option<&str>) -> PyResult<()> {
        let id = scene_id(id)?;
        let background = color
            .map(|text| fairyflow_core::ColorRef::parse(text).map_err(value_error))
            .transpose()?;
        if self.scene(&id)?.background() == background.as_ref() {
            return Ok(());
        }
        self.apply(Op::SetSceneBackground { id, background })
    }

    /// Sets the project's default background from a CSS color.
    pub(super) fn set_project_background(&mut self, color: &str) -> PyResult<()> {
        let background = fairyflow_core::ColorRef::parse(color).map_err(value_error)?;
        let mut settings = self.working.document().settings().clone();
        if settings.background == background {
            return Ok(());
        }
        settings.background = background;
        self.apply(Op::SetProjectSettings { settings })
    }

    pub(super) fn move_scene(&mut self, id: &str, index: usize) -> PyResult<()> {
        self.apply(Op::MoveScene {
            id: scene_id(id)?,
            index,
        })
    }

    pub(super) fn delete_scene(&mut self, id: &str) -> PyResult<()> {
        self.apply(Op::RemoveScene { id: scene_id(id)? })
    }
}
