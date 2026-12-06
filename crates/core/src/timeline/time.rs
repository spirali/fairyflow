//! Time.

use super::*;
use crate::model::{ParamValue, VarValue};

/// Inserts `amount_ms` of time at `at_ms` in segment `index`: every key after that moment,
/// on every element, moves later; a property moving through it gets a key there holding its
/// value, so the motion pauses; at the segment's end the segment simply grows (research R-27).
/// Inserts `amount_ms` of time at `at_ms` in segment `index`: every key after that moment,
/// on every element, moves later; a property moving through it gets a key there holding its
/// value, so the motion pauses; at the segment's end the segment simply grows (research R-27).
pub fn insert_time(
    scene: &Scene,
    colors: &[(String, ConstValue)],
    index: usize,
    at_ms: f64,
    amount_ms: f64,
) -> Result<Vec<Op>, OpError> {
    let segment = scene
        .segments()
        .get(index)
        .ok_or(OpError::IndexOutOfRange)?
        .clone();
    let at = round_to_frame(at_ms);
    let amount = round_to_frame(amount_ms);
    if amount == 0 {
        return Ok(Vec::new());
    }
    let old_length = scene.durations()[index];
    let mut ops = Vec::new();
    let mut latest = 0u32;
    scene.walk(&mut |element| {
        for (property, track) in element.tracks() {
            let here: Vec<&Key> = track.iter().filter(|k| k.seg == segment.id).collect();
            let later = here.iter().find(|k| k.at > at);
            let mut new: Track = track.clone();
            if let Some(later) = later {
                let earlier = here.iter().any(|k| k.at < at);
                let on = here.iter().any(|k| k.at == at);
                if earlier && !on {
                    // The motion through `at` stops there, holding its value.
                    let hold = Key {
                        seg: segment.id,
                        at,
                        v: value_at(scene, element, *property, (index, f64::from(at)), colors),
                        ease: later.ease,
                    };
                    put_key(scene, &mut new, hold, false);
                }
                for key in new.iter_mut().filter(|k| k.seg == segment.id && k.at > at) {
                    key.at += amount;
                }
            }
            latest = latest.max(
                new.iter()
                    .filter(|k| k.seg == segment.id)
                    .map(|k| k.at)
                    .max()
                    .unwrap_or(0),
            );
            if &new != track {
                ops.push(Op::SetTrack {
                    scene: scene.id().clone(),
                    id: *element.id(),
                    property: *property,
                    track: new,
                });
            }
        }
    });
    let mut min_ms = segment
        .min_ms()
        .map(|m| if m > at { m + amount } else { m });
    if latest.max(min_ms.unwrap_or(0)) < old_length + amount {
        min_ms = Some(old_length + amount);
    }
    if min_ms != segment.min_ms() {
        ops.push(Op::SetSegmentLength {
            scene: scene.id().clone(),
            id: segment.id,
            min_ms,
        });
    }
    Ok(ops)
}

/// Retimes segment `index` to last `ms`: every key in it, of every element, variable and
/// component parameter, moves in proportion, rounded to whole frames; when two keys of a
/// track land on one frame the later one wins. Idle time is kept only as far as the new
/// length needs it (feature 034, data-model "Retime").
pub fn set_duration(scene: &Scene, index: usize, ms: f64) -> Result<Vec<Op>, OpError> {
    if !ms.is_finite() || ms < 0.0 {
        return Err(OpError::InvalidValue {
            member: "duration",
            reason: "the duration must be 0 or more seconds".to_string(),
        });
    }
    let segment = scene
        .segments()
        .get(index)
        .ok_or(OpError::IndexOutOfRange)?
        .clone();
    let wanted = round_to_frame(ms);
    let old_length = scene.durations()[index];
    if wanted == old_length {
        return Ok(Vec::new());
    }

    // Every keyed track with a key in this segment.
    type Found = (ElementId, Property, Option<String>, Track);
    let mut tracks: Vec<Found> = Vec::new();
    let has_keys_here = |keys: &[Key]| keys.iter().any(|k| k.seg == segment.id);
    for (name, var) in scene.vars() {
        if let VarValue::Keys(keys) = &var.value
            && has_keys_here(keys)
        {
            tracks.push((
                ElementId::slide_owner(),
                Property::X,
                Some(name.clone()),
                keys.clone(),
            ));
        }
    }
    scene.walk(&mut |element| {
        for (property, keys) in element.tracks() {
            if has_keys_here(keys) {
                tracks.push((*element.id(), *property, None, keys.clone()));
            }
        }
        for (name, var) in element.vars() {
            if let VarValue::Keys(keys) = &var.value
                && has_keys_here(keys)
            {
                tracks.push((*element.id(), Property::X, Some(name.clone()), keys.clone()));
            }
        }
        if let ElementKind::Component(component) = element.kind() {
            for param in &component.params {
                if let ParamValue::Scalar(VarValue::Keys(keys)) = &param.value
                    && has_keys_here(keys)
                {
                    tracks.push((
                        *element.id(),
                        Property::X,
                        Some(format!("params.{}", param.name)),
                        keys.clone(),
                    ));
                }
            }
        }
    });

    let mut ops = Vec::new();
    let mut latest = 0u32;
    if !tracks.is_empty() {
        if wanted == 0 {
            return Err(OpError::DurationTooShort);
        }
        let scale = f64::from(wanted) / f64::from(old_length);
        for (id, property, variable, old) in tracks {
            let mut new: Track = Vec::with_capacity(old.len());
            for key in &old {
                if key.seg == segment.id {
                    let at = round_to_frame(f64::from(key.at) * scale);
                    latest = latest.max(at);
                    put_key(scene, &mut new, Key { at, ..key.clone() }, false);
                } else {
                    put_key(scene, &mut new, key.clone(), false);
                }
            }
            if new != old {
                ops.push(crate::key_edit::track_op(
                    scene, id, property, variable, &old, new,
                ));
            }
        }
    }
    let min_ms = (wanted > latest).then_some(wanted);
    if min_ms != segment.min_ms() {
        ops.push(Op::SetSegmentLength {
            scene: scene.id().clone(),
            id: segment.id,
            min_ms,
        });
    }
    Ok(ops)
}

/// Removes up to `amount_ms` of time from `at_ms` in segment `index`, but not past the
/// segment's end: keys inside are deleted, later keys move earlier (research R-27).
pub fn remove_time(
    scene: &Scene,
    index: usize,
    at_ms: f64,
    amount_ms: f64,
) -> Result<Vec<Op>, OpError> {
    let segment = scene
        .segments()
        .get(index)
        .ok_or(OpError::IndexOutOfRange)?
        .clone();
    let at = round_to_frame(at_ms);
    let end = (at + round_to_frame(amount_ms)).min(scene.durations()[index]);
    if end <= at {
        return Err(OpError::NoTimeToRemove);
    }
    let width = end - at;
    let mut ops = Vec::new();
    scene.walk(&mut |element| {
        for (property, track) in element.tracks() {
            let mut kept: Track = Vec::new();
            let mut moved: Vec<Key> = Vec::new();
            for key in track {
                if key.seg != segment.id || key.at <= at {
                    kept.push(key.clone());
                } else if key.at >= end {
                    moved.push(Key {
                        at: key.at - width,
                        ..key.clone()
                    });
                }
            }
            for key in moved {
                put_key(scene, &mut kept, key, false);
            }
            if &kept != track {
                ops.push(Op::SetTrack {
                    scene: scene.id().clone(),
                    id: *element.id(),
                    property: *property,
                    track: kept,
                });
            }
        }
    });
    let min_ms = segment.min_ms().map(|m| {
        if m > at {
            m.saturating_sub(width).max(at)
        } else {
            m
        }
    });
    if min_ms != segment.min_ms() {
        ops.push(Op::SetSegmentLength {
            scene: scene.id().clone(),
            id: segment.id,
            min_ms,
        });
    }
    Ok(ops)
}
