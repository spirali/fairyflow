//! Keys of the console document.

use super::*;

#[pymethods]
impl ConsoleDocument {
    /// Changes properties at the playhead, from a `{property: value}` JSON object.
    pub(super) fn edit(&mut self, scene: &str, id: &str, changes: &str) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let id_value = element_id(id)?;
        let mut edits = Vec::new();
        for (name, value) in parse_object(changes)? {
            let property = property(&name)?;
            edits.push((id_value, property, track_value(property, &value)?));
        }
        self.edit_values(&scene_value, edits)
    }

    /// A property's value as JSON: at the playhead, or at `ms` into segment `index` when
    /// either is given (the other defaults to the playhead's).
    #[pyo3(signature = (scene, id, name, index=None, ms=None))]
    pub(super) fn value_of(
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
            && let Some(bound) = fairyflow_core::eval::evaluate_binding_with(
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
        // An unset focus is the box centre (feature 036).
        let current_focus = if wanted == Property::Focus {
            Some(self.camera_of(scene, id)?.1)
        } else {
            None
        };
        let value = fairyflow_core::timeline::value_at_with(
            target,
            self.find(scene, id)?,
            wanted,
            (index, ms),
            &self.working.document().settings().constants,
            current_focus,
        );
        console_json(&value)
    }

    /// A group's zoom and focus at the playhead as `(zoom, (x, y))`, as playback shows them
    /// (feature 036): keyed, bound or stored, with the focus in the group's content frame and
    /// the box centre when unset.
    pub(super) fn camera_of(&self, scene: &str, id: &str) -> PyResult<(f64, (f64, f64))> {
        let resolved = self.resolved(&scene_id(scene)?)?;
        let element = resolved
            .get(&element_id(id)?)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        Ok(match element.played_camera {
            Some(camera) => (camera.zoom, camera.focus),
            None => (1.0, element.local_bounds.center()),
        })
    }

    /// Keys one property at a moment with the value of the last key before it, so it stays
    /// still until then. A key already there takes that value and keeps its easing.
    #[pyo3(signature = (scene, id, name, index=None, ms=None, ease=None))]
    pub(super) fn hold_key(
        &mut self,
        scene: &str,
        id: &str,
        name: &str,
        index: Option<usize>,
        ms: Option<f64>,
        ease: Option<&str>,
    ) -> PyResult<()> {
        use fairyflow_core::key_edit::{KeyEdit, apply};
        let scene_value = scene_id(scene)?;
        let target = self.scene(&scene_value)?;
        let (playhead_index, playhead_ms) = self.at_for(&scene_value);
        let segment = *target
            .segments()
            .get(index.unwrap_or(playhead_index))
            .ok_or_else(|| PyValueError::new_err("that segment does not exist"))?
            .id();
        let at = ms.unwrap_or(playhead_ms);
        if !at.is_finite() || at < 0.0 || at > f64::from(u32::MAX) {
            return Err(PyValueError::new_err("that time is out of range"));
        }
        let ease = match ease {
            Some(text) => easing(text)?,
            None => self.working.document().settings().transition_ease,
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
            &self.working.document().settings().constants,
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
    pub(super) fn edit_keys(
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
        use fairyflow_core::key_edit::{KeyEdit, KeyPick, apply};
        let scene_value = scene_id(scene)?;
        let id_value = element_id(id)?;
        let target = self.scene(&scene_value)?;
        // The slide camera's keys, named by the slide owner (feature 036).
        let slide_tracks;
        let tracks = if id_value == fairyflow_core::ElementId::slide_owner() {
            slide_tracks = target.camera().tracks.clone();
            &slide_tracks
        } else {
            self.find(scene, id)?.tracks()
        };
        let (playhead_index, _) = self.at_for(&scene_value);
        let position = index.unwrap_or(playhead_index);
        let segment = *target
            .segments()
            .get(position)
            .ok_or_else(|| PyValueError::new_err("that segment does not exist"))?
            .id();
        let named = !names.is_empty();
        let properties: Vec<Property> = if named {
            names.iter().map(|n| property(n)).collect::<PyResult<_>>()?
        } else {
            tracks.keys().copied().collect()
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
        let seconds = |ms: u32| fairyflow_core::number::seconds(f64::from(ms));
        let mut picks = Vec::new();
        for &property in &properties {
            let keys: Vec<u32> = tracks
                .get(&property)
                .map_or(&[][..], Vec::as_slice)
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
                element: id_value,
                property,
                variable: None,
                segment,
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
            &self.working.document().settings().constants,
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
    pub(super) fn position_slots(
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
                &self.working.document().settings().constants,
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
    pub(super) fn set_key(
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
        let target = self.scene(&scene_value)?;
        let (playhead_index, playhead_ms) = self.at_for(&scene_value);
        let segment = *target
            .segments()
            .get(index.unwrap_or(playhead_index))
            .ok_or_else(|| PyValueError::new_err("that segment does not exist"))?
            .id();
        let at = ms.unwrap_or(playhead_ms);
        if !at.is_finite() || at < 0.0 || at > f64::from(u32::MAX) {
            return Err(PyValueError::new_err("that time is out of range"));
        }
        let default_ease = self.working.document().settings().transition_ease;
        let ease = match ease {
            Some(text) => easing(text)?,
            None => default_ease,
        };
        let key = Key {
            seg: segment,
            at: at.round() as u32,
            v,
            ease,
        };
        let resolved = self.resolved(&scene_value)?;
        let ops = set_key_ops(
            self.scene(&scene_value)?,
            &id_value,
            property,
            key,
            Some(&resolved),
        )
        .map_err(py_error)?;
        self.apply_all(ops)
    }

    /// The keys of one property, as `(segment position, ms, value JSON, easing)`.
    pub(super) fn keys(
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
                    console_json(&key.v)?,
                    ease.as_str().unwrap_or_default().to_string(),
                ))
            })
            .collect()
    }

    /// Removes one key of a property, or its whole track.
    #[pyo3(signature = (scene, id, name, index=None, ms=None))]
    pub(super) fn clear_key(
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
                        &self.working.document().settings().constants,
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
            let op = fairyflow_core::timeline::static_op(
                self.scene(&scene_value)?,
                element,
                property,
                value,
            )
            .map_err(py_error)?;
            self.apply(op)?;
        }
        Ok(())
    }

    /// Fixes an element so `x` and `y` report this position on the slide.
    pub(super) fn place(&mut self, scene: &str, id: &str, x: f64, y: f64) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let id_value = element_id(id)?;
        self.refuse_in_run(&scene_value, &id_value)?;
        let resolved = self.resolved(&scene_value)?;
        let current = resolved
            .get(&id_value)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let (from_x, from_y) = current.slide_position();
        let (dx, dy) = resolved.delta_to_parent(&id_value, x - from_x, y - from_y);
        let local = (current.local.x, current.local.y);
        self.place_by(scene_value, id_value, local, (dx, dy))
    }

    /// Fixes an element at `(x, y)` in its parent's coordinates: `(0, 0)` is the parent's top
    /// left corner.
    pub(super) fn place_in_parent(
        &mut self,
        scene: &str,
        id: &str,
        x: f64,
        y: f64,
    ) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let id_value = element_id(id)?;
        self.refuse_in_run(&scene_value, &id_value)?;
        let resolved = self.resolved(&scene_value)?;
        let current = resolved
            .get(&id_value)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let local = (current.local.x, current.local.y);
        self.place_by(scene_value, id_value, local, (x - local.0, y - local.1))
    }

    /// A fade-in or fade-out as `("none", 0)`, `("ms", length)` or `("custom", 0)`.
    pub(super) fn fade(&self, scene: &str, id: &str, side: &str) -> PyResult<(String, u32)> {
        use fairyflow_core::timeline::{FadeState, fade_state};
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
    pub(super) fn set_fade(
        &mut self,
        scene: &str,
        id: &str,
        side: &str,
        ms: Option<u32>,
    ) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let element = self.find(scene, id)?;
        let ops = fairyflow_core::timeline::set_fade(
            self.scene(&scene_value)?,
            element,
            fade_side(side)?,
            ms,
            self.working.document().settings(),
        )
        .map_err(|error| match error {
            OpError::InvalidBinding(text) => PyValueError::new_err(text),
            other => py_error(other),
        })?;
        self.apply_all(ops)
    }

    /// A wipe in or out as `("none", "", 0)`, `("wipe", direction, ms)` or `("custom", "", 0)`.
    pub(super) fn wipe(
        &self,
        scene: &str,
        id: &str,
        side: &str,
    ) -> PyResult<(String, String, u32)> {
        use fairyflow_core::timeline::{WipeState, wipe_state};
        let element = self.find(scene, id)?;
        let state = wipe_state(self.scene(&scene_id(scene)?)?, element, fade_side(side)?);
        Ok(match state {
            WipeState::None => ("none".to_string(), String::new(), 0),
            WipeState::Wipe(direction, ms) => {
                ("wipe".to_string(), direction.name().to_string(), ms)
            }
            WipeState::Custom => ("custom".to_string(), String::new(), 0),
        })
    }

    /// Sets or removes a wipe, as clip keys.
    #[pyo3(signature = (scene, id, side, direction=None, ms=0))]
    pub(super) fn set_wipe(
        &mut self,
        scene: &str,
        id: &str,
        side: &str,
        direction: Option<&str>,
        ms: u32,
    ) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let element = self.find(scene, id)?;
        let wipe = direction
            .map(|name| wipe_direction(name).map(|d| (d, ms)))
            .transpose()?;
        let ops = fairyflow_core::timeline::set_wipe(
            self.scene(&scene_value)?,
            element,
            fade_side(side)?,
            wipe,
            self.working.document().settings(),
        )
        .map_err(|error| match error {
            OpError::InvalidValue { reason, .. } => PyValueError::new_err(reason),
            other => py_error(other),
        })?;
        self.apply_all(ops)
    }

    /// Keys a reveal (`show`) or a hide at a moment of the playhead's segment: from `at_ms`
    /// (the playhead's time by default) for `ms`.
    #[pyo3(signature = (scene, id, direction, ms, show, at_ms=None, ease=None))]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn reveal(
        &mut self,
        scene: &str,
        id: &str,
        direction: &str,
        ms: u32,
        show: bool,
        at_ms: Option<f64>,
        ease: Option<&str>,
    ) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let element = self.find(scene, id)?;
        let (index, playhead_ms) = self.at_for(&scene_value);
        let at = at_ms.unwrap_or(playhead_ms);
        if !at.is_finite() || at < 0.0 || at > f64::from(u32::MAX) {
            return Err(PyValueError::new_err("that time is out of range"));
        }
        let ease = match ease {
            Some(text) => easing(text)?,
            None => self.working.document().settings().transition_ease,
        };
        let ops = fairyflow_core::timeline::reveal_keys(
            self.scene(&scene_value)?,
            element,
            index,
            at.round() as u32,
            ms,
            wipe_direction(direction)?,
            show,
            ease,
        )
        .map_err(py_error)?;
        self.apply_all(ops)
    }

    /// Keys a group's zoom and focus so `target` (an element, or one of its tags or lines) fills
    /// the box less `pad` pixels a side, from `at_ms` for `ms` (feature 036).
    #[pyo3(signature = (scene, id, target, tag=None, lines=None, pad=40.0, fit="contain", ms=600, at_ms=None, ease=None))]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn zoom_to(
        &mut self,
        scene: &str,
        id: Option<&str>,
        target: &str,
        tag: Option<String>,
        lines: Option<(u32, u32)>,
        pad: f64,
        fit: &str,
        ms: u32,
        at_ms: Option<f64>,
        ease: Option<&str>,
    ) -> PyResult<()> {
        use fairyflow_core::timeline::{Fit, ZoomTarget, zoom_to_keys};
        let scene_value = scene_id(scene)?;
        let owner = self.camera_owner(scene, id)?;
        self.find(scene, target)?;
        let fit = Fit::parse(fit).ok_or_else(|| {
            PyValueError::new_err("zoom_to: fit must be \"contain\", \"width\" or \"height\"")
        })?;
        let part = match (tag, lines) {
            (Some(name), _) => Some(fairyflow_core::Part::Tag(name)),
            (None, Some((first, last))) => Some(fairyflow_core::Part::Lines(first, last)),
            (None, None) => None,
        };
        let step = self.zoom_move(&scene_value, ms, at_ms, ease)?;
        let resolved = self.resolved_at(&scene_value, step.segment_index, f64::from(step.at_ms))?;
        let ops = zoom_to_keys(
            self.scene(&scene_value)?,
            &resolved,
            &owner,
            &ZoomTarget {
                id: element_id(target)?,
                part,
            },
            pad,
            fit,
            step,
        )
        .map_err(py_error)?;
        self.apply_all(ops)
    }

    /// Keys a group's zoom back to 1 and its focus to the centre of its box.
    #[pyo3(signature = (scene, id, ms=600, at_ms=None, ease=None))]
    pub(super) fn zoom_out(
        &mut self,
        scene: &str,
        id: Option<&str>,
        ms: u32,
        at_ms: Option<f64>,
        ease: Option<&str>,
    ) -> PyResult<()> {
        use fairyflow_core::timeline::zoom_out_keys;
        let scene_value = scene_id(scene)?;
        let owner = self.camera_owner(scene, id)?;
        let step = self.zoom_move(&scene_value, ms, at_ms, ease)?;
        let resolved = self.resolved_at(&scene_value, step.segment_index, f64::from(step.at_ms))?;
        let ops =
            zoom_out_keys(self.scene(&scene_value)?, &resolved, &owner, step).map_err(py_error)?;
        self.apply_all(ops)
    }

    /// The pivot on the slide: the fractions of the element's box.
    pub(super) fn pivot_on_slide(&self, scene: &str, id: &str) -> PyResult<Option<(f64, f64)>> {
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
    pub(super) fn set_pivot(
        &mut self,
        scene: &str,
        id: &str,
        pivot: Option<(f64, f64)>,
    ) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let id_value = element_id(id)?;
        let element = self.find(scene, id)?.clone();
        if !matches!(element.placement(), Placement::Absolute { .. }) {
            return Err(PyValueError::new_err(format!(
                "give {id} a fixed position first"
            )));
        }
        if element.has_position_track() {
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
            id: id_value,
            placement,
        })?;
        self.apply(Op::SetTransform {
            scene: scene_value,
            id: id_value,
            transform: element.transform().with_pivot(fractions),
        })
    }

    /// Moves elements of a scene together by a distance on the slide, as a drag on the canvas
    /// does.
    pub(super) fn move_by(
        &mut self,
        scene: &str,
        ids: Vec<String>,
        dx: f64,
        dy: f64,
    ) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let resolved = self.resolved(&scene_value)?;
        let mut movers = Vec::with_capacity(ids.len());
        for id in &ids {
            let id_value = element_id(id)?;
            self.refuse_in_run(&scene_value, &id_value)?;
            let current = resolved
                .get(&id_value)
                .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
            movers.push(Mover {
                id: id_value,
                delta: resolved.delta_to_parent(&id_value, dx, dy),
                shown: (current.local.x, current.local.y),
            });
        }
        let moved = move_elements(
            self.scene(&scene_value)?,
            &movers,
            self.at_for(&scene_value),
            self.record,
        )
        .map_err(py_error)?;
        self.apply_all(moved.ops)?;
        if moved.keys.is_empty() {
            return Ok(());
        }
        self.edit_values(&scene_value, moved.keys)
    }
}

impl ConsoleDocument {
    /// The scene as drawn at a moment of a segment: the cached evaluation at the playhead, or a
    /// new one elsewhere.
    fn resolved_at(
        &self,
        scene: &SceneId,
        segment: usize,
        ms: f64,
    ) -> PyResult<Arc<ResolvedScene>> {
        if self.at_for(scene) == (segment, ms) {
            return self.resolved(scene);
        }
        let target = self.scene(scene)?;
        Ok(Arc::new(fairyflow_core::evaluate_with(
            target,
            self.working.document().settings(),
            segment,
            ms,
            &*self.context,
            &*self.calls,
            &self.working.document().place_for(target),
            false,
        )))
    }

    /// Whose camera a zoom helper moves: a group by ID, or the slide.
    fn camera_owner(
        &self,
        scene: &str,
        id: Option<&str>,
    ) -> PyResult<fairyflow_core::timeline::CameraOwner> {
        use fairyflow_core::timeline::CameraOwner;
        match id {
            Some(id) => {
                self.find(scene, id)?;
                Ok(CameraOwner::Group(element_id(id)?))
            }
            None => Ok(CameraOwner::Slide),
        }
    }

    /// The moment a zoom helper moves from, and its easing.
    fn zoom_move(
        &self,
        scene: &SceneId,
        ms: u32,
        at_ms: Option<f64>,
        ease: Option<&str>,
    ) -> PyResult<fairyflow_core::timeline::ZoomMove> {
        let (index, playhead_ms) = self.at_for(scene);
        let at = at_ms.unwrap_or(playhead_ms);
        if !at.is_finite() || at < 0.0 || at > f64::from(u32::MAX) {
            return Err(PyValueError::new_err("that time is out of range"));
        }
        let ease = match ease {
            Some(text) => easing(text)?,
            None => self.working.document().settings().transition_ease,
        };
        Ok(fairyflow_core::timeline::ZoomMove {
            segment_index: index,
            at_ms: at.round() as u32,
            ms,
            ease,
        })
    }
}
