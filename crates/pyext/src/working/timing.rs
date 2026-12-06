//! Timing of the console document.

use super::*;

#[pymethods]
impl ConsoleDocument {
    /// The segments of a scene, as `(cue, milliseconds)`.
    pub(super) fn segments(&self, scene: &str) -> PyResult<Vec<(Option<String>, u32)>> {
        let target = self.scene(&scene_id(scene)?)?;
        Ok(target
            .segments()
            .iter()
            .zip(target.durations())
            .map(|(s, duration)| (s.cue().map(str::to_string), duration))
            .collect())
    }

    pub(super) fn playhead(&self) -> (usize, f64) {
        self.playhead
    }

    pub(super) fn set_playhead(&mut self, index: usize, ms: f64) -> PyResult<()> {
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
    pub(super) fn add_cue(&mut self, name: Option<String>) -> PyResult<()> {
        let current = self.current.clone();
        let scene = self.scene(&current)?;
        let (index, ms) = self.playhead;
        let edit = add_cue(
            scene,
            &self.working.document().settings().constants,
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
    pub(super) fn change_time(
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
            fairyflow_core::timeline::insert_time(
                target,
                &self.working.document().settings().constants,
                index,
                at,
                amount_ms,
            )
        } else {
            fairyflow_core::timeline::remove_time(target, index, at, amount_ms)
        }
        .map_err(py_error)?;
        let changed = !ops.is_empty();
        self.apply_all(ops)?;
        Ok(changed)
    }

    /// Retimes segment `index` to last `ms` (every key in it scales), moving the playhead with
    /// it when it is in that segment. Returns whether anything changed.
    pub(super) fn set_duration(&mut self, scene: &str, index: usize, ms: f64) -> PyResult<bool> {
        let scene_value = scene_id(scene)?;
        let target = self.scene(&scene_value)?;
        let Some(&old) = target.durations().get(index) else {
            return Err(PyValueError::new_err("that segment does not exist"));
        };
        let ops = fairyflow_core::timeline::set_duration(target, index, ms).map_err(py_error)?;
        if ops.is_empty() {
            return Ok(false);
        }
        self.apply_all(ops)?;
        if scene_value == self.current && self.playhead.0 == index {
            let new = f64::from(fairyflow_core::timeline::round_to_frame(ms));
            let at = self.playhead.1;
            self.playhead.1 = if at >= f64::from(old) {
                new
            } else {
                f64::from(fairyflow_core::timeline::round_to_frame(
                    at * new / f64::from(old),
                ))
            };
            self.evaluated.lock().unwrap().clear();
        }
        Ok(true)
    }

    /// Adds an empty segment at the end of the scene.
    pub(super) fn append_segment(&mut self, scene: &str) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let target = self.scene(&scene_value)?;
        let last = target.segments().len() - 1;
        let at = f64::from(target.durations()[last]);
        let edit = add_cue(
            target,
            &self.working.document().settings().constants,
            last,
            at,
            None,
        )
        .map_err(py_error)?;
        self.apply_all(edit.ops)
    }

    pub(super) fn delete_cue(&mut self, scene: &str, index: usize) -> PyResult<()> {
        let ops = delete_cue(self.scene(&scene_id(scene)?)?, index).map_err(py_error)?;
        self.apply_all(ops)
    }

    #[pyo3(signature = (scene, index, name=None))]
    pub(super) fn rename_cue(
        &mut self,
        scene: &str,
        index: usize,
        name: Option<String>,
    ) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let id = *self
            .scene(&scene_value)?
            .segments()
            .get(index)
            .ok_or_else(|| PyLookupError::new_err("no such segment"))?
            .id();
        self.apply(Op::RenameCue {
            scene: scene_value,
            id,
            name,
        })
    }

    /// The segment positions an element is born in and dies at the end of.
    pub(super) fn lifetime(
        &self,
        scene: &str,
        id: &str,
    ) -> PyResult<(Option<usize>, Option<usize>)> {
        let target = self.scene(&scene_id(scene)?)?;
        let lifetime = self.find(scene, id)?.lifetime();
        let index =
            |segment: &Option<SegmentId>| segment.as_ref().and_then(|s| target.segment_index(s));
        Ok((index(&lifetime.from), index(&lifetime.to)))
    }

    #[pyo3(signature = (scene, id, from=None, to=None))]
    pub(super) fn set_lifetime(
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
                        .map(|s| *s.id())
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

    pub(super) fn alive(&self, scene: &str, id: &str) -> PyResult<bool> {
        let id_value = element_id(id)?;
        let resolved = self.resolved(&scene_id(scene)?)?;
        resolved
            .get(&id_value)
            .map(|e| e.alive)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))
    }

    #[pyo3(signature = (scene, id, fade_ms=None, wipe=None, wipe_ms=0))]
    pub(super) fn born_here(
        &mut self,
        scene: &str,
        id: &str,
        fade_ms: Option<u32>,
        wipe: Option<&str>,
        wipe_ms: u32,
    ) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let index = self.playhead.0;
        let wipe = wipe
            .map(|name| wipe_direction(name).map(|d| (d, wipe_ms)))
            .transpose()?;
        let ops = born_here(
            self.scene(&scene_value)?,
            &[element_id(id)?],
            index,
            fade_ms,
            wipe,
            self.working.document().settings(),
        )
        .map_err(py_error)?;
        self.apply_all(ops)
    }

    /// Whether changes to these properties go through the animation rules.
    /// Whether any of the properties has keys, whatever the record mode.
    pub(super) fn has_keys(
        &self,
        scene: &str,
        id: &str,
        properties: Vec<String>,
    ) -> PyResult<bool> {
        let element = self.find(scene, id)?;
        for name in properties {
            if element.track(property(&name)?).is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) fn is_animated(
        &self,
        scene: &str,
        id: &str,
        properties: Vec<String>,
    ) -> PyResult<bool> {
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
}
