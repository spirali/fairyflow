//! Edits to a scene's timing and at the playhead, as lists of ops.

use crate::color::Color;
use crate::coord::{Coord, Ratio};
use crate::eval::ResolvedScene;
use crate::ids::{ElementId, SegmentId};
use crate::markup;
use crate::model::{
    Defaults, Element, ElementKind, Ellipse, Lifetime, Line, Part, Path, Placement, Rect,
    Reference, Scene, Segment, Stroke, Transform,
};
use crate::op::{Op, OpError, apply_element_op};
use crate::shape::Shape;
use crate::track::{Ease, Key, Property, Track, Value, sample};
use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

fn tag_names(kind: &ElementKind) -> HashSet<String> {
    let parsed = match kind {
        ElementKind::Text(text) => markup::parse_text(text.markup()),
        ElementKind::Code(code) => markup::parse_code(code.source()),
        _ => return HashSet::new(),
    };
    parsed
        .map(|p| p.tags.into_iter().map(|t| t.name).collect())
        .unwrap_or_default()
}

/// The ops that store a held position on every relation to a tag that changing
/// `id` to `new_kind` would remove, so those elements stay where they are.
pub fn hold_lost_tags(
    scene: &Scene,
    resolved: &ResolvedScene,
    id: &ElementId,
    new_kind: &ElementKind,
) -> Vec<Op> {
    let Some(element) = scene.element(id) else {
        return Vec::new();
    };
    let kept = tag_names(new_kind);
    let lost: HashSet<String> = tag_names(element.kind())
        .into_iter()
        .filter(|t| !kept.contains(t))
        .collect();
    if lost.is_empty() {
        return Vec::new();
    }
    let mut ops = Vec::new();
    scene.walk(&mut |e| {
        if let ElementKind::Arrow(arrow) = e.kind()
            && let Placement::Relative(relative) = &arrow.end().placement
            && let Reference::Element {
                id: target,
                part: Some(Part::Tag(tag)),
            } = &relative.reference
            && target == id
            && lost.contains(tag)
            && let Some(current) = resolved.get(e.id())
            && let crate::eval::ResolvedKind::Arrow { end, .. } = &current.kind
        {
            let (wx, wy) = current.transform.apply(end.0, end.1);
            let (px, py) = resolved
                .parent_transform(current)
                .inverse()
                .map_or((wx, wy), |i| i.apply(wx, wy));
            if let (Ok(x), Ok(y)) = (Coord::from_f64(px), Coord::from_f64(py)) {
                let mut held = arrow.clone();
                if let Placement::Relative(r) = &mut held.end.placement {
                    r.held = Some((x, y));
                }
                ops.push(Op::SetElementKind {
                    scene: scene.id().clone(),
                    id: e.id().clone(),
                    kind: ElementKind::Arrow(held),
                });
            }
        }
        let Placement::Relative(relative) = e.placement() else {
            return;
        };
        let Reference::Element {
            id: target,
            part: Some(Part::Tag(tag)),
        } = &relative.reference
        else {
            return;
        };
        if target != id || !lost.contains(tag) {
            return;
        }
        let Some(current) = resolved.get(e.id()) else {
            return;
        };
        if let (Ok(x), Ok(y)) = (
            Coord::from_f64(current.local.x),
            Coord::from_f64(current.local.y),
        ) {
            let mut held = relative.clone();
            held.held = Some((x, y));
            ops.push(Op::SetPlacement {
                scene: scene.id().clone(),
                id: e.id().clone(),
                placement: Placement::Relative(held),
            });
        }
    });
    ops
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
            id: current.id().clone(),
            name: None,
        },
        Op::InsertSegment {
            scene: id.clone(),
            index: index + 1,
            segment: Segment::new(new.clone(), current.cue().map(str::to_string)),
        },
        Op::RenameCue {
            scene: id,
            id: current.id().clone(),
            name,
        },
    ]
}

/// A track with its keys after `t` moved to `new`, keeping a transition that
/// crosses `t` going with a key on each side of the cue.
fn split_track(
    track: &[Key],
    scene: &Scene,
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
    let value_at_cut = crossing.and_then(|_| sample(track, &order, index, f64::from(t)));
    let mut out: Track = Vec::with_capacity(track.len() + 2);
    let mut added = false;
    for key in track {
        if &key.seg == current && key.at > t {
            if !added {
                added = true;
                if let (Some((earlier, later)), Some(value)) = (crossing, value_at_cut.clone()) {
                    if earlier.at < t {
                        out.push(Key {
                            seg: current.clone(),
                            at: t,
                            v: value.clone(),
                            ease: later.ease,
                        });
                    }
                    out.push(Key {
                        seg: new.clone(),
                        at: 0,
                        v: value,
                        ease: Ease::Linear,
                    });
                }
            }
            out.push(Key {
                seg: new.clone(),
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
    let current = scene.segments()[index].id().clone();
    scene.walk(&mut |e| {
        for (property, track) in e.tracks() {
            if let Some(track) = split_track(track, scene, index, at, &new) {
                ops.push(Op::SetTrack {
                    scene: scene.id().clone(),
                    id: e.id().clone(),
                    property: *property,
                    track,
                });
            }
        }
        if e.lifetime().to.as_ref() == Some(&current) {
            ops.push(Op::SetLifetime {
                scene: scene.id().clone(),
                id: e.id().clone(),
                lifetime: Lifetime {
                    from: e.lifetime().from.clone(),
                    to: Some(new.clone()),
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
    let kept = segments[index].id().clone();
    let gone = next.id().clone();
    let offset = scene.durations()[index];
    let id = scene.id().clone();
    let mut ops = Vec::new();
    scene.walk(&mut |e| {
        for (property, track) in e.tracks() {
            if !track.iter().any(|k| k.seg == gone) {
                continue;
            }
            let mut merged: Track = Vec::with_capacity(track.len());
            for key in track {
                let moved = key.seg == gone;
                let at = if moved { key.at + offset } else { key.at };
                let seg = if moved { kept.clone() } else { key.seg.clone() };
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
            ops.push(Op::SetTrack {
                scene: id.clone(),
                id: e.id().clone(),
                property: *property,
                track: merged,
            });
        }
        let lifetime = e.lifetime();
        if lifetime.from.as_ref() == Some(&gone) || lifetime.to.as_ref() == Some(&gone) {
            let swap = |value: &Option<SegmentId>| {
                value
                    .as_ref()
                    .map(|v| if *v == gone { kept.clone() } else { v.clone() })
            };
            ops.push(Op::SetLifetime {
                scene: id.clone(),
                id: e.id().clone(),
                lifetime: Lifetime {
                    from: swap(&lifetime.from),
                    to: swap(&lifetime.to),
                },
            });
        }
    });
    ops.push(Op::RenameCue {
        scene: id.clone(),
        id: gone.clone(),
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
    pub defaults: &'a Defaults,
    /// For showing an edit while it is in progress: a change that will become a
    /// transition is shown at the playhead instead.
    pub preview: bool,
}

/// The ops for an edit, and a hint when it moves more than the author may expect.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Edit {
    pub ops: Vec<Op>,
    pub hint: Option<String>,
    /// Where in its segment the playhead should end up, if the segment grew.
    pub moved_ms: Option<u32>,
}

fn stroke_of(kind: &ElementKind) -> Option<Stroke> {
    match kind {
        ElementKind::Rect(r) => r.stroke(),
        ElementKind::Ellipse(e) => e.stroke(),
        ElementKind::Line(l) => Some(l.stroke()),
        ElementKind::Path(p) => p.stroke(),
        ElementKind::Arrow(a) => Some(a.stroke()),
        _ => None,
    }
}

fn number(value: f64) -> Value {
    Value::Number(Ratio::from_f64(value).unwrap_or(Ratio::ZERO))
}

/// A property's value when it has no keys. For a position, the numbers the
/// placement stores: `x` and `y`, or a relation's offset.
pub fn static_value(element: &Element, property: Property) -> Value {
    let transform = element.transform();
    let placement = match element.placement() {
        Placement::Absolute { x, y } => (*x, *y),
        Placement::Relative(relative) => (relative.dx, relative.dy),
    };
    let transparent = Value::Color(Color::from_rgba8(0, 0, 0, 0));
    match property {
        Property::X => number(placement.0.to_f64()),
        Property::Y => number(placement.1.to_f64()),
        Property::ScaleX => Value::Number(transform.scale_x()),
        Property::ScaleY => Value::Number(transform.scale_y()),
        Property::Rotation => number(transform.rotation().to_f64()),
        Property::Opacity => Value::Number(transform.opacity()),
        Property::Fill => match element.kind() {
            ElementKind::Rect(r) => Value::Color(r.fill()),
            ElementKind::Ellipse(e) => e.fill().map_or(transparent, Value::Color),
            ElementKind::Path(p) => p.fill().map_or(transparent, Value::Color),
            _ => transparent,
        },
        Property::StrokeColor => {
            stroke_of(element.kind()).map_or(transparent, |s| Value::Color(s.color))
        }
        Property::StrokeWidth => {
            number(stroke_of(element.kind()).map_or(0.0, |s| s.width.to_f64()))
        }
        Property::Shape => match element.kind() {
            ElementKind::Path(path) => Value::Shape(Arc::new(path.shape().clone())),
            ElementKind::Arrow(arrow) => Value::Shape(Arc::new(arrow.body().clone())),
            _ => number(0.0),
        },
        Property::EndX | Property::EndY => {
            let ElementKind::Arrow(arrow) = element.kind() else {
                return number(0.0);
            };
            let (x, y) = match &arrow.end().placement {
                Placement::Absolute { x, y } => (*x, *y),
                Placement::Relative(relative) => (relative.dx, relative.dy),
            };
            number(if property == Property::EndX { x } else { y }.to_f64())
        }
    }
}

/// A property's value at a moment.
pub fn value_at(scene: &Scene, element: &Element, property: Property, at: (usize, f64)) -> Value {
    element
        .track(property)
        .and_then(|track| sample(track, &scene.segment_order(), at.0, at.1))
        .unwrap_or_else(|| static_value(element, property))
}

fn coord_of(value: &Value) -> Result<Coord, OpError> {
    let number = value.as_number().ok_or(OpError::InvalidGeometry)?;
    Coord::from_f64(number).map_err(|_| OpError::InvalidGeometry)
}

fn static_op(
    scene: &Scene,
    element: &Element,
    property: Property,
    value: Value,
) -> Result<Op, OpError> {
    let (scene_id, id) = (scene.id().clone(), element.id().clone());
    let color = || value.as_color().ok_or(OpError::InvalidGeometry);
    let set_kind = |kind| {
        Ok(Op::SetElementKind {
            scene: scene_id.clone(),
            id: id.clone(),
            kind,
        })
    };
    let set_transform = |change: &dyn Fn(&mut Transform)| {
        let mut transform = *element.transform();
        change(&mut transform);
        Ok(Op::SetTransform {
            scene: scene_id.clone(),
            id: id.clone(),
            transform,
        })
    };
    let ratio = || match &value {
        Value::Number(n) => Ok(*n),
        _ => Err(OpError::InvalidGeometry),
    };
    let not_on_kind = |kind: &ElementKind| {
        Err(OpError::PropertyNotOnKind(
            property.name().to_string(),
            kind.name().to_string(),
        ))
    };
    match property {
        Property::Shape => {
            let shape = value.as_shape().ok_or(OpError::InvalidGeometry)?;
            match element.kind() {
                ElementKind::Path(p) => set_kind(ElementKind::Path(Path::new(
                    (**shape).clone(),
                    p.fill(),
                    p.stroke(),
                ))),
                ElementKind::Arrow(a) => {
                    let mut arrow = a.clone();
                    arrow.body = (**shape).clone();
                    set_kind(ElementKind::Arrow(arrow))
                }
                other => not_on_kind(other),
            }
        }
        Property::EndX | Property::EndY => {
            let ElementKind::Arrow(a) = element.kind() else {
                return not_on_kind(element.kind());
            };
            let number = coord_of(&value)?;
            let mut arrow = a.clone();
            let is_x = property == Property::EndX;
            match &mut arrow.end.placement {
                Placement::Absolute { x, y } => *(if is_x { x } else { y }) = number,
                Placement::Relative(relative) => {
                    *(if is_x {
                        &mut relative.dx
                    } else {
                        &mut relative.dy
                    }) = number;
                }
            }
            set_kind(ElementKind::Arrow(arrow))
        }
        Property::X | Property::Y => {
            let number = coord_of(&value)?;
            let placement = match element.placement().clone() {
                Placement::Absolute { x, y } => {
                    if property == Property::X {
                        Placement::at(number, y)
                    } else {
                        Placement::at(x, number)
                    }
                }
                Placement::Relative(mut relative) => {
                    if property == Property::X {
                        relative.dx = number;
                    } else {
                        relative.dy = number;
                    }
                    Placement::Relative(relative)
                }
            };
            Ok(Op::SetPlacement {
                scene: scene_id,
                id,
                placement,
            })
        }
        Property::ScaleX => {
            let n = ratio()?;
            set_transform(&|t| t.scale_x = n)
        }
        Property::ScaleY => {
            let n = ratio()?;
            set_transform(&|t| t.scale_y = n)
        }
        Property::Rotation => {
            let n = coord_of(&value)?;
            set_transform(&|t| t.rotation = n)
        }
        Property::Opacity => {
            let n = ratio()?;
            set_transform(&|t| t.opacity = n)
        }
        Property::Fill => match element.kind() {
            ElementKind::Rect(r) => set_kind(ElementKind::Rect(Rect::new(
                (r.w(), r.h()),
                color()?,
                r.stroke(),
                r.corner_radius(),
            ))),
            ElementKind::Ellipse(e) => set_kind(ElementKind::Ellipse(Ellipse::new(
                (e.w(), e.h()),
                Some(color()?),
                e.stroke(),
            ))),
            ElementKind::Path(p) => set_kind(ElementKind::Path(Path::new(
                p.shape().clone(),
                Some(color()?),
                p.stroke(),
            ))),
            other => not_on_kind(other),
        },
        Property::StrokeColor | Property::StrokeWidth => {
            let current = stroke_of(element.kind()).unwrap_or(Stroke {
                color: Color::from_rgba8(255, 255, 255, 255),
                width: Coord::from_pixels(2),
            });
            let stroke = if property == Property::StrokeColor {
                Stroke {
                    color: color()?,
                    ..current
                }
            } else {
                Stroke {
                    width: coord_of(&value)?,
                    ..current
                }
            };
            match element.kind() {
                ElementKind::Rect(r) => set_kind(ElementKind::Rect(Rect::new(
                    (r.w(), r.h()),
                    r.fill(),
                    Some(stroke),
                    r.corner_radius(),
                ))),
                ElementKind::Ellipse(e) => set_kind(ElementKind::Ellipse(Ellipse::new(
                    (e.w(), e.h()),
                    e.fill(),
                    Some(stroke),
                ))),
                ElementKind::Line(l) => {
                    set_kind(ElementKind::Line(Line::new((l.dx(), l.dy()), stroke)))
                }
                ElementKind::Path(p) => set_kind(ElementKind::Path(Path::new(
                    p.shape().clone(),
                    p.fill(),
                    Some(stroke),
                ))),
                ElementKind::Arrow(a) => {
                    let mut arrow = a.clone();
                    arrow.stroke = stroke;
                    set_kind(ElementKind::Arrow(arrow))
                }
                other => not_on_kind(other),
            }
        }
    }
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

fn shifted(track: &[Key], from: &Value, to: &Value) -> Option<(Track, f64)> {
    if let (Value::Shape(from), Value::Shape(to)) = (from, to) {
        return shifted_shapes(track, from, to);
    }
    let delta = to.as_number()? - from.as_number()?;
    let moved = track
        .iter()
        .map(|k| {
            Some(Key {
                v: number(k.v.as_number()? + delta),
                ..k.clone()
            })
        })
        .collect::<Option<Track>>()?;
    Some((moved, delta))
}

/// Moves every shape key by the per-node change from `from` to `to`, so the
/// whole animation shifts as numbers do. The delta reported is the largest
/// node move, rounded.
fn shifted_shapes(track: &[Key], from: &Shape, to: &Shape) -> Option<(Track, f64)> {
    if from.nodes().len() != to.nodes().len() {
        return None;
    }
    let deltas: Vec<(f64, f64)> = from
        .nodes()
        .iter()
        .zip(to.nodes())
        .map(|(a, b)| ((b.x() - a.x()).to_f64(), (b.y() - a.y()).to_f64()))
        .collect();
    let moved = track
        .iter()
        .map(|k| {
            let shape = k.v.as_shape()?;
            Some(Key {
                v: Value::Shape(Arc::new(shape.moved_by(&deltas))),
                ..k.clone()
            })
        })
        .collect::<Option<Track>>()?;
    let largest = deltas
        .iter()
        .map(|(dx, dy)| dx.hypot(*dy))
        .fold(0.0, f64::max);
    Some((moved, (largest * 100.0).round() / 100.0))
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
    let (index, ms) = context.playhead;
    let index = index.min(scene.segments().len() - 1);
    let durations = scene.durations();
    let at = rounded_ms(ms);
    let duration = durations[index];
    // A change at a segment's end animates into that end, in this segment.
    let transition = context.record && !context.preview && at >= duration;
    let length = context.defaults.transition_ms;
    let (start, end) = (duration.saturating_sub(length), duration.max(length));

    let mut draft = scene.clone();
    let mut ops = Vec::new();
    let mut hint = None;
    let current = scene.segments()[index].id().clone();

    for (id, property, value) in edits {
        let (property, value) = (*property, value.clone());
        let element = draft
            .element(id)
            .ok_or_else(|| OpError::UnknownElement(id.to_string()))?
            .clone();
        let old = value_at(scene, &element, property, (index, ms));
        let existing = element.track(property).map(<[Key]>::to_vec);
        let track = if transition {
            let mut track = existing.unwrap_or_default();
            let already_at_end = track.iter().any(|k| k.seg == current && k.at == end);
            if !already_at_end {
                put_key(
                    &draft,
                    &mut track,
                    Key {
                        seg: current.clone(),
                        at: start,
                        v: value_at(scene, &element, property, (index, f64::from(start))),
                        ease: Ease::Linear,
                    },
                    true,
                );
            }
            put_key(
                &draft,
                &mut track,
                Key {
                    seg: current.clone(),
                    at: end,
                    v: value.clone(),
                    ease: context.defaults.transition_ease,
                },
                true,
            );
            Some(track)
        } else if context.record {
            let mut track = existing.unwrap_or_default();
            put_key(
                &draft,
                &mut track,
                Key {
                    seg: current.clone(),
                    at,
                    v: value.clone(),
                    ease: context.defaults.transition_ease,
                },
                true,
            );
            Some(track)
        } else if let Some(mut track) = existing {
            if let Some(key) = track.iter_mut().find(|k| k.seg == current && k.at == at) {
                key.v = value.clone();
                Some(track)
            } else if let Some((moved, delta)) = shifted(&track, &old, &value) {
                let sign = if delta >= 0.0 { "+" } else { "" };
                hint = Some(format!(
                    "shifts all {} keyframes {sign}{delta}",
                    moved.len()
                ));
                Some(moved)
            } else {
                // A color has no difference to shift by, so the nearest key changes.
                let order = draft.segment_order();
                let rank = |k: &Key| (order.get(&k.seg).copied().unwrap_or(0), k.at);
                let nearest = track
                    .iter()
                    .rposition(|k| rank(k) <= (index, at))
                    .unwrap_or(0);
                track[nearest].v = value.clone();
                Some(track)
            }
        } else {
            None
        };
        let op = match track {
            Some(track) => Op::SetTrack {
                scene: scene.id().clone(),
                id: id.clone(),
                property,
                track,
            },
            None => static_op(&draft, &element, property, value)?,
        };
        apply_element_op(&mut draft, op.clone())?;
        ops.push(op);
    }
    let moved_ms = (transition && end > duration).then_some(end);
    Ok(Edit {
        ops,
        hint,
        moved_ms,
    })
}

/// The keys that fade an element in over `fade_ms` from the start of a segment.
fn fade_in_track(segment: &SegmentId, fade_ms: u32, ease: Ease) -> Track {
    vec![
        Key {
            seg: segment.clone(),
            at: 0,
            v: Value::Number(Ratio::ZERO),
            ease: Ease::Linear,
        },
        Key {
            seg: segment.clone(),
            at: fade_ms,
            v: Value::Number(Ratio::ONE),
            ease,
        },
    ]
}

/// The ops that give elements a birth in a segment and, optionally, a fade-in.
pub fn born_here(
    scene: &Scene,
    ids: &[ElementId],
    index: usize,
    fade_ms: Option<u32>,
    defaults: &Defaults,
) -> Result<Vec<Op>, OpError> {
    let segment = scene
        .segments()
        .get(index)
        .ok_or(OpError::IndexOutOfRange)?
        .id()
        .clone();
    let mut ops = Vec::new();
    for id in ids {
        let element = scene
            .element(id)
            .ok_or_else(|| OpError::UnknownElement(id.to_string()))?;
        ops.push(Op::SetLifetime {
            scene: scene.id().clone(),
            id: id.clone(),
            lifetime: Lifetime {
                from: Some(segment.clone()),
                to: element.lifetime().to.clone(),
            },
        });
        if let Some(fade_ms) = fade_ms {
            ops.push(Op::SetTrack {
                scene: scene.id().clone(),
                id: id.clone(),
                property: Property::Opacity,
                track: fade_in_track(&segment, fade_ms, defaults.transition_ease),
            });
        }
    }
    Ok(ops)
}

/// The moments in one segment at which the given rows have keys, in order.
pub fn key_times(scene: &Scene, ids: Option<&[ElementId]>, index: usize) -> BTreeSet<u32> {
    let segment = scene.segments()[index].id();
    let mut times = BTreeSet::new();
    scene.walk(&mut |e| {
        if ids.is_none_or(|ids| ids.contains(e.id())) {
            times.extend(
                e.tracks()
                    .values()
                    .flatten()
                    .filter(|k| &k.seg == segment)
                    .map(|k| k.at),
            );
        }
    });
    times
}

/// The shape a path or arrow stores, if it has one.
pub fn static_shape(element: &Element) -> Option<&Shape> {
    match element.kind() {
        ElementKind::Path(p) => Some(p.shape()),
        ElementKind::Arrow(a) => Some(a.body()),
        _ => None,
    }
}

/// The ops changing every shape of an element, static and keyed, the same
/// way, as one transaction (research R-04).
fn reshape_everywhere(
    scene: &Scene,
    element: &Element,
    change: impl Fn(&Shape) -> Result<Shape, OpError>,
) -> Result<Vec<Op>, OpError> {
    let shape = static_shape(element).ok_or_else(|| {
        OpError::PropertyNotOnKind("shape".to_string(), element.kind().name().to_string())
    })?;
    let changed = change(shape)?;
    let set_shape = static_op(
        scene,
        element,
        Property::Shape,
        Value::Shape(Arc::new(changed)),
    )?;
    let Some(track) = element.track(Property::Shape) else {
        return Ok(vec![set_shape]);
    };
    // Every op is checked as it applies, so the old keys go before the shape
    // changes, and the new keys come after.
    let mut ops = vec![
        Op::SetTrack {
            scene: scene.id().clone(),
            id: element.id().clone(),
            property: Property::Shape,
            track: Vec::new(),
        },
        set_shape,
    ];
    {
        let keyed = track
            .iter()
            .map(|key| {
                let shape = key.v.as_shape().ok_or(OpError::InvalidGeometry)?;
                Ok(Key {
                    v: Value::Shape(Arc::new(change(shape)?)),
                    ..key.clone()
                })
            })
            .collect::<Result<Track, OpError>>()?;
        ops.push(Op::SetTrack {
            scene: scene.id().clone(),
            id: element.id().clone(),
            property: Property::Shape,
            track: keyed,
        });
    }
    Ok(ops)
}

/// Adds a node at parameter `t` of `segment` in an element's shape and every
/// shape key, keeping each one's curve (FR-004, FR-020).
pub fn insert_node(
    scene: &Scene,
    element: &Element,
    segment: usize,
    t: f64,
) -> Result<Vec<Op>, OpError> {
    reshape_everywhere(scene, element, |shape| shape.subdivide(segment, t))
}

/// Removes node `index` from an element's shape and every shape key. An
/// arrow keeps its first and last nodes, which are its ends.
pub fn delete_node(scene: &Scene, element: &Element, index: usize) -> Result<Vec<Op>, OpError> {
    if let ElementKind::Arrow(arrow) = element.kind()
        && (index == 0 || index + 1 == arrow.body().nodes().len())
    {
        return Err(OpError::InvalidGeometry);
    }
    reshape_everywhere(scene, element, |shape| shape.delete_node(index))
}

/// Removes several nodes at once from an element's shape and every shape key.
pub fn delete_nodes(
    scene: &Scene,
    element: &Element,
    indexes: &[usize],
) -> Result<Vec<Op>, OpError> {
    let mut sorted = indexes.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    if let ElementKind::Arrow(arrow) = element.kind() {
        let last = arrow.body().nodes().len() - 1;
        if sorted.iter().any(|&i| i == 0 || i == last) {
            return Err(OpError::InvalidGeometry);
        }
    }
    reshape_everywhere(scene, element, |shape| {
        sorted
            .iter()
            .rev()
            .try_fold(shape.clone(), |shape, &index| shape.delete_node(index))
    })
}
