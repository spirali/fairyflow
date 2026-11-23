//! Time.

use super::*;

/// Inserts `amount_ms` of time at `at_ms` in segment `index`: every key after that moment,
/// on every element, moves later; a property moving through it gets a key there holding its
/// value, so the motion pauses; at the segment's end the segment simply grows (research R-27).
/// Inserts `amount_ms` of time at `at_ms` in segment `index`: every key after that moment,
/// on every element, moves later; a property moving through it gets a key there holding its
/// value, so the motion pauses; at the segment's end the segment simply grows (research R-27).
pub fn insert_time(
    scene: &Scene,
    colors: &[(String, Color)],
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
                        seg: segment.id.clone(),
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
                    id: element.id().clone(),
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
            id: segment.id.clone(),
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
                    id: element.id().clone(),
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
            id: segment.id.clone(),
            min_ms,
        });
    }
    Ok(ops)
}
