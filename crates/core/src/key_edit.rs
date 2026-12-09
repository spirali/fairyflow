//! Edits to existing keyframes, as made in the timeline: moving, stretching,
//! re-easing, deleting, and adding a key that holds the value at its moment.
//!
//! Every edit becomes `Op::SetTrack` ops, one per track it changes, so undo,
//! echo and validation work as for any other track change.

use crate::ids::{ElementId, SegmentId};
use crate::model::ConstValue;
use crate::model::Scene;
use crate::op::{Op, OpError};
use crate::timeline::{put_key, round_to_frame, value_at};
use crate::track::{Ease, Key, Property, Track};

/// The element a pick names for the slide's own variables.
pub const SLIDE_OWNER: &str = "slide0";

/// A track: an element's property, or one of its variables.
type TrackId = (ElementId, Property, Option<String>);

/// One existing keyframe: a track and a moment in one of its segments.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyPick {
    pub element: ElementId,
    pub property: Property,
    /// A keyed variable of the element (`property` is then unused), or of the slide when the
    /// element is the scene's first, see [`SLIDE_OWNER`].
    pub variable: Option<String>,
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
    /// Adds a key to a variable (`element` is [`SLIDE_OWNER`] for the slide's), holding its
    /// value there, or with `hold` the value of the last earlier key. Takes no picks.
    AddHereVariable {
        element: ElementId,
        name: String,
        segment: SegmentId,
        at: u32,
        ease: Ease,
        hold: bool,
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
    crate::number::seconds(f64::from(ms))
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
fn by_track(picks: &[KeyPick]) -> Vec<(TrackId, Vec<&KeyPick>)> {
    let mut groups: Vec<(TrackId, Vec<&KeyPick>)> = Vec::new();
    for pick in picks {
        let track = (pick.element, pick.property, pick.variable.clone());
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

/// The op that replaces a track (a property's, or a variable's, or `params.<name>`'s) with
/// `track`, whose keys before were `old`.
pub(crate) fn track_op(
    scene: &Scene,
    id: ElementId,
    property: Property,
    variable: Option<String>,
    old: &Track,
    track: Track,
) -> Op {
    match variable {
        // A parameter without keys holds its first key's value, as a variable does.
        Some(name) if name.starts_with("params.") => {
            let value = match (track.is_empty(), old.first()) {
                (true, Some(first)) => crate::model::VarValue::Const(first.v.clone()),
                _ => crate::model::VarValue::Keys(track),
            };
            param_op(scene, &id, &name, value).expect("the track was read from the parameter")
        }
        None if id == ElementId::slide_owner() => {
            // The slide camera's zoom or focus (feature 036): without keys it holds the value of
            // its first key.
            let mut camera = scene.camera().clone();
            if track.is_empty() {
                camera.tracks.remove(&property);
                match (property, old.first().map(|k| &k.v)) {
                    (Property::Zoom, Some(crate::track::Value::Number(zoom))) => {
                        camera.zoom = *zoom;
                    }
                    (Property::Focus, Some(crate::track::Value::Point(x, y))) => {
                        camera.focus = Some((*x, *y));
                    }
                    _ => {}
                }
            } else {
                camera.tracks.insert(property, track);
            }
            Op::SetSceneCamera {
                scene: scene.id().clone(),
                camera,
            }
        }
        None => Op::SetTrack {
            scene: scene.id().clone(),
            id,
            property,
            track,
        },
        Some(name) => {
            let owner = (id != ElementId::slide_owner()).then_some(id);
            if track.is_empty() {
                // Without keys a variable holds the value of its first key.
                let ty = variable_of(scene, owner.as_ref(), &name).map(|v| v.ty);
                match (ty, old.first()) {
                    (Some(ty), Some(first)) => Op::SetVariable {
                        scene: scene.id().clone(),
                        owner,
                        name,
                        var: Some(crate::model::Variable::constant(ty, first.v.clone())),
                    },
                    _ => Op::SetVariableTrack {
                        scene: scene.id().clone(),
                        owner,
                        name,
                        track,
                    },
                }
            } else {
                Op::SetVariableTrack {
                    scene: scene.id().clone(),
                    owner,
                    name,
                    track,
                }
            }
        }
    }
}

/// Builds the result from each track's old and new keys.
fn finish(
    scene: &Scene,
    changed: Vec<(ElementId, Property, Option<String>, Track, Track)>,
    picks: Vec<KeyPick>,
) -> KeyEditResult {
    let ops = changed
        .into_iter()
        .filter(|(_, _, _, old, new)| old != new)
        .map(|(id, property, variable, old, track)| {
            track_op(scene, id, property, variable, &old, track)
        })
        .collect();
    KeyEditResult { ops, picks }
}

/// A component's scalar parameter named `params.<name>` (feature 023), with its value.
fn param_value<'a>(
    scene: &'a Scene,
    id: &ElementId,
    name: &str,
) -> Option<&'a crate::model::VarValue> {
    let param = name.strip_prefix("params.")?;
    let crate::model::ElementKind::Component(component) = scene.element(id)?.kind() else {
        return None;
    };
    match &component.param(param)?.value {
        crate::model::ParamValue::Scalar(value) => Some(value),
        crate::model::ParamValue::List(_) => None,
    }
}

/// The op that sets parameter `params.<name>` of component `id` to `value`.
fn param_op(
    scene: &Scene,
    id: &ElementId,
    name: &str,
    value: crate::model::VarValue,
) -> Option<Op> {
    let param = name.strip_prefix("params.")?;
    let crate::model::ElementKind::Component(component) = scene.element(id)?.kind() else {
        return None;
    };
    let mut component = component.clone();
    let at = component.params.iter().position(|p| p.name == param)?;
    component.params[at].value = crate::model::ParamValue::Scalar(value);
    Some(Op::SetElementKind {
        scene: scene.id().clone(),
        id: *id,
        kind: crate::model::ElementKind::Component(component),
    })
}

fn variable_of<'a>(
    scene: &'a Scene,
    owner: Option<&ElementId>,
    name: &str,
) -> Option<&'a crate::model::Variable> {
    match owner {
        Some(id) => scene.element(id)?.vars().get(name),
        None => scene.vars().get(name),
    }
}

/// The keys of a track: a property's, or a keyed variable's.
fn keys_of(scene: &Scene, (id, property, variable): &TrackId) -> Option<Track> {
    match variable {
        None if *id == ElementId::slide_owner() => scene.camera().tracks.get(property).cloned(),
        None => scene
            .element(id)
            .and_then(|e| e.track(*property))
            .map(<[Key]>::to_vec),
        Some(name) if name.starts_with("params.") => match param_value(scene, id, name)? {
            crate::model::VarValue::Keys(keys) => Some(keys.clone()),
            _ => None,
        },
        Some(name) => {
            let owner = (*id != ElementId::slide_owner()).then_some(id);
            match &variable_of(scene, owner, name)?.value {
                crate::model::VarValue::Keys(keys) => Some(keys.clone()),
                _ => None,
            }
        }
    }
}

/// Turns an edit of existing keys into ops. Nothing is changed if any pick does
/// not name an existing key. An edit that changes nothing gives no ops.
/// `colors` are the project colors, for keys added in the middle of a color transition.
pub fn apply(
    scene: &Scene,
    colors: &[(String, ConstValue)],
    picks: &[KeyPick],
    edit: &KeyEdit,
) -> Result<KeyEditResult, OpError> {
    if let KeyEdit::AddHereVariable {
        element,
        name,
        segment,
        at,
        ease,
        hold,
    } = edit
    {
        return add_here_variable(scene, colors, element, name, segment, *at, *ease, *hold);
    }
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
        if pick.variable.is_none() && pick.element != ElementId::slide_owner() {
            scene
                .element(&pick.element)
                .ok_or_else(|| OpError::UnknownElement(pick.element.to_string()))?;
        }
        let found = keys_of(scene, &(pick.element, pick.property, pick.variable.clone()))
            .is_some_and(|t| t.iter().any(|k| k.seg == pick.segment && k.at == pick.at));
        if !found {
            return Err(unknown_key(scene, pick));
        }
    }

    let groups = by_track(picks);
    let track_of = |track: &TrackId| -> Track { keys_of(scene, track).unwrap_or_default() };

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
                    (track_id.0, track_id.1, track_id.2.clone(), old, new)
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
                    (track_id.0, track_id.1, track_id.2.clone(), old, new)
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
        KeyEdit::AddHere { .. } | KeyEdit::HoldHere { .. } | KeyEdit::AddHereVariable { .. } => {
            unreachable!("handled above")
        }
    }
}

/// Moves the picked keys of each track to new times. Two picked keys meeting is
/// refused. A picked key landing on an unpicked one replaces it, unless
/// `strict`, where that is refused too.
fn retime(
    scene: &Scene,
    groups: &[(TrackId, Vec<&KeyPick>)],
    track_of: impl Fn(&TrackId) -> Track,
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
        moved.sort_by_key(|k| (k.seg, k.at));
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
                element: track_id.0,
                property: track_id.1,
                variable: track_id.2.clone(),
                segment: key.seg,
                at: key.at,
            });
            put_key(scene, &mut kept, key, false);
        }
        changed.push((track_id.0, track_id.1, track_id.2.clone(), old, kept));
    }
    Ok(finish(scene, changed, moved_picks))
}

#[allow(clippy::too_many_arguments)]
fn add_here_variable(
    scene: &Scene,
    colors: &[(String, ConstValue)],
    id: &ElementId,
    name: &str,
    segment: &SegmentId,
    at: u32,
    ease: Ease,
    hold: bool,
) -> Result<KeyEditResult, OpError> {
    let owner = (*id != ElementId::slide_owner()).then_some(id);
    let current = match param_value(scene, id, name) {
        Some(value) => value,
        None => {
            &variable_of(scene, owner, name)
                .ok_or_else(|| OpError::UnknownKey(format!("no variable called {name}")))?
                .value
        }
    };
    let index = segment_index(scene, segment)?;
    let at = round_to_frame(f64::from(at));
    let old: Track = match current {
        crate::model::VarValue::Keys(keys) => keys.clone(),
        // A constant becomes keyed: its value is the first key.
        crate::model::VarValue::Const(value) => vec![Key {
            seg: *scene.segments()[0].id(),
            at: 0,
            v: value.clone(),
            ease: Ease::Linear,
        }],
        crate::model::VarValue::Expr(_) => {
            return Err(OpError::InvalidBinding(format!(
                "{name} is bound to an expression; unbind it first"
            )));
        }
    };
    let order = scene.segment_order();
    let rank = |k: &Key| (order.get(&k.seg).copied().unwrap_or(0), k.at);
    let value = if hold {
        old.iter()
            .filter(|k| rank(k) < (index, at))
            .max_by_key(|k| rank(k))
            .map(|k| k.v.clone())
    } else {
        crate::track::sample(&old, &order, index, f64::from(at), colors)
    }
    .ok_or_else(|| OpError::UnknownKey(format!("no earlier key of {name} to hold")))?;
    let mut new = old.clone();
    put_key(
        scene,
        &mut new,
        Key {
            seg: *segment,
            at,
            v: value,
            ease,
        },
        hold,
    );
    let pick = KeyPick {
        element: *id,
        property: Property::X,
        variable: Some(name.to_string()),
        segment: *segment,
        at,
    };
    let op = if name.starts_with("params.") {
        param_op(scene, id, name, crate::model::VarValue::Keys(new))
            .expect("the parameter was read above")
    } else if matches!(current, crate::model::VarValue::Keys(_)) {
        Op::SetVariableTrack {
            scene: scene.id().clone(),
            owner: owner.cloned(),
            name: name.to_string(),
            track: new,
        }
    } else {
        Op::SetVariable {
            scene: scene.id().clone(),
            owner: owner.cloned(),
            name: name.to_string(),
            var: Some(crate::model::Variable {
                ty: variable_of(scene, owner, name)
                    .map(|v| v.ty)
                    .ok_or_else(|| OpError::UnknownKey(format!("no variable called {name}")))?,
                value: crate::model::VarValue::Keys(new),
            }),
        }
    };
    Ok(KeyEditResult {
        ops: vec![op],
        picks: vec![pick],
    })
}

fn add_here(
    scene: &Scene,
    colors: &[(String, ConstValue)],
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
            seg: *segment,
            at,
            v: value,
            ease,
        },
        false,
    );
    let pick = KeyPick {
        element: *id,
        property,
        variable: None,
        segment: *segment,
        at,
    };
    Ok(finish(
        scene,
        vec![(*id, property, None, old, new)],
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
            seg: *segment,
            at,
            v: previous.v.clone(),
            ease,
        },
        true,
    );
    let pick = KeyPick {
        element: *id,
        property,
        variable: None,
        segment: *segment,
        at,
    };
    Ok(finish(
        scene,
        vec![(*id, property, None, old, new)],
        vec![pick],
    ))
}
