//! Edits to a scene's timing and at the playhead, as lists of ops.

mod static_edit;
pub use static_edit::*;
mod fades;
pub use fades::*;
mod wipes;
pub use wipes::*;
mod nodes;
pub use nodes::*;
mod time;
pub use time::*;
mod zoom;
pub use zoom::*;

use crate::color::Color;
use crate::coord::{Coord, Ratio};
use crate::eval::ResolvedScene;
use crate::ids::{ElementId, SegmentId};
use crate::model::{
    ConstValue, Element, ElementKind, Lifetime, Placement, Scene, Segment, Settings, Transform,
};
use crate::op::{Op, OpError, apply_element_op};
use crate::shape::Shape;
use crate::track::{Ease, Key, Property, Track, Value, sample};
use std::sync::Arc;

/// How the editor divides a second. Keyframe edits made in the timeline land on whole frames.
pub const FRAMES_PER_SECOND: f64 = 30.0;

/// The whole-frame time nearest to `ms`, in milliseconds, never below 0.
pub fn round_to_frame(ms: f64) -> u32 {
    if !ms.is_finite() || ms <= 0.0 {
        return 0;
    }
    let frame = (ms * FRAMES_PER_SECOND / 1000.0).round();
    (frame * 1000.0 / FRAMES_PER_SECOND).round() as u32
}

/// What adding a cue changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CueEdit {
    pub ops: Vec<Op>,
    /// The segment the playhead moves to, if it moves.
    pub moved_to: Option<SegmentId>,
}

fn rounded_ms(ms: f64) -> u32 {
    ms.round().max(0.0) as u32
}

/// The ops that insert a new segment right after `index`, leaving `index`
/// closed by a cue with the given name.
fn insert_after(scene: &Scene, index: usize, new: &SegmentId, name: Option<String>) -> Vec<Op> {
    let current = &scene.segments()[index];
    let id = scene.id().clone();
    // The new segment takes over the closing cue, and names must stay unique.
    vec![
        Op::RenameCue {
            scene: id.clone(),
            id: *current.id(),
            name: None,
        },
        Op::InsertSegment {
            scene: id.clone(),
            index: index + 1,
            segment: Segment::new(*new, current.cue().map(str::to_string)),
        },
        Op::RenameCue {
            scene: id,
            id: *current.id(),
            name,
        },
    ]
}

/// A track with its keys after `t` moved to `new`, keeping a transition that
/// crosses `t` going with a key on each side of the cue.
fn split_track(
    track: &[Key],
    scene: &Scene,
    colors: &[(String, ConstValue)],
    index: usize,
    t: u32,
    new: &SegmentId,
) -> Option<Track> {
    let current = scene.segments()[index].id();
    if !track.iter().any(|k| &k.seg == current && k.at > t) {
        return None;
    }
    let order = scene.segment_order();
    let earlier = track.iter().rfind(|k| &k.seg == current && k.at <= t);
    let later = track.iter().find(|k| &k.seg == current && k.at > t);
    let crossing = earlier.zip(later);
    let value_at_cut = crossing.and_then(|_| sample(track, &order, index, f64::from(t), colors));
    let mut out: Track = Vec::with_capacity(track.len() + 2);
    let mut added = false;
    for key in track {
        if &key.seg == current && key.at > t {
            if !added {
                added = true;
                if let (Some((earlier, later)), Some(value)) = (crossing, value_at_cut.clone()) {
                    if earlier.at < t {
                        out.push(Key {
                            seg: *current,
                            at: t,
                            v: value.clone(),
                            ease: later.ease,
                        });
                    }
                    // The first key of a segment shows no easing; it takes the usual default
                    // (ease-in-out) so it looks like any other key the editor makes.
                    out.push(Key {
                        seg: *new,
                        at: 0,
                        v: value,
                        ease: Ease::EaseInOut,
                    });
                }
            }
            out.push(Key {
                seg: *new,
                at: key.at - t,
                v: key.v.clone(),
                ease: key.ease,
            });
        } else {
            out.push(key.clone());
        }
    }
    Some(out)
}

/// The ops for adding a cue at a playhead. Inside a segment it splits it, and
/// at a segment's end it adds a new empty segment after it.
pub fn add_cue(
    scene: &Scene,
    colors: &[(String, ConstValue)],
    index: usize,
    ms: f64,
    name: Option<String>,
) -> Result<CueEdit, OpError> {
    let duration = scene.durations()[index];
    let new = scene.next_segment_id();
    let mut ops = insert_after(scene, index, &new, name);
    let at = rounded_ms(ms);
    if at >= duration {
        return Ok(CueEdit {
            ops,
            moved_to: Some(new),
        });
    }
    if at == 0 {
        return Err(OpError::CueAtSegmentStart);
    }
    let current = *scene.segments()[index].id();
    scene.walk(&mut |e| {
        for (property, track) in e.tracks() {
            if let Some(track) = split_track(track, scene, colors, index, at, &new) {
                ops.push(Op::SetTrack {
                    scene: scene.id().clone(),
                    id: *e.id(),
                    property: *property,
                    track,
                });
            }
        }
        if e.lifetime().to.as_ref() == Some(&current) {
            ops.push(Op::SetLifetime {
                scene: scene.id().clone(),
                id: *e.id(),
                lifetime: Lifetime {
                    from: e.lifetime().from,
                    to: Some(new),
                },
            });
        }
    });
    // The closing rename must come last, after the tracks refer to the new segment.
    let rename = ops.remove(2);
    ops.push(rename);
    Ok(CueEdit {
        ops,
        moved_to: None,
    })
}

/// The ops that delete the cue closing segment `index`, merging the segment
/// after it into this one.
pub fn delete_cue(scene: &Scene, index: usize) -> Result<Vec<Op>, OpError> {
    let segments = scene.segments();
    let Some(next) = segments.get(index + 1) else {
        return Err(OpError::NoCueHere);
    };
    let kept = *segments[index].id();
    let gone = *next.id();
    let offset = scene.durations()[index];
    let id = scene.id().clone();
    let mut ops = Vec::new();
    let merge = |track: &[Key]| -> Track {
        let mut merged: Track = Vec::with_capacity(track.len());
        for key in track {
            let moved = key.seg == gone;
            let at = if moved { key.at + offset } else { key.at };
            let seg = if moved { kept } else { key.seg };
            // A key landing on the moment of an earlier one replaces it.
            if merged
                .last()
                .is_some_and(|k: &Key| k.seg == seg && k.at == at)
            {
                merged.pop();
            }
            merged.push(Key {
                seg,
                at,
                v: key.v.clone(),
                ease: key.ease,
            });
        }
        merged
    };
    ops.extend(camera_tracks_op(scene, |_, track| merge(track)));
    scene.walk(&mut |e| {
        for (property, track) in e.tracks() {
            if !track.iter().any(|k| k.seg == gone) {
                continue;
            }
            ops.push(Op::SetTrack {
                scene: id.clone(),
                id: *e.id(),
                property: *property,
                track: merge(track),
            });
        }
        let lifetime = e.lifetime();
        if lifetime.from.as_ref() == Some(&gone) || lifetime.to.as_ref() == Some(&gone) {
            let swap = |value: &Option<SegmentId>| {
                value.as_ref().map(|v| if *v == gone { kept } else { *v })
            };
            ops.push(Op::SetLifetime {
                scene: id.clone(),
                id: *e.id(),
                lifetime: Lifetime {
                    from: swap(&lifetime.from),
                    to: swap(&lifetime.to),
                },
            });
        }
    });
    ops.push(Op::RenameCue {
        scene: id.clone(),
        id: gone,
        name: None,
    });
    ops.push(Op::RenameCue {
        scene: id.clone(),
        id: kept,
        name: next.cue().map(str::to_string),
    });
    ops.push(Op::RemoveSegment {
        scene: id,
        id: gone,
    });
    Ok(ops)
}

/// Where and how an edit at the playhead is made.
#[derive(Debug, Clone, Copy)]
pub struct EditContext<'a> {
    /// The segment's position and the milliseconds into it.
    pub playhead: (usize, f64),
    pub record: bool,
    /// The project's transition length and easing, its styles, and the color constants that
    /// color transitions are sampled between.
    pub settings: &'a Settings,
    /// For showing an edit while it is in progress: a change that will become a
    /// transition is shown at the playhead instead.
    pub preview: bool,
    /// The scene as shown, so an automatically placed element can be fixed where it is when its
    /// position is edited. Without it, such an element is treated as being at its parent's origin.
    pub resolved: Option<&'a crate::eval::ResolvedScene>,
}

/// Before a width or height is keyed: an automatic axis (of a group, an image or a component)
/// is fixed at its size now, as a size can be keyed only in pixels. `None` when the axis is
/// already stored, the kind has no size, or the element is not shown (feature 024).
pub fn fix_size_op(
    scene: &Scene,
    id: &ElementId,
    property: Property,
    resolved: Option<&crate::eval::ResolvedScene>,
) -> Result<Option<Op>, OpError> {
    if !matches!(property, Property::W | Property::H) {
        return Ok(None);
    }
    let Some(kind) = scene.element(id).map(Element::kind) else {
        return Ok(None);
    };
    let Some((stored_w, stored_h)) = kind.size() else {
        return Ok(None);
    };
    let is_w = property == Property::W;
    if (if is_w { stored_w } else { stored_h }).is_some() {
        return Ok(None);
    }
    let Some(shown) = resolved.and_then(|r| r.get(id)) else {
        return Ok(None);
    };
    let now = |value: f64| Coord::from_f64(value).ok();
    let (w, h) = if is_w {
        (now(shown.local_bounds.w), stored_h)
    } else {
        (stored_w, now(shown.local_bounds.h))
    };
    Ok(kind.with_size(w, h).map(|kind| Op::SetElementKind {
        scene: scene.id().clone(),
        id: *id,
        kind,
    }))
}

/// The ops that set one key of a property: first fixing an automatic size when the property
/// is `w` or `h` (the same precondition as `edit_properties`), then the changed track.
pub fn set_key_ops(
    scene: &Scene,
    id: &ElementId,
    property: Property,
    key: Key,
    resolved: Option<&crate::eval::ResolvedScene>,
) -> Result<Vec<Op>, OpError> {
    let element = scene
        .element(id)
        .ok_or_else(|| OpError::UnknownElement(id.to_string()))?;
    if !property.applies_to(element.kind()) {
        return Err(OpError::PropertyNotOnKind(
            property.name().to_string(),
            element.kind().name().to_string(),
        ));
    }
    let mut ops = Vec::new();
    if let Some(op) = fix_size_op(scene, id, property, resolved)? {
        ops.push(op);
    }
    let mut track = element
        .track(property)
        .map(<[Key]>::to_vec)
        .unwrap_or_default();
    put_key(scene, &mut track, key, false);
    ops.push(Op::SetTrack {
        scene: scene.id().clone(),
        id: *id,
        property,
        track,
    });
    Ok(ops)
}

/// The ops for an edit.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Edit {
    pub ops: Vec<Op>,
    /// A message to show while the edit is previewed. The editor sets it, such as for an axis
    /// an expression drives; `edit_properties` leaves it empty.
    pub hint: Option<String>,
    /// Where in its segment the playhead should end up, if the segment grew.
    pub moved_ms: Option<u32>,
}

/// Adds a key to a track in time order, replacing any at the same moment and
/// keeping that key's easing unless a new one is given.
pub fn put_key(scene: &Scene, track: &mut Track, key: Key, keep_ease: bool) {
    let order = scene.segment_order();
    let rank = |k: &Key| (order.get(&k.seg).copied().unwrap_or(0), k.at);
    let wanted = rank(&key);
    match track.binary_search_by_key(&wanted, rank) {
        Ok(found) => {
            let ease = if keep_ease {
                track[found].ease
            } else {
                key.ease
            };
            track[found] = Key { ease, ..key };
        }
        Err(position) => track.insert(position, key),
    }
}

fn shifted(track: &[Key], from: &Value, to: &Value) -> Option<Track> {
    if let (Value::Shape(from), Value::Shape(to)) = (from, to) {
        return shifted_shapes(track, from, to);
    }
    let delta = to.as_number()? - from.as_number()?;
    track
        .iter()
        .map(|k| {
            Some(Key {
                v: number(k.v.as_number()? + delta),
                ..k.clone()
            })
        })
        .collect()
}

/// Moves every shape key by the per-node change from `from` to `to`, so the
/// whole animation shifts as numbers do.
fn shifted_shapes(track: &[Key], from: &Shape, to: &Shape) -> Option<Track> {
    if from.nodes().len() != to.nodes().len() {
        return None;
    }
    let deltas: Vec<(f64, f64)> = from
        .nodes()
        .iter()
        .zip(to.nodes())
        .map(|(a, b)| ((b.x() - a.x()).to_f64(), (b.y() - a.y()).to_f64()))
        .collect();
    track
        .iter()
        .map(|k| {
            let shape = k.v.as_shape()?;
            Some(Key {
                v: Value::Shape(Arc::new(shape.moved_by(&deltas))),
                ..k.clone()
            })
        })
        .collect()
}

/// The ops for changing properties at the playhead. Canvas drags and console
/// assignments both come through here, so the same rules apply everywhere.
///
/// Position values are the numbers the placement stores (see `static_value`).
pub fn edit_properties(
    scene: &Scene,
    edits: &[(ElementId, Property, Value)],
    context: EditContext<'_>,
) -> Result<Edit, OpError> {
    // An automatically placed element whose position changes is first fixed where it is shown,
    // so keys and offsets start from there (FR-018).
    let mut fixed = Vec::new();
    let mut base = scene.clone();
    for (id, property, _) in edits {
        let Some(op) = fix_size_op(&base, id, *property, context.resolved)? else {
            continue;
        };
        crate::op::apply_element_op(&mut base, op.clone(), context.settings)?;
        fixed.push(op);
    }
    if let Some(resolved) = context.resolved {
        for (id, property, _) in edits {
            let Some(element) = base.element(id) else {
                continue;
            };
            let unkeyed =
                element.track(Property::X).is_none() && element.track(Property::Y).is_none();
            if property.is_position()
                && unkeyed
                && matches!(element.placement(), Placement::Auto { .. })
                && let Some(shown) = resolved.get(id)
            {
                let op = Op::SetPlacement {
                    scene: base.id().clone(),
                    id: *id,
                    placement: Placement::at(
                        Coord::from_f64(shown.local.x)?,
                        Coord::from_f64(shown.local.y)?,
                    ),
                };
                let mut doc_scene = base.clone();
                crate::op::apply_element_op(&mut doc_scene, op.clone(), context.settings)?;
                base = doc_scene;
                fixed.push(op);
            }
        }
    }
    let scene = &base;
    let moment = EditMoment::of(scene, &context);
    let (index, ms) = (moment.index, context.playhead.1);

    let mut draft = scene.clone();
    let mut ops = fixed;

    for (id, property, value) in edits {
        let (property, value) = (*property, value.clone());
        let element = draft
            .element(id)
            .ok_or_else(|| OpError::UnknownElement(id.to_string()))?
            .clone();
        // An unset focus has no stored value: a first key starts from the view shown now.
        let current_focus = context
            .resolved
            .and_then(|r| r.get(id))
            .and_then(|e| e.played_camera)
            .map(|camera| camera.focus);
        let old = value_at_with(
            scene,
            &element,
            property,
            (index, ms),
            &context.settings.constants,
            current_focus,
        );
        let existing = element.track(property).map(<[Key]>::to_vec);
        let start = || {
            let start_value = value_at_with(
                scene,
                &element,
                property,
                (index, 0.0),
                &context.settings.constants,
                current_focus,
            );
            // An element without a stroke has width 0, which no key can hold: its stroke
            // appears at once, with the new width.
            if property == Property::StrokeWidth && start_value.as_number().is_none_or(|n| n <= 0.0)
            {
                value.clone()
            } else {
                start_value
            }
        };
        // Lengths cannot go below 0, so a dash pattern is not shifted: the edit keys it here
        // (feature 027).
        let track = moment.keys(
            &draft,
            &context,
            existing,
            start,
            &old,
            &value,
            property == Property::Dash,
        );
        // Keys on a stroke that the element does not have show nothing: it also gets the
        // stroke, as a plain edit would give it (the keys then animate it).
        if track.is_some()
            && matches!(property, Property::StrokeColor | Property::StrokeWidth)
            && element.kind().stroke().is_none()
        {
            let appear = static_op_with(
                &draft,
                &element,
                property,
                value.clone(),
                crate::style::line_width(context.settings),
            )?;
            apply_element_op(&mut draft, appear.clone(), context.settings)?;
            ops.push(appear);
        }
        let op = match track {
            Some(track) => Op::SetTrack {
                scene: scene.id().clone(),
                id: *id,
                property,
                track,
            },
            None => static_op_with(
                &draft,
                &element,
                property,
                value,
                crate::style::line_width(context.settings),
            )?,
        };
        apply_element_op(&mut draft, op.clone(), context.settings)?;
        ops.push(op);
    }
    Ok(Edit {
        ops,
        hint: None,
        moved_ms: moment.moved_ms(),
    })
}

/// Where a change at the playhead keys: the segment, the moment in it, and whether record mode
/// makes it a transition over the whole segment.
struct EditMoment {
    index: usize,
    current: SegmentId,
    at: u32,
    duration: u32,
    /// A change at a segment's end sets its end state: it moves over the whole segment, from
    /// its start (feature 034).
    transition: bool,
    /// Where that move ends: the segment's end, or for an empty segment, which grows, the
    /// transition length.
    end: u32,
}

impl EditMoment {
    fn of(scene: &Scene, context: &EditContext<'_>) -> Self {
        let (index, ms) = context.playhead;
        let index = index.min(scene.segments().len() - 1);
        let duration = scene.durations()[index];
        let at = rounded_ms(ms);
        Self {
            index,
            current: *scene.segments()[index].id(),
            at,
            duration,
            transition: context.record && !context.preview && at >= duration,
            end: if duration == 0 {
                context.settings.transition_ms
            } else {
                duration
            },
        }
    }

    /// Where the playhead should end up, if the segment grew.
    fn moved_ms(&self) -> Option<u32> {
        (self.transition && self.duration == 0).then_some(self.end)
    }

    /// The keys after `value` is given at this moment, or `None` for a static change: with
    /// record on, a transition or a key here; without, a keyed value changes its key here or
    /// shifts all its keys by the change (`key_unshifted`: keys here instead of changing the
    /// nearest key when the values have no difference). `old` is the value now, `start` the
    /// value at the segment's start.
    #[allow(clippy::too_many_arguments)]
    fn keys(
        &self,
        scene: &Scene,
        context: &EditContext<'_>,
        existing: Option<Track>,
        start: impl FnOnce() -> Value,
        old: &Value,
        value: &Value,
        key_unshifted: bool,
    ) -> Option<Track> {
        let (index, current, at) = (self.index, self.current, self.at);
        let ease = context.settings.transition_ease;
        if self.transition {
            let mut track = existing.unwrap_or_default();
            // A value with no keys here starts its move from its value at the start.
            if !track.iter().any(|k| k.seg == current) {
                let key = Key {
                    seg: current,
                    at: 0,
                    v: start(),
                    ease,
                };
                put_key(scene, &mut track, key, true);
            }
            let key = Key {
                seg: current,
                at: self.end,
                v: value.clone(),
                ease,
            };
            put_key(scene, &mut track, key, true);
            Some(track)
        } else if context.record {
            let mut track = existing.unwrap_or_default();
            let key = Key {
                seg: current,
                at,
                v: value.clone(),
                ease,
            };
            put_key(scene, &mut track, key, true);
            Some(track)
        } else {
            let mut track = existing?;
            if let Some(key) = track.iter_mut().find(|k| k.seg == current && k.at == at) {
                key.v = value.clone();
            } else if let Some(moved) = shifted(&track, old, value) {
                track = moved;
            } else if key_unshifted {
                let key = Key {
                    seg: current,
                    at,
                    v: value.clone(),
                    ease,
                };
                put_key(scene, &mut track, key, true);
            } else {
                // A color has no difference to shift by, so the nearest key changes.
                let order = scene.segment_order();
                let rank = |k: &Key| (order.get(&k.seg).copied().unwrap_or(0), k.at);
                let nearest = track
                    .iter()
                    .rposition(|k| rank(k) <= (index, at))
                    .unwrap_or(0);
                track[nearest].v = value.clone();
            }
            Some(track)
        }
    }
}

/// A scalar variable or component parameter given `value` at the playhead, under the rules
/// `edit_properties` gives a property: with record on, or when it has keys, its keys after
/// the change; `None` when it simply becomes the value. A bound one is replaced by the value.
/// Also where the playhead should end up, if the segment grew.
pub fn edit_var_keys(
    scene: &Scene,
    current: &crate::model::VarValue,
    value: &Value,
    context: EditContext<'_>,
) -> (Option<Track>, Option<u32>) {
    use crate::model::VarValue;
    let moment = EditMoment::of(scene, &context);
    let colors = &context.settings.constants;
    let (existing, old, start) = match current {
        VarValue::Const(old) => (None, old.clone(), old.clone()),
        VarValue::Keys(keys) if !keys.is_empty() => {
            let order = scene.segment_order();
            let at = |ms: f64| sample(keys, &order, moment.index, ms, colors);
            let old = at(context.playhead.1).unwrap_or_else(|| value.clone());
            let start = at(0.0).unwrap_or_else(|| value.clone());
            (Some(keys.clone()), old, start)
        }
        VarValue::Keys(_) | VarValue::Expr(_) => return (None, None),
    };
    let keys = moment.keys(scene, &context, existing, || start, &old, value, false);
    let moved = keys.as_ref().and(moment.moved_ms());
    (keys, moved)
}
