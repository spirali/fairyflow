//! Edits to existing keyframes, as made in the timeline: moving, stretching,
//! re-easing, deleting, and adding a key that holds the value at its moment.
//!
//! Every edit becomes `Op::SetTrack` ops, one per track it changes, so undo,
//! echo and validation work as for any other track change.

use crate::color::Color;
use crate::ids::{ElementId, SegmentId};
use crate::model::Scene;
use crate::op::{Op, OpError};
use crate::timeline::{put_key, round_to_frame, value_at};
use crate::track::{Ease, Key, Property, Track};

/// One existing keyframe: a track and a moment in one of its segments.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyPick {
    pub element: ElementId,
    pub property: Property,
    pub segment: SegmentId,
    /// Milliseconds from the start of the segment.
    pub at: u32,
}

/// What to do with the picked keys.
#[derive(Debug, Clone, PartialEq)]
pub enum KeyEdit {
    /// Moves every picked key by the same time. The move is limited so no key
    /// goes below 0, and each result is rounded to a whole frame.
    Shift {
        by_ms: i64,
    },
    /// Scales the picked keys' times about a moment, rounding to whole frames.
    Stretch {
        factor: f64,
        about_ms: u32,
    },
    /// Sets how each picked key is approached.
    Ease {
        ease: Ease,
    },
    Delete,
    /// Adds a key at a moment with the value of the last key before it, so the property stays
    /// still until that moment. A key already there takes that value and keeps its easing.
    /// Takes no picks.
    HoldHere {
        element: ElementId,
        property: Property,
        segment: SegmentId,
        at: u32,
        ease: Ease,
    },
    /// Adds a key at a moment, holding the value the track has there. Takes no picks.
    AddHere {
        element: ElementId,
        property: Property,
        segment: SegmentId,
        at: u32,
        ease: Ease,
    },
}

/// The ops for an edit, and where the picked keys are afterwards.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct KeyEditResult {
    pub ops: Vec<Op>,
    pub picks: Vec<KeyPick>,
}

fn segment_index(scene: &Scene, segment: &SegmentId) -> Result<usize, OpError> {
    scene
        .segments()
        .iter()
        .position(|s| s.id() == segment)
        .ok_or_else(|| OpError::UnknownSegment(segment.to_string()))
}

fn seconds(ms: u32) -> String {
    let text = format!("{:.3}", f64::from(ms) / 1000.0);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text.is_empty() {
        "0".to_string()
    } else {
        text.to_string()
    }
}

fn unknown_key(scene: &Scene, pick: &KeyPick) -> OpError {
    let segment = segment_index(scene, &pick.segment)
        .map_or_else(|_| pick.segment.to_string(), |i| (i + 1).to_string());
    OpError::UnknownKey(format!(
        "no {} keyframe at {} s in segment {segment}",
        pick.property.name(),
        seconds(pick.at)
    ))
}

/// The picks grouped by track, in the order the tracks are first named.
fn by_track(picks: &[KeyPick]) -> Vec<((ElementId, Property), Vec<&KeyPick>)> {
    let mut groups: Vec<((ElementId, Property), Vec<&KeyPick>)> = Vec::new();
    for pick in picks {
        let track = (pick.element.clone(), pick.property);
        match groups.iter_mut().find(|(t, _)| *t == track) {
            Some((_, list)) => {
                if !list.contains(&pick) {
                    list.push(pick);
                }
            }
            None => groups.push((track, vec![pick])),
        }
    }
    groups
}

fn is_picked(key: &Key, picks: &[&KeyPick]) -> bool {
    picks.iter().any(|p| p.segment == key.seg && p.at == key.at)
}

/// Builds the result from each track's old and new keys.
fn finish(
    scene: &Scene,
    changed: Vec<(ElementId, Property, Track, Track)>,
    picks: Vec<KeyPick>,
) -> KeyEditResult {
    let ops = changed
        .into_iter()
        .filter(|(_, _, old, new)| old != new)
        .map(|(id, property, _, track)| Op::SetTrack {
            scene: scene.id().clone(),
            id,
            property,
            track,
        })
        .collect();
    KeyEditResult { ops, picks }
}

/// Turns an edit of existing keys into ops. Nothing is changed if any pick does
/// not name an existing key. An edit that changes nothing gives no ops.
/// `colors` are the project colors, for keys added in the middle of a color transition.
pub fn apply(
    scene: &Scene,
    colors: &[(String, Color)],
    picks: &[KeyPick],
    edit: &KeyEdit,
) -> Result<KeyEditResult, OpError> {
    if let KeyEdit::AddHere {
        element,
        property,
        segment,
        at,
        ease,
    } = edit
    {
        return add_here(scene, colors, element, *property, segment, *at, *ease);
    }
    if let KeyEdit::HoldHere {
        element,
        property,
        segment,
        at,
        ease,
    } = edit
    {
        return hold_here(scene, element, *property, segment, *at, *ease);
    }

    // Every pick must name a key that exists.
    for pick in picks {
        let element = scene
            .element(&pick.element)
            .ok_or_else(|| OpError::UnknownElement(pick.element.to_string()))?;
        let found = element
            .track(pick.property)
            .is_some_and(|t| t.iter().any(|k| k.seg == pick.segment && k.at == pick.at));
        if !found {
            return Err(unknown_key(scene, pick));
        }
    }

    let groups = by_track(picks);
    let track_of = |(id, property): &(ElementId, Property)| -> Track {
        scene
            .element(id)
            .and_then(|e| e.track(*property))
            .map(<[Key]>::to_vec)
            .unwrap_or_default()
    };

    match edit {
        KeyEdit::Ease { ease } => {
            let changed = groups
                .iter()
                .map(|(track_id, list)| {
                    let old = track_of(track_id);
                    let new = old
                        .iter()
                        .map(|k| {
                            if is_picked(k, list) {
                                Key {
                                    ease: *ease,
                                    ..k.clone()
                                }
                            } else {
                                k.clone()
                            }
                        })
                        .collect();
                    (track_id.0.clone(), track_id.1, old, new)
                })
                .collect();
            Ok(finish(scene, changed, picks.to_vec()))
        }
        KeyEdit::Delete => {
            let changed = groups
                .iter()
                .map(|(track_id, list)| {
                    let old = track_of(track_id);
                    let new = old
                        .iter()
                        .filter(|k| !is_picked(k, list))
                        .cloned()
                        .collect();
                    (track_id.0.clone(), track_id.1, old, new)
                })
                .collect();
            Ok(finish(scene, changed, Vec::new()))
        }
        KeyEdit::Shift { by_ms } => {
            let earliest = picks.iter().map(|p| i64::from(p.at)).min().unwrap_or(0);
            let by = (*by_ms).max(-earliest);
            retime(scene, &groups, track_of, false, |at| {
                round_to_frame((i64::from(at) + by) as f64)
            })
        }
        KeyEdit::Stretch { factor, about_ms } => {
            if !factor.is_finite() || *factor <= 0.0 {
                return Err(OpError::InvalidKey("stretch factor".to_string()));
            }
            let about = f64::from(*about_ms);
            retime(scene, &groups, track_of, true, |at| {
                round_to_frame(about + (f64::from(at) - about) * factor)
            })
        }
        KeyEdit::AddHere { .. } | KeyEdit::HoldHere { .. } => unreachable!("handled above"),
    }
}

/// Moves the picked keys of each track to new times. Two picked keys meeting is
/// refused. A picked key landing on an unpicked one replaces it, unless
/// `strict`, where that is refused too.
fn retime(
    scene: &Scene,
    groups: &[((ElementId, Property), Vec<&KeyPick>)],
    track_of: impl Fn(&(ElementId, Property)) -> Track,
    strict: bool,
    new_time: impl Fn(u32) -> u32,
) -> Result<KeyEditResult, OpError> {
    let mut changed = Vec::new();
    let mut moved_picks = Vec::new();
    for (track_id, list) in groups {
        let old = track_of(track_id);
        let (picked, mut kept): (Vec<Key>, Vec<Key>) =
            old.iter().cloned().partition(|k| is_picked(k, list));
        let mut moved: Vec<Key> = picked
            .into_iter()
            .map(|k| Key {
                at: new_time(k.at),
                ..k
            })
            .collect();
        moved.sort_by_key(|k| (k.seg.clone(), k.at));
        let merges = moved
            .windows(2)
            .any(|w| w[0].seg == w[1].seg && w[0].at == w[1].at);
        let lands_on_kept = moved
            .iter()
            .any(|m| kept.iter().any(|k| k.seg == m.seg && k.at == m.at));
        if merges || (strict && lands_on_kept) {
            return Err(OpError::KeysWouldMerge(track_id.1.name().to_string()));
        }
        for key in moved {
            moved_picks.push(KeyPick {
                element: track_id.0.clone(),
                property: track_id.1,
                segment: key.seg.clone(),
                at: key.at,
            });
            put_key(scene, &mut kept, key, false);
        }
        changed.push((track_id.0.clone(), track_id.1, old, kept));
    }
    Ok(finish(scene, changed, moved_picks))
}

fn add_here(
    scene: &Scene,
    colors: &[(String, Color)],
    id: &ElementId,
    property: Property,
    segment: &SegmentId,
    at: u32,
    ease: Ease,
) -> Result<KeyEditResult, OpError> {
    let element = scene
        .element(id)
        .ok_or_else(|| OpError::UnknownElement(id.to_string()))?;
    if !property.applies_to(element.kind()) {
        return Err(OpError::PropertyNotOnKind(
            property.name().to_string(),
            element.kind().name().to_string(),
        ));
    }
    let index = segment_index(scene, segment)?;
    let at = round_to_frame(f64::from(at));
    let value = value_at(scene, element, property, (index, f64::from(at)), colors);
    let old: Track = element
        .track(property)
        .map(<[Key]>::to_vec)
        .unwrap_or_default();
    let mut new = old.clone();
    put_key(
        scene,
        &mut new,
        Key {
            seg: segment.clone(),
            at,
            v: value,
            ease,
        },
        false,
    );
    let pick = KeyPick {
        element: id.clone(),
        property,
        segment: segment.clone(),
        at,
    };
    Ok(finish(
        scene,
        vec![(id.clone(), property, old, new)],
        vec![pick],
    ))
}

fn hold_here(
    scene: &Scene,
    id: &ElementId,
    property: Property,
    segment: &SegmentId,
    at: u32,
    ease: Ease,
) -> Result<KeyEditResult, OpError> {
    let element = scene
        .element(id)
        .ok_or_else(|| OpError::UnknownElement(id.to_string()))?;
    if !property.applies_to(element.kind()) {
        return Err(OpError::PropertyNotOnKind(
            property.name().to_string(),
            element.kind().name().to_string(),
        ));
    }
    let index = segment_index(scene, segment)?;
    let at = round_to_frame(f64::from(at));
    let old: Track = element
        .track(property)
        .map(<[Key]>::to_vec)
        .unwrap_or_default();
    let order = scene.segment_order();
    let rank = |k: &Key| (order.get(&k.seg).copied().unwrap_or(0), k.at);
    let previous = old
        .iter()
        .filter(|k| rank(k) < (index, at))
        .max_by_key(|k| rank(k))
        .ok_or_else(|| {
            OpError::UnknownKey(format!(
                "no earlier {} keyframe to hold before {} s in segment {}",
                property.name(),
                seconds(at),
                index + 1
            ))
        })?;
    let mut new = old.clone();
    put_key(
        scene,
        &mut new,
        Key {
            seg: segment.clone(),
            at,
            v: previous.v.clone(),
            ease,
        },
        true,
    );
    let pick = KeyPick {
        element: id.clone(),
        property,
        segment: segment.clone(),
        at,
    };
    Ok(finish(
        scene,
        vec![(id.clone(), property, old, new)],
        vec![pick],
    ))
}
