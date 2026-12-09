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

    /// The slide camera's zoom and focus at the playhead, as played (feature 036).
    pub(super) fn scene_camera(&self, id: &str) -> PyResult<(f64, (f64, f64))> {
        let resolved = self.resolved(&scene_id(id)?)?;
        let (w, h) = resolved.slide_size;
        Ok(resolved
            .played_slide_camera
            .map_or((1.0, (w / 2.0, h / 2.0)), |c| (c.zoom, c.focus)))
    }

    /// Sets the slide camera's zoom and focus at the playhead: a key on a keyed member, else
    /// its stored value; a binding is replaced. `clear_focus` goes back to the slide centre.
    #[pyo3(signature = (id, zoom=None, focus=None, clear_focus=false))]
    pub(super) fn set_scene_camera(
        &mut self,
        id: &str,
        zoom: Option<f64>,
        focus: Option<(f64, f64)>,
        clear_focus: bool,
    ) -> PyResult<()> {
        let scene_value = scene_id(id)?;
        let (segment_index, ms) = self.at_for(&scene_value);
        let scene = self.scene(&scene_value)?;
        let segment = *scene.segments()[segment_index].id();
        let ease = self.working.document().settings().transition_ease;
        let mut camera = scene.camera().clone();
        let mut changes: Vec<(Property, Option<TrackValue>)> = Vec::new();
        if let Some(zoom) = zoom {
            changes.push((Property::Zoom, Some(camera_zoom(zoom)?)));
        }
        if let Some(point) = focus {
            changes.push((Property::Focus, Some(camera_focus(point)?)));
        } else if clear_focus {
            changes.push((Property::Focus, None));
        }
        for (property, value) in changes {
            let key = property.as_prop_key().expect("zoom and focus are keys");
            camera.exprs.remove(&key);
            match (camera.tracks.get_mut(&property), value) {
                (Some(track), Some(value)) => {
                    let new = fairyflow_core::Key {
                        seg: segment,
                        at: ms.round() as u32,
                        v: value,
                        ease,
                    };
                    fairyflow_core::timeline::put_key(scene, track, new, true);
                }
                (_, value) => {
                    camera.tracks.remove(&property);
                    match (property, value) {
                        (Property::Zoom, Some(TrackValue::Number(zoom))) => camera.zoom = zoom,
                        (Property::Focus, Some(TrackValue::Point(x, y))) => {
                            camera.focus = Some((x, y))
                        }
                        (Property::Focus, None) => camera.focus = None,
                        _ => {}
                    }
                }
            }
        }
        if camera == *scene.camera() {
            return Ok(());
        }
        self.apply(Op::SetSceneCamera {
            scene: scene_value,
            camera,
        })
    }

    /// Keys the slide camera's zoom and focus at `at_ms` into a segment (the playhead's moment
    /// by default), replacing a binding.
    #[pyo3(signature = (id, zoom=None, focus=None, at_ms=None, segment=None, ease=None))]
    pub(super) fn key_scene_camera(
        &mut self,
        id: &str,
        zoom: Option<f64>,
        focus: Option<(f64, f64)>,
        at_ms: Option<f64>,
        segment: Option<usize>,
        ease: Option<&str>,
    ) -> PyResult<()> {
        let scene_value = scene_id(id)?;
        let (playhead_segment, playhead_ms) = self.at_for(&scene_value);
        let scene = self.scene(&scene_value)?;
        let index = segment.unwrap_or(playhead_segment);
        let segment = *scene
            .segments()
            .get(index)
            .ok_or_else(|| PyValueError::new_err("no such segment"))?
            .id();
        let at = at_ms.unwrap_or(playhead_ms);
        if !at.is_finite() || at < 0.0 || at > f64::from(u32::MAX) {
            return Err(PyValueError::new_err("that time is out of range"));
        }
        let ease = match ease {
            Some(text) => easing(text)?,
            None => self.working.document().settings().transition_ease,
        };
        let mut camera = scene.camera().clone();
        let mut keyed = Vec::new();
        if let Some(zoom) = zoom {
            keyed.push((Property::Zoom, camera_zoom(zoom)?));
        }
        if let Some(point) = focus {
            keyed.push((Property::Focus, camera_focus(point)?));
        }
        for (property, value) in keyed {
            camera
                .exprs
                .remove(&property.as_prop_key().expect("zoom and focus are keys"));
            let track = camera.tracks.entry(property).or_default();
            let new = fairyflow_core::Key {
                seg: segment,
                at: at.round() as u32,
                v: value,
                ease,
            };
            fairyflow_core::timeline::put_key(scene, track, new, false);
        }
        self.apply(Op::SetSceneCamera {
            scene: scene_value,
            camera,
        })
    }

    /// Binds the slide camera's `zoom` or `focus` to expression text in slide content
    /// coordinates, or unbinds it with `None` (keeping its value at the playhead).
    #[pyo3(signature = (id, name, text=None))]
    pub(super) fn bind_scene_camera(
        &mut self,
        id: &str,
        name: &str,
        text: Option<&str>,
    ) -> PyResult<()> {
        let scene_value = scene_id(id)?;
        let key = camera_key(name)?;
        let (zoom, focus) = self.scene_camera(id)?;
        let now = match key {
            PropKey::Zoom => camera_zoom(zoom)?,
            _ => camera_focus(focus)?,
        };
        let scene = self.scene(&scene_value)?;
        let mut camera = scene.camera().clone();
        let property = key.as_property().expect("zoom and focus are keys");
        camera.tracks.remove(&property);
        match text {
            Some(text) => {
                let expr = fairyflow_core::expr::Expr::parse(text, key)
                    .map_err(|e| PyValueError::new_err(format!("scene.{name}: {e}")))?
                    .with_fallback(now);
                camera.exprs.insert(key, expr);
            }
            None => {
                camera.exprs.remove(&key);
                match now {
                    TrackValue::Number(zoom) => camera.zoom = zoom,
                    TrackValue::Point(x, y) => camera.focus = Some((x, y)),
                    _ => {}
                }
            }
        }
        self.apply(Op::SetSceneCamera {
            scene: scene_value,
            camera,
        })
    }

    /// The slide camera's keys of `zoom` or `focus`, as `keys` gives an element's.
    pub(super) fn scene_camera_keys(
        &self,
        id: &str,
        name: &str,
    ) -> PyResult<Vec<(usize, u32, String, String)>> {
        let key = camera_key(name)?;
        let scene = self.scene(&scene_id(id)?)?;
        let property = key.as_property().expect("zoom and focus are keys");
        scene
            .camera()
            .tracks
            .get(&property)
            .map(Vec::as_slice)
            .unwrap_or(&[])
            .iter()
            .map(|key| {
                let ease = serde_json::to_value(key.ease).map_err(value_error)?;
                Ok((
                    scene.segment_index(&key.seg).unwrap_or(0),
                    key.at,
                    console_json(&key.v)?,
                    ease.as_str().unwrap_or_default().to_string(),
                ))
            })
            .collect()
    }

    /// The expression text the slide camera's `zoom` or `focus` is bound to, if any.
    pub(super) fn scene_camera_expr(&self, id: &str, name: &str) -> PyResult<Option<String>> {
        let key = camera_key(name)?;
        let scene = self.scene(&scene_id(id)?)?;
        Ok(scene.camera().exprs.get(&key).map(|e| e.text().to_string()))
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

fn camera_key(name: &str) -> PyResult<PropKey> {
    match name {
        "zoom" => Ok(PropKey::Zoom),
        "focus" => Ok(PropKey::Focus),
        other => Err(PyValueError::new_err(format!(
            "scene has no member \"{other}\""
        ))),
    }
}

fn camera_zoom(zoom: f64) -> PyResult<TrackValue> {
    if !(zoom.is_finite() && zoom > 0.0) {
        return Err(PyValueError::new_err(format!(
            "scene.zoom: must be greater than 0, got {zoom}"
        )));
    }
    fairyflow_core::Ratio::from_f64(zoom)
        .map(TrackValue::Number)
        .map_err(value_error)
}

fn camera_focus((x, y): (f64, f64)) -> PyResult<TrackValue> {
    match (
        fairyflow_core::Coord::from_f64(x),
        fairyflow_core::Coord::from_f64(y),
    ) {
        (Ok(x), Ok(y)) => Ok(TrackValue::Point(x, y)),
        _ => Err(PyValueError::new_err("scene.focus: expected a point")),
    }
}
