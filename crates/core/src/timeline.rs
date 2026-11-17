//! Edits to a scene's timing and at the playhead, as lists of ops.

use crate::color::Color;
use crate::coord::{Coord, Ratio};
use crate::eval::ResolvedScene;
use crate::ids::{ElementId, SegmentId};
use crate::markup;
use crate::model::{
    Defaults, Element, ElementKind, Ellipse, Length, Lifetime, Part, Path, Placement, Rect,
    Reference, Scene, Segment, Stroke, Transform,
};
use crate::op::{Op, OpError, apply_element_op};
use crate::shape::Shape;
use crate::track::{Ease, Key, Property, Track, Value, sample};
use std::collections::{BTreeSet, HashSet};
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
        if let ElementKind::Path(arrow) = e.kind()
            && let Some(path_end) = arrow.end()
            && let Placement::Relative(relative) = &path_end.placement
            && let Reference::Element {
                id: target,
                part: Some(Part::Tag(tag)),
            } = &relative.reference
            && target == id
            && lost.contains(tag)
            && let Some(current) = resolved.get(e.id())
            && let crate::eval::ResolvedKind::Path {
                ends: Some(ends), ..
            } = &current.kind
        {
            let (wx, wy) = current.transform.apply(ends.end.0, ends.end.1);
            let (px, py) = resolved
                .parent_transform(current)
                .inverse()
                .map_or((wx, wy), |i| i.apply(wx, wy));
            if let (Ok(x), Ok(y)) = (Coord::from_f64(px), Coord::from_f64(py)) {
                let mut held = arrow.clone();
                if let Some(end) = &mut held.end
                    && let Placement::Relative(r) = &mut end.placement
                {
                    r.held = Some((x, y));
                }
                ops.push(Op::SetElementKind {
                    scene: scene.id().clone(),
                    id: e.id().clone(),
                    kind: ElementKind::Path(held),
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
    colors: &[(String, Color)],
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
                            seg: current.clone(),
                            at: t,
                            v: value.clone(),
                            ease: later.ease,
                        });
                    }
                    // The first key of a segment shows no easing; it takes the usual default
                    // (ease-in-out) so it looks like any other key the editor makes.
                    out.push(Key {
                        seg: new.clone(),
                        at: 0,
                        v: value,
                        ease: Ease::EaseInOut,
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
    colors: &[(String, Color)],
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
            if let Some(track) = split_track(track, scene, colors, index, at, &new) {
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
    /// The project colors, for sampling color transitions between them.
    pub colors: &'a [(String, Color)],
    /// For showing an edit while it is in progress: a change that will become a
    /// transition is shown at the playhead instead.
    pub preview: bool,
    /// The scene as shown, so an automatically placed element can be fixed where it is when its
    /// position is edited. Without it, such an element is treated as being at its parent's origin.
    pub resolved: Option<&'a crate::eval::ResolvedScene>,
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
        ElementKind::Rect(r) => r.stroke().cloned(),
        ElementKind::Ellipse(e) => e.stroke().cloned(),
        ElementKind::Path(p) => p.stroke().cloned(),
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
        Placement::Auto { .. } => (Coord::ZERO, Coord::ZERO),
    };
    let transparent = Value::Color(Color::from_rgba8(0, 0, 0, 0).into());
    match property {
        Property::X => number(placement.0.to_f64()),
        Property::Y => number(placement.1.to_f64()),
        Property::ScaleX => Value::Number(transform.scale_x()),
        Property::ScaleY => Value::Number(transform.scale_y()),
        Property::Rotation => number(transform.rotation().to_f64()),
        Property::Opacity => Value::Number(transform.opacity()),
        Property::Fill => match element.kind() {
            ElementKind::Rect(r) => r.fill().map_or(transparent, |c| Value::Color(c.clone())),
            ElementKind::Ellipse(e) => e.fill().map_or(transparent, |c| Value::Color(c.clone())),
            ElementKind::Path(p) => p.fill().map_or(transparent, |c| Value::Color(c.clone())),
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
            _ => number(0.0),
        },
        Property::W | Property::H => {
            let ElementKind::Group(group) = element.kind() else {
                return number(0.0);
            };
            let length = if property == Property::W {
                group.w()
            } else {
                group.h()
            };
            number(length.and_then(Length::px).map_or(0.0, Coord::to_f64))
        }
        Property::AlignX | Property::AlignY => {
            let ElementKind::Group(group) = element.kind() else {
                return number(0.5);
            };
            let (fx, fy) = group.align();
            Value::Number(if property == Property::AlignX { fx } else { fy })
        }
        Property::EndX | Property::EndY => {
            let ElementKind::Path(path) = element.kind() else {
                return number(0.0);
            };
            let Some(end) = path.end() else {
                return number(0.0);
            };
            let (x, y) = match &end.placement {
                Placement::Absolute { x, y } => (*x, *y),
                Placement::Relative(relative) => (relative.dx, relative.dy),
                Placement::Auto { .. } => (Coord::ZERO, Coord::ZERO),
            };
            number(if property == Property::EndX { x } else { y }.to_f64())
        }
    }
}

/// A property's value at a moment.
pub fn value_at(
    scene: &Scene,
    element: &Element,
    property: Property,
    at: (usize, f64),
    colors: &[(String, Color)],
) -> Value {
    element
        .track(property)
        .and_then(|track| sample(track, &scene.segment_order(), at.0, at.1, colors))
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
    let color = || value.as_color().cloned().ok_or(OpError::InvalidGeometry);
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
        Property::W | Property::H => {
            let ElementKind::Group(group) = element.kind() else {
                return not_on_kind(element.kind());
            };
            let size = Some(Length::Px(coord_of(&value)?));
            let (w, h) = if property == Property::W {
                (size, group.h())
            } else {
                (group.w(), size)
            };
            set_kind(ElementKind::Group(group.clone().with_size(w, h)))
        }
        Property::AlignX | Property::AlignY => {
            let ElementKind::Group(group) = element.kind() else {
                return not_on_kind(element.kind());
            };
            let (fx, fy) = group.align();
            let n = ratio()?;
            let align = if property == Property::AlignX {
                (n, fy)
            } else {
                (fx, n)
            };
            set_kind(ElementKind::Group(group.clone().with_align(align)))
        }
        Property::Shape => {
            let shape = value.as_shape().ok_or(OpError::InvalidGeometry)?;
            match element.kind() {
                ElementKind::Path(p) => {
                    let mut path = p.clone();
                    path.shape = (**shape).clone();
                    set_kind(ElementKind::Path(path))
                }
                other => not_on_kind(other),
            }
        }
        Property::EndX | Property::EndY => {
            let ElementKind::Path(a) = element.kind() else {
                return not_on_kind(element.kind());
            };
            if a.end().is_none() {
                return not_on_kind(element.kind());
            }
            let number = coord_of(&value)?;
            let mut arrow = a.clone();
            let is_x = property == Property::EndX;
            let Some(end) = &mut arrow.end else {
                return not_on_kind(element.kind());
            };
            match &mut end.placement {
                Placement::Absolute { x, y } => *(if is_x { x } else { y }) = number,
                Placement::Auto { .. } => {
                    return Err(OpError::InvalidRelation(
                        "a path's end needs a position".to_string(),
                    ));
                }
                Placement::Relative(relative) => {
                    *(if is_x {
                        &mut relative.dx
                    } else {
                        &mut relative.dy
                    }) = number;
                }
            }
            set_kind(ElementKind::Path(arrow))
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
                Placement::Auto { .. } => {
                    if property == Property::X {
                        Placement::at(number, Coord::ZERO)
                    } else {
                        Placement::at(Coord::ZERO, number)
                    }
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
                Some(color()?),
                r.stroke().cloned(),
                r.corner_radius(),
            ))),
            ElementKind::Ellipse(e) => set_kind(ElementKind::Ellipse(Ellipse::new(
                (e.w(), e.h()),
                Some(color()?),
                e.stroke().cloned(),
            ))),
            ElementKind::Path(p) => set_kind(ElementKind::Path(Path::new(
                p.shape().clone(),
                Some(color()?),
                p.stroke().cloned(),
            ))),
            other => not_on_kind(other),
        },
        Property::StrokeColor | Property::StrokeWidth => {
            let current = stroke_of(element.kind()).unwrap_or(Stroke {
                color: Color::from_rgba8(255, 255, 255, 255).into(),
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
                    r.fill().cloned(),
                    Some(stroke),
                    r.corner_radius(),
                ))),
                ElementKind::Ellipse(e) => set_kind(ElementKind::Ellipse(Ellipse::new(
                    (e.w(), e.h()),
                    e.fill().cloned(),
                    Some(stroke),
                ))),
                ElementKind::Path(p) => {
                    let mut path = p.clone();
                    path.stroke = Some(stroke);
                    set_kind(ElementKind::Path(path))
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
    // An automatically placed element whose position changes is first fixed where it is shown,
    // so keys and offsets start from there (FR-018).
    let mut fixed = Vec::new();
    let mut base = scene.clone();
    for (id, property, _) in edits {
        // A group's size can be keyed only in pixels: an unsized axis is first fixed at its size
        // now, and a relative size cannot be animated (R-08).
        if !matches!(property, Property::W | Property::H) {
            continue;
        }
        let Some(ElementKind::Group(group)) = base.element(id).map(Element::kind).cloned() else {
            continue;
        };
        let length = if *property == Property::W {
            group.w()
        } else {
            group.h()
        };
        if length.is_some_and(Length::is_relative) {
            return Err(OpError::InvalidRelation(format!(
                "{id} has a relative {}, which cannot be animated",
                property.name()
            )));
        }
        if length.is_some() {
            continue;
        }
        let Some(shown) = context.resolved.and_then(|r| r.get(id)) else {
            continue;
        };
        let now = |value: f64| Coord::from_f64(value).map(Length::Px).ok();
        let (w, h) = if *property == Property::W {
            (now(shown.local_bounds.w), group.h())
        } else {
            (group.w(), now(shown.local_bounds.h))
        };
        let op = Op::SetElementKind {
            scene: base.id().clone(),
            id: id.clone(),
            kind: ElementKind::Group(group.with_size(w, h)),
        };
        crate::op::apply_element_op(&mut base, op.clone())?;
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
                    id: id.clone(),
                    placement: Placement::at(
                        Coord::from_f64(shown.local.x).map_err(|_| OpError::InvalidGeometry)?,
                        Coord::from_f64(shown.local.y).map_err(|_| OpError::InvalidGeometry)?,
                    ),
                };
                let mut doc_scene = base.clone();
                crate::op::apply_element_op(&mut doc_scene, op.clone())?;
                base = doc_scene;
                fixed.push(op);
            }
        }
    }
    let scene = &base;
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
    let mut ops = fixed;
    let mut shifts = ShiftHint::default();
    let current = scene.segments()[index].id().clone();

    for (id, property, value) in edits {
        let (property, value) = (*property, value.clone());
        let element = draft
            .element(id)
            .ok_or_else(|| OpError::UnknownElement(id.to_string()))?
            .clone();
        let old = value_at(scene, &element, property, (index, ms), context.colors);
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
                        v: value_at(
                            scene,
                            &element,
                            property,
                            (index, f64::from(start)),
                            context.colors,
                        ),
                        ease: context.defaults.transition_ease,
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
                shifts.shifts.push((property, moved.len(), delta));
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
        hint: (!shifts.shifts.is_empty()).then(|| shifts.to_string()),
        moved_ms,
    })
}

/// Edits that moved whole animations instead of one key: which property, how many keys and by
/// how much. Shown to the author in one sentence that says why and what to do instead
/// (feature 015, R-20).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShiftHint {
    pub shifts: Vec<(Property, usize, f64)>,
}

impl std::fmt::Display for ShiftHint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let parts: Vec<String> = self
            .shifts
            .iter()
            .map(|(property, count, delta)| {
                let keys = if *count == 1 { "keyframe" } else { "keyframes" };
                let rounded = (delta * 100.0).round() / 100.0;
                let sign = if rounded >= 0.0 { "+" } else { "" };
                format!("{} ({count} {keys}) by {sign}{rounded}", property.name())
            })
            .collect();
        let list = match parts.as_slice() {
            [] => String::new(),
            [one] => one.clone(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        };
        write!(
            f,
            "Moving all keyframes of {list}, because the playhead is not on a keyframe. \
             Turn on Record or move the playhead onto a keyframe to change one key."
        )
    }
}

/// The keys that fade an element in over `fade_ms` from the start of a segment.
fn fade_in_track(segment: &SegmentId, fade_ms: u32, ease: Ease) -> Track {
    vec![
        Key {
            seg: segment.clone(),
            at: 0,
            v: Value::Number(Ratio::ZERO),
            ease,
        },
        Key {
            seg: segment.clone(),
            at: fade_ms,
            v: Value::Number(Ratio::ONE),
            ease,
        },
    ]
}

/// Which end of an element's life a fade belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FadeSide {
    In,
    Out,
}

/// A fade read back from opacity keys (feature 009, research R-07).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FadeState {
    None,
    /// Its length in milliseconds.
    Ms(u32),
    /// Opacity is animated in another way around that end.
    Custom,
}

/// The segment positions an element is born in and dies at the end of.
fn life_segments(scene: &Scene, element: &Element) -> (usize, usize) {
    scene.lifetime_range(element.lifetime())
}

/// The element's opacity keys in one segment, with their positions in the track.
fn opacity_keys_in(scene: &Scene, element: &Element, index: usize) -> Vec<(usize, Key)> {
    let Some(segment) = scene.segments().get(index).map(|s| s.id().clone()) else {
        return Vec::new();
    };
    element
        .track(Property::Opacity)
        .map(|track| {
            track
                .iter()
                .enumerate()
                .filter(|(_, k)| k.seg == segment)
                .map(|(i, k)| (i, k.clone()))
                .collect()
        })
        .unwrap_or_default()
}

fn near(value: &Value, target: f64) -> bool {
    value.as_number().is_some_and(|v| (v - target).abs() < 1e-4)
}

/// The keys of a fade-in or fade-out, if the element has one, as track positions.
fn fade_keys(scene: &Scene, element: &Element, side: FadeSide) -> Option<[usize; 2]> {
    let opacity = element.transform().opacity().to_f64();
    let shown = |v: &Value| near(v, opacity) || near(v, 1.0);
    let (first, last) = life_segments(scene, element);
    match side {
        FadeSide::In => match opacity_keys_in(scene, element, first).as_slice() {
            [(a, ka), (b, kb), ..]
                if ka.at == 0 && near(&ka.v, 0.0) && shown(&kb.v) && kb.at > 0 =>
            {
                Some([*a, *b])
            }
            _ => None,
        },
        FadeSide::Out => {
            let keys = opacity_keys_in(scene, element, last);
            let fade_in = if first == last {
                fade_keys(scene, element, FadeSide::In)
            } else {
                None
            };
            match keys.as_slice() {
                [.., (a, ka), (b, kb)]
                    if shown(&ka.v)
                        && near(&kb.v, 0.0)
                        && kb.at > ka.at
                        && fade_in.is_none_or(|f| !f.contains(a)) =>
                {
                    Some([*a, *b])
                }
                _ => None,
            }
        }
    }
}

/// What an element's fade-in or fade-out is now.
pub fn fade_state(scene: &Scene, element: &Element, side: FadeSide) -> FadeState {
    if let Some([a, b]) = fade_keys(scene, element, side) {
        let track = element.track(Property::Opacity).unwrap_or_default();
        return FadeState::Ms(track[b].at - track[a].at);
    }
    let (first, last) = life_segments(scene, element);
    let index = if side == FadeSide::In { first } else { last };
    let mut keys = opacity_keys_in(scene, element, index);
    // The other side's fade, alone in a one-segment life, is not a custom animation of this one.
    let other = match side {
        FadeSide::In => FadeSide::Out,
        FadeSide::Out => FadeSide::In,
    };
    if first == last
        && let Some(found) = fade_keys(scene, element, other)
    {
        keys.retain(|(i, _)| !found.contains(i));
    }
    if keys.is_empty() {
        FadeState::None
    } else {
        FadeState::Custom
    }
}

/// The ops that set or remove an element's fade-in or fade-out, as opacity keys. A fade-out ends
/// at the segment's length without this element's opacity keys in it, and at least the fade's
/// length (research R-07). Other opacity keys are kept.
pub fn set_fade(
    scene: &Scene,
    element: &Element,
    side: FadeSide,
    ms: Option<u32>,
    defaults: &Defaults,
) -> Result<Vec<Op>, OpError> {
    if fade_state(scene, element, side) == FadeState::Custom {
        return Err(OpError::InvalidRelation(
            "opacity is animated otherwise; edit its keys".to_string(),
        ));
    }
    let mut track: Track = element
        .track(Property::Opacity)
        .map(<[Key]>::to_vec)
        .unwrap_or_default();
    if let Some([a, b]) = fade_keys(scene, element, side) {
        track.remove(b);
        track.remove(a);
    }
    if let Some(ms) = ms.filter(|ms| *ms > 0) {
        let (first, last) = life_segments(scene, element);
        let index = if side == FadeSide::In { first } else { last };
        let segment = scene
            .segments()
            .get(index)
            .ok_or(OpError::IndexOutOfRange)?
            .id()
            .clone();
        let opacity = Value::Number(element.transform().opacity());
        let key = |at: u32, v: Value, ease: Ease| Key {
            seg: segment.clone(),
            at,
            v,
            ease,
        };
        match side {
            FadeSide::In => {
                track.push(key(0, Value::Number(Ratio::ZERO), defaults.transition_ease));
                track.push(key(ms, opacity, defaults.transition_ease));
            }
            FadeSide::Out => {
                let mut end = 0u32;
                scene.walk(&mut |e| {
                    for (property, keys) in e.tracks() {
                        if e.id() == element.id() && *property == Property::Opacity {
                            continue;
                        }
                        for k in keys.iter().filter(|k| k.seg == segment) {
                            end = end.max(k.at);
                        }
                    }
                });
                let end = end.max(ms);
                track.push(key(end - ms, opacity, defaults.transition_ease));
                track.push(key(
                    end,
                    Value::Number(Ratio::ZERO),
                    defaults.transition_ease,
                ));
            }
        }
        let order = scene.segment_order();
        track.sort_by_key(|k| (order.get(&k.seg).copied().unwrap_or(usize::MAX), k.at));
        track.dedup_by(|a, b| a.seg == b.seg && a.at == b.at);
    }
    Ok(vec![Op::SetTrack {
        scene: scene.id().clone(),
        id: element.id().clone(),
        property: Property::Opacity,
        track,
    }])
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

/// The shape a path stores, if it has one.
pub fn static_shape(element: &Element) -> Option<&Shape> {
    match element.kind() {
        ElementKind::Path(p) => Some(p.shape()),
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

/// Removes node `index` from an element's shape and every shape key. Removing an end node
/// makes its neighbour the new end, and a pinned end's attachment stays with it (feature 012,
/// data model). The ops are refused when the pinned path's stored ends would then coincide.
pub fn delete_node(scene: &Scene, element: &Element, index: usize) -> Result<Vec<Op>, OpError> {
    delete_nodes(scene, element, &[index])
}

/// A pinned path's start is where its stored first node is, so when the first node goes the rest
/// shift onto it: the start stays put and the body keeps its shape between the ends.
fn keep_first_node(before: &Shape, after: Shape) -> Shape {
    let (old, new) = (&before.nodes()[0], &after.nodes()[0]);
    let delta = (
        old.x().to_f64() - new.x().to_f64(),
        old.y().to_f64() - new.y().to_f64(),
    );
    let count = after.nodes().len();
    after.moved_by(&vec![delta; count])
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
    let pinned = matches!(element.kind(), ElementKind::Path(path) if path.is_pinned());
    let first_goes = sorted.first() == Some(&0);
    reshape_everywhere(scene, element, |shape| {
        let after = sorted
            .iter()
            .rev()
            .try_fold(shape.clone(), |shape, &index| shape.delete_node(index))?;
        Ok(if pinned && first_goes {
            keep_first_node(shape, after)
        } else {
            after
        })
    })
}

/// The ops unpinning a path: its end is dropped and the current mapping of its stored nodes is
/// baked into them, so nothing moves (feature 012, research R-02). Refused while the shape or the
/// end is animated, since each key would need its own mapping. A free path gives no ops.
pub fn unpin(
    scene: &Scene,
    element: &Element,
    resolved: &ResolvedScene,
) -> Result<Vec<Op>, OpError> {
    let ElementKind::Path(path) = element.kind() else {
        return Err(OpError::PropertyNotOnKind(
            "end".to_string(),
            element.kind().name().to_string(),
        ));
    };
    if !path.is_pinned() {
        return Ok(Vec::new());
    }
    if [Property::Shape, Property::EndX, Property::EndY]
        .iter()
        .any(|p| element.tracks().contains_key(p))
    {
        return Err(OpError::InvalidRelation(
            "remove the path's shape and end keys before unpinning it".to_string(),
        ));
    }
    let current = resolved
        .get(element.id())
        .ok_or_else(|| OpError::UnknownElement(element.id().to_string()))?;
    let crate::eval::ResolvedKind::Path {
        ends: Some(ends), ..
    } = &current.kind
    else {
        return Err(OpError::InvalidGeometry);
    };
    let shape = path.shape();
    let nodes = shape.nodes();
    let point = |n: &crate::shape::Node| kurbo::Point::new(n.x().to_f64(), n.y().to_f64());
    let frame = crate::path_end::stored_frame(
        (point(&nodes[0]), point(&nodes[nodes.len() - 1])),
        (
            kurbo::Point::new(ends.chord.0.0, ends.chord.0.1),
            kurbo::Point::new(ends.chord.1.0, ends.chord.1.1),
        ),
    )
    .ok_or(OpError::InvalidGeometry)?;
    let coord = |v: f64| Coord::from_f64(v).map_err(|_| OpError::InvalidGeometry);
    let handle = |h: Option<(Coord, Coord)>| -> Result<Option<(Coord, Coord)>, OpError> {
        h.map(|(x, y)| {
            let v = frame * kurbo::Point::new(x.to_f64(), y.to_f64()) - frame * kurbo::Point::ZERO;
            Ok((coord(v.x)?, coord(v.y)?))
        })
        .transpose()
    };
    let baked = nodes
        .iter()
        .map(|n| {
            let p = frame * point(n);
            Ok(crate::shape::Node::new(
                (coord(p.x)?, coord(p.y)?),
                handle(n.in_handle())?,
                handle(n.out_handle())?,
                n.is_smooth(),
            ))
        })
        .collect::<Result<Vec<_>, OpError>>()?;
    let mut free = path.clone();
    free.set_shape(Shape::new(baked, shape.is_closed()));
    free.set_end(None);
    Ok(vec![Op::SetElementKind {
        scene: scene.id().clone(),
        id: element.id().clone(),
        kind: ElementKind::Path(free),
    }])
}

/// The ops giving a pinned path the node positions of `slide_shape`, which is its shape on the
/// slide with some nodes moved (feature 012, FR-007a, research R-07). A moved first or last node
/// moves that end: the start's placement becomes the point (detaching it) and the end becomes a
/// fixed point there. Every other node and every handle keeps its position on the slide, so only
/// the dragged end moves. Refused while the path's position, end or shape is animated.
pub fn move_pinned_nodes(
    scene: &Scene,
    element: &Element,
    resolved: &ResolvedScene,
    slide_shape: &Shape,
) -> Result<Vec<Op>, OpError> {
    let ElementKind::Path(path) = element.kind() else {
        return Err(OpError::InvalidGeometry);
    };
    let Some(path_end) = path.end() else {
        return Err(OpError::InvalidGeometry);
    };
    if [
        Property::Shape,
        Property::EndX,
        Property::EndY,
        Property::X,
        Property::Y,
    ]
    .iter()
    .any(|p| element.tracks().contains_key(p))
    {
        return Err(OpError::InvalidRelation(
            "an animated path's ends move with `start` and `end`".to_string(),
        ));
    }
    let current = resolved
        .get(element.id())
        .ok_or_else(|| OpError::UnknownElement(element.id().to_string()))?;
    let crate::eval::ResolvedKind::Path {
        ends: Some(ends), ..
    } = &current.kind
    else {
        return Err(OpError::InvalidGeometry);
    };
    let stored = path.shape();
    if slide_shape.nodes().len() != stored.nodes().len() {
        return Err(OpError::ShapeMismatch(element.id().to_string()));
    }
    let world = current.transform;
    let to_parent = resolved
        .parent_transform(current)
        .inverse()
        .ok_or(OpError::InvalidGeometry)?;
    let point = |n: &crate::shape::Node| kurbo::Point::new(n.x().to_f64(), n.y().to_f64());
    let slide_point = |(x, y): (f64, f64)| {
        let (sx, sy) = world.apply(x, y);
        kurbo::Point::new(sx, sy)
    };
    let (old_start, old_end) = (slide_point(ends.chord.0), slide_point(ends.chord.1));
    let last = stored.nodes().len() - 1;
    let new_start = point(&slide_shape.nodes()[0]);
    let new_end = point(&slide_shape.nodes()[last]);
    let moved = |a: kurbo::Point, b: kurbo::Point| (a - b).hypot() > 0.005;
    let coord = |v: f64| Coord::from_f64(v).map_err(|_| OpError::InvalidGeometry);
    let mut ops = Vec::new();
    let mut changed = path.clone();
    if moved(new_start, old_start) {
        // The origin moves with the start, in the parent's coordinates.
        let (ox, oy) = to_parent.apply(old_start.x, old_start.y);
        let (nx, ny) = to_parent.apply(new_start.x, new_start.y);
        // An attached start keeps its relation and changes only its offset.
        let placement = match element.placement() {
            Placement::Relative(relative) => Placement::Relative(crate::model::Relative {
                dx: coord(relative.dx.to_f64() + nx - ox)?,
                dy: coord(relative.dy.to_f64() + ny - oy)?,
                ..relative.clone()
            }),
            _ => Placement::at(
                coord(current.local.x + nx - ox)?,
                coord(current.local.y + ny - oy)?,
            ),
        };
        ops.push(Op::SetPlacement {
            scene: scene.id().clone(),
            id: element.id().clone(),
            placement,
        });
    }
    if moved(new_end, old_end) {
        let (x, y) = to_parent.apply(new_end.x, new_end.y);
        // An attached end, likewise.
        let placement = match &path_end.placement {
            Placement::Relative(relative) => {
                let (ox, oy) = to_parent.apply(old_end.x, old_end.y);
                Placement::Relative(crate::model::Relative {
                    dx: coord(relative.dx.to_f64() + x - ox)?,
                    dy: coord(relative.dy.to_f64() + y - oy)?,
                    ..relative.clone()
                })
            }
            _ => Placement::at(coord(x)?, coord(y)?),
        };
        changed.set_end(Some(crate::path_end::PathEnd {
            placement,
            gap: path_end.gap,
        }));
    }
    let frame = crate::path_end::stored_frame(
        (point(&stored.nodes()[0]), point(&stored.nodes()[last])),
        (new_start, new_end),
    )
    .ok_or(OpError::InvalidGeometry)?;
    let back = frame.inverse();
    let handle = |h: Option<(Coord, Coord)>| -> Result<Option<(Coord, Coord)>, OpError> {
        h.map(|(x, y)| {
            let v = back * kurbo::Point::new(x.to_f64(), y.to_f64()) - back * kurbo::Point::ZERO;
            Ok((coord(v.x)?, coord(v.y)?))
        })
        .transpose()
    };
    let nodes = slide_shape
        .nodes()
        .iter()
        .zip(stored.nodes())
        .enumerate()
        .map(|(i, (on_slide, kept))| {
            let (x, y) = if i == 0 || i == last {
                (kept.x(), kept.y())
            } else {
                let p = back * point(on_slide);
                (coord(p.x)?, coord(p.y)?)
            };
            Ok(crate::shape::Node::new(
                (x, y),
                handle(on_slide.in_handle())?,
                handle(on_slide.out_handle())?,
                on_slide.is_smooth(),
            ))
        })
        .collect::<Result<Vec<_>, OpError>>()?;
    changed.set_shape(Shape::new(nodes, stored.is_closed()));
    ops.push(Op::SetElementKind {
        scene: scene.id().clone(),
        id: element.id().clone(),
        kind: ElementKind::Path(changed),
    });
    Ok(ops)
}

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
