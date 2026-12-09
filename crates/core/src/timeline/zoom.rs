//! The zoom helpers (feature 036, research R-10): `zoom_to` fits a target into a zoom group's
//! box, or into the slide, with coinciding zoom and focus keys; `zoom_out` goes back to 1×.

use super::*;
use crate::eval::{Affine, Bounds, ResolvedElement};
use crate::model::Part;
use crate::track::{Key, Property, Track, Value};

/// Whose camera a helper moves.
#[derive(Debug, Clone, PartialEq)]
pub enum CameraOwner {
    /// A group, row or column, by ID.
    Group(ElementId),
    /// The slide camera of the scene.
    Slide,
}

/// How a target fills the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// All of it shows: the smaller of the two ratios.
    Contain,
    /// Its width fills the box.
    Width,
    /// Its height fills the box.
    Height,
}

impl Fit {
    pub fn parse(name: &str) -> Option<Fit> {
        match name {
            "contain" => Some(Fit::Contain),
            "width" => Some(Fit::Width),
            "height" => Some(Fit::Height),
            _ => None,
        }
    }
}

/// What to zoom onto: an element, or a tag or some lines of one.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoomTarget {
    pub id: ElementId,
    pub part: Option<Part>,
}

impl ZoomTarget {
    /// As the console writes it: `code1`, `code1.line(3)`, `code1.tag("ret")`.
    fn label(&self) -> String {
        match &self.part {
            None => self.id.to_string(),
            Some(Part::Tag(name)) => format!("{}.tag(\"{name}\")", self.id),
            Some(Part::Lines(first, last)) if first == last => format!("{}.line({first})", self.id),
            Some(Part::Lines(first, last)) => format!("{}.lines({first}, {last})", self.id),
        }
    }
}

/// When a helper's move happens: from `at_ms` for `ms` in the segment at `segment_index`.
#[derive(Debug, Clone, Copy)]
pub struct ZoomMove {
    pub segment_index: usize,
    pub at_ms: u32,
    pub ms: u32,
    pub ease: Ease,
}

fn refuse(reason: String) -> OpError {
    OpError::InvalidValue {
        member: "zoom_to",
        reason,
    }
}

fn owner_label(owner: &CameraOwner) -> String {
    match owner {
        CameraOwner::Group(id) => id.to_string(),
        CameraOwner::Slide => "the slide".to_string(),
    }
}

fn index_of(resolved: &ResolvedScene, id: &ElementId) -> Option<usize> {
    resolved.elements.iter().position(|e| &e.id == id)
}

/// The owner's resolved element, which must be a group.
fn owner_element<'r>(
    scene: &Scene,
    resolved: &'r ResolvedScene,
    id: &ElementId,
) -> Result<(usize, &'r ResolvedElement), OpError> {
    let element = scene
        .element(id)
        .ok_or_else(|| OpError::UnknownElement(id.to_string()))?;
    if !matches!(element.kind(), ElementKind::Group(_)) {
        return Err(refuse(format!("{id} is not a group, row or column")));
    }
    let index = index_of(resolved, id).ok_or_else(|| OpError::UnknownElement(id.to_string()))?;
    Ok((index, &resolved.elements[index]))
}

/// The frame the owner's children are placed in, as drawn on the slide.
fn content_frame(owner: &ResolvedElement) -> Affine {
    owner
        .transform
        .then_inner(owner.content.unwrap_or(Affine::IDENTITY))
}

/// The target's box in the owner's content frame: where its children are placed for a group,
/// slide content coordinates for the slide. It is measured as drawn at the resolved moment.
pub fn zoom_target_box(
    scene: &Scene,
    resolved: &ResolvedScene,
    owner: &CameraOwner,
    target: &ZoomTarget,
) -> Result<Bounds, OpError> {
    let index = index_of(resolved, &target.id)
        .ok_or_else(|| OpError::UnknownElement(target.id.to_string()))?;
    let element = &resolved.elements[index];
    let frame = match owner {
        CameraOwner::Group(id) => {
            let (owner_index, owner) = owner_element(scene, resolved, id)?;
            let mut at = element.parent;
            while let Some(parent) = at {
                if parent == owner_index {
                    break;
                }
                at = resolved.elements[parent].parent;
            }
            if at != Some(owner_index) {
                return Err(refuse(format!(
                    "{} is not inside {}",
                    target.label(),
                    owner_label(&CameraOwner::Group(*id))
                )));
            }
            content_frame(owner)
        }
        CameraOwner::Slide => resolved.camera,
    };
    let drawn = match &target.part {
        None => element.transform.apply_bounds(element.local_bounds),
        Some(part) => resolved
            .part_bounds(&target.id, part)
            .ok_or_else(|| refuse(format!("{} has no area", target.label())))?,
    };
    let inverse = frame
        .inverse()
        .ok_or_else(|| refuse(format!("{} is not shown", owner_label(owner))))?;
    let local = inverse.apply_bounds(drawn);
    if !(local.w > 0.0 && local.h > 0.0) {
        return Err(refuse(format!("{} has no area", target.label())));
    }
    Ok(local)
}

/// The owner's box and its zoom and focus at the resolved moment.
fn camera_now(
    scene: &Scene,
    resolved: &ResolvedScene,
    owner: &CameraOwner,
) -> Result<(Bounds, f64, (f64, f64)), OpError> {
    match owner {
        CameraOwner::Group(id) => {
            let (_, element) = owner_element(scene, resolved, id)?;
            let size = element.local_bounds;
            Ok(match element.camera {
                Some(camera) => (size, camera.zoom, camera.focus),
                None => (size, 1.0, size.center()),
            })
        }
        CameraOwner::Slide => {
            let (w, h) = resolved.slide_size;
            let slide = Bounds::new(0.0, 0.0, w, h);
            Ok(match resolved.played_slide_camera {
                Some(camera) => (slide, camera.zoom, camera.focus),
                None => (slide, 1.0, slide.center()),
            })
        }
    }
}

/// The zoom that fits a `tw×th` target into a `bw×bh` box, `pad` pixels in from its edges at
/// that zoom.
pub fn fit_zoom(box_size: (f64, f64), target: (f64, f64), pad: f64, fit: Fit) -> f64 {
    let room = |side: f64| (side - 2.0 * pad).max(1.0);
    let across = room(box_size.0) / target.0;
    let down = room(box_size.1) / target.1;
    match fit {
        Fit::Contain => across.min(down),
        Fit::Width => across,
        Fit::Height => down,
    }
}

fn number(value: f64) -> Result<Value, OpError> {
    Ratio::from_f64(value.max(0.0001))
        .map(Value::Number)
        .map_err(|_| refuse(format!("a zoom of {value} is out of range")))
}

fn point((x, y): (f64, f64)) -> Result<Value, OpError> {
    match (Coord::from_f64(x), Coord::from_f64(y)) {
        (Ok(x), Ok(y)) => Ok(Value::Point(x, y)),
        _ => Err(refuse(format!("a focus of ({x}, {y}) is out of range"))),
    }
}

/// Keys `property` from `from` at the move's start to `to` at its end, replacing keys at
/// exactly those moments and keeping the rest. A move of no time writes one key.
fn keyed(
    scene: &Scene,
    track: Option<&[Key]>,
    segment: SegmentId,
    step: ZoomMove,
    from: Value,
    to: Value,
) -> Track {
    let end = step.at_ms + step.ms;
    let mut track: Track = track.map(<[Key]>::to_vec).unwrap_or_default();
    track.retain(|k| !(k.seg == segment && (k.at == step.at_ms || k.at == end)));
    let key = |at, v| Key {
        seg: segment,
        at,
        v,
        ease: step.ease,
    };
    if step.ms > 0 {
        track.push(key(step.at_ms, from));
    }
    track.push(key(end, to));
    let order = scene.segment_order();
    track.sort_by_key(|k| (order.get(&k.seg).copied().unwrap_or(usize::MAX), k.at));
    track
}

/// The ops that move the owner's camera to `zoom` and `focus`: both tracks keyed at both moments.
fn camera_keys(
    scene: &Scene,
    resolved: &ResolvedScene,
    owner: &CameraOwner,
    step: ZoomMove,
    zoom: f64,
    focus: (f64, f64),
) -> Result<Vec<Op>, OpError> {
    let segment = *scene
        .segments()
        .get(step.segment_index)
        .ok_or(OpError::IndexOutOfRange)?
        .id();
    let (_, zoom_now, focus_now) = camera_now(scene, resolved, owner)?;
    let moves = [
        (Property::Zoom, number(zoom_now)?, number(zoom)?),
        (Property::Focus, point(focus_now)?, point(focus)?),
    ];
    match owner {
        CameraOwner::Group(id) => {
            let element = scene
                .element(id)
                .ok_or_else(|| OpError::UnknownElement(id.to_string()))?;
            Ok(moves
                .into_iter()
                .map(|(property, from, to)| Op::SetTrack {
                    scene: scene.id().clone(),
                    id: *id,
                    property,
                    track: keyed(scene, element.track(property), segment, step, from, to),
                })
                .collect())
        }
        CameraOwner::Slide => {
            let mut camera = scene.camera().clone();
            for (property, from, to) in moves {
                let track = keyed(
                    scene,
                    camera.tracks.get(&property).map(Vec::as_slice),
                    segment,
                    step,
                    from,
                    to,
                );
                camera.tracks.insert(property, track);
                if let Some(key) = property.as_prop_key() {
                    camera.exprs.remove(&key);
                }
            }
            Ok(vec![Op::SetSceneCamera {
                scene: scene.id().clone(),
                camera,
            }])
        }
    }
}

/// The ops for `zoom_to`: zoom and focus keys that fit `target` into the owner's box, `pad`
/// slide pixels in from its edges at the final zoom. `resolved` is the scene at the move's start.
pub fn zoom_to_keys(
    scene: &Scene,
    resolved: &ResolvedScene,
    owner: &CameraOwner,
    target: &ZoomTarget,
    pad: f64,
    fit: Fit,
    step: ZoomMove,
) -> Result<Vec<Op>, OpError> {
    let target_box = zoom_target_box(scene, resolved, owner, target)?;
    let (size, _, _) = camera_now(scene, resolved, owner)?;
    let zoom = fit_zoom((size.w, size.h), (target_box.w, target_box.h), pad, fit);
    camera_keys(scene, resolved, owner, step, zoom, target_box.center())
}

/// The ops for `zoom_out`: back to 1× and the centre of the owner's box.
pub fn zoom_out_keys(
    scene: &Scene,
    resolved: &ResolvedScene,
    owner: &CameraOwner,
    step: ZoomMove,
) -> Result<Vec<Op>, OpError> {
    let (size, _, _) = camera_now(scene, resolved, owner)?;
    camera_keys(scene, resolved, owner, step, 1.0, size.center())
}

/// Whether a camera's zoom or focus has a key at this moment: a zoom group's (`Some(id)`) or the
/// slide camera's (`None`). The flat view's frame label shows a diamond then.
pub fn camera_keyed_at(
    scene: &Scene,
    owner: Option<&ElementId>,
    (index, ms): (usize, f64),
) -> bool {
    let Some(segment) = scene.segments().get(index).map(|s| *s.id()) else {
        return false;
    };
    let tracks = |property| match owner {
        Some(id) => scene.element(id).and_then(|e| e.track(property)),
        None => scene.camera().tracks.get(&property).map(Vec::as_slice),
    };
    [crate::track::Property::Zoom, crate::track::Property::Focus]
        .into_iter()
        .any(|property| {
            tracks(property).is_some_and(|keys| {
                keys.iter()
                    .any(|k| k.seg == segment && (f64::from(k.at) - ms).abs() < 0.5)
            })
        })
}

/// What a drag of the flat view's camera frame changed: the zoom and the focus together for a
/// zoom drag (FR-022), the focus alone for a move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraEdit {
    pub zoom: Option<f64>,
    pub focus: (f64, f64),
}

/// The ops a camera frame drag makes at the playhead, under the usual rules for animated
/// properties: a zoom group's go through `edit_properties`; the slide camera's key both
/// members when recording or when they already have keys, and otherwise set the stored values.
/// The flag says the edit writes keys.
pub fn edit_camera(
    scene: &Scene,
    owner: &CameraOwner,
    edit: CameraEdit,
    context: EditContext<'_>,
) -> Result<(Edit, bool), OpError> {
    let zoom = edit.zoom.map(number).transpose()?;
    let focus = point(edit.focus)?;
    match owner {
        CameraOwner::Group(id) => {
            let mut edits = Vec::new();
            if let Some(zoom) = zoom {
                edits.push((*id, Property::Zoom, zoom));
            }
            edits.push((*id, Property::Focus, focus));
            let done = edit_properties(scene, &edits, context)?;
            let keyed = done.ops.iter().any(|op| {
                matches!(
                    op,
                    Op::SetTrack {
                        property: Property::Zoom | Property::Focus,
                        ..
                    }
                )
            });
            Ok((done, keyed))
        }
        CameraOwner::Slide => {
            let mut camera = scene.camera().clone();
            let keyed = context.record
                || camera.tracks.contains_key(&Property::Zoom)
                || camera.tracks.contains_key(&Property::Focus);
            let segment = *scene
                .segments()
                .get(context.playhead.0)
                .ok_or(OpError::IndexOutOfRange)?
                .id();
            let at = crate::timeline::round_to_frame(context.playhead.1);
            let mut members = vec![(Property::Focus, focus)];
            if let Some(zoom) = zoom {
                members.push((Property::Zoom, zoom));
            }
            for (property, value) in members {
                if let Some(key) = property.as_prop_key() {
                    camera.exprs.remove(&key);
                }
                if keyed {
                    let mut track = camera.tracks.remove(&property).unwrap_or_default();
                    crate::timeline::put_key(
                        scene,
                        &mut track,
                        Key {
                            seg: segment,
                            at,
                            v: value,
                            ease: context.settings.transition_ease,
                        },
                        true,
                    );
                    camera.tracks.insert(property, track);
                } else {
                    match value {
                        Value::Number(zoom) => camera.zoom = zoom,
                        Value::Point(x, y) => camera.focus = Some((x, y)),
                        _ => {}
                    }
                }
            }
            let ops = vec![Op::SetSceneCamera {
                scene: scene.id().clone(),
                camera,
            }];
            Ok((
                Edit {
                    ops,
                    hint: None,
                    moved_ms: None,
                },
                keyed,
            ))
        }
    }
}
