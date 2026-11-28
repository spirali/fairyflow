//! Path ends on the canvas (feature 012, formerly arrows): candidate anchors for attaching
//! ends, the console expressions that echo them, the ops that set an end, and bending a segment
//! with the node tool.

use crate::protocol::{ArrowSide, OverlayArrow};
use fairyflow_core::Settings;
use fairyflow_core::path_end::{Head, PathEnd, straight_body};
use fairyflow_core::{
    Coord, Element, ElementId, ElementKind, Op, Path, Placement, ResolvedKind, ResolvedScene,
    Scene, SceneId, Stroke,
};

/// How near a dot the pointer must be to snap, in screen pixels (R-11).
pub const SNAP_PIXELS: f64 = 12.0;

/// The dotted path of names of an element from the top level: `card.box`. `None` when an element
/// on the way has no name.
fn named_path(scene: &Scene, id: &ElementId) -> Option<String> {
    let mut names = Vec::new();
    let mut current = scene.element(id);
    let mut cursor = *id;
    while let Some(element) = current {
        names.push(element.name()?.to_string());
        match scene.locate(&cursor) {
            Some((Some(parent), _)) => {
                cursor = *parent.id();
                current = Some(parent);
            }
            _ => break,
        }
    }
    names.reverse();
    Some(names.join("."))
}

/// How an expression names an element from the top level: `card.box`, or `ids.rect4` when an
/// element on the way has no name.
pub fn reference_path(scene: &Scene, id: &ElementId) -> String {
    named_path(scene, id).unwrap_or_else(|| format!("{}.{id}", fairyflow_core::ids::IDS))
}

/// How a console command names an element: `card.box`, or its ID, which the console accepts, when
/// an element on the way has no name.
pub fn console_path(scene: &Scene, id: &ElementId) -> String {
    named_path(scene, id).unwrap_or_else(|| id.to_string())
}

/// A point in console notation.
pub fn point_expression((x, y): (f64, f64)) -> String {
    let c = |v: f64| Coord::from_f64(v).unwrap_or(Coord::ZERO);
    format!("({}, {})", c(x), c(y))
}

/// Where one end of an arrow goes: a point on the slide.
#[derive(Debug, Clone, PartialEq)]
pub enum EndChoice {
    Point((f64, f64)),
}

impl EndChoice {
    pub fn expression(&self) -> String {
        match self {
            EndChoice::Point(p) => point_expression(*p),
        }
    }

    /// The placement of an end, given how to bring slide points into the arrow's parent.
    pub fn placement(&self, to_parent: impl Fn((f64, f64)) -> (f64, f64)) -> Option<Placement> {
        match self {
            EndChoice::Point(p) => {
                let (x, y) = to_parent(*p);
                Some(Placement::at(
                    Coord::from_f64(x).ok()?,
                    Coord::from_f64(y).ok()?,
                ))
            }
        }
    }
}

/// A new top-level arrow from `start` to `end`, with the style `style` (`None` for the
/// built-in `arrow` style).
pub fn new_arrow(
    settings: &Settings,
    style: Option<&str>,
    id: ElementId,
    start: &EndChoice,
    end: &EndChoice,
) -> Option<Element> {
    let same = |p| p;
    let Some(Placement::Absolute { x: ex, y: ey }) = end.placement(same) else {
        return None;
    };
    let start_placement = start.placement(same)?;
    // The look follows from the style: only the geometry is given here.
    let placeholder = Stroke::solid(fairyflow_core::model::UNKNOWN_COLOR, Coord::from_pixels(1));
    let kind = ElementKind::Path(Path::arrow(
        PathEnd::at(ex, ey),
        straight_body(),
        placeholder,
        Head::none(),
        Head::triangle(),
    ));
    Some(fairyflow_core::edit::new_element(
        settings,
        id,
        start_placement,
        kind,
        style,
    ))
}

/// The op moving one end of an arrow to the point `(x, y)` in its parent's coordinates.
pub fn set_end_op(
    scene: &SceneId,
    element: &Element,
    side: ArrowSide,
    (x, y): (Coord, Coord),
) -> Option<Op> {
    match side {
        ArrowSide::Start => Some(Op::SetPlacement {
            scene: scene.clone(),
            id: *element.id(),
            placement: Placement::at(x, y),
        }),
        ArrowSide::End => {
            let ElementKind::Path(arrow) = element.kind() else {
                return None;
            };
            let mut changed = arrow.clone();
            changed.set_end(Some(PathEnd::at(x, y)));
            Some(Op::SetElementKind {
                scene: scene.clone(),
                id: *element.id(),
                kind: ElementKind::Path(changed),
            })
        }
    }
}

/// `shape` with segment `segment` bent so its point at `t` moves by `delta`, both in the
/// shape's own frame: the two handles of the segment move together by `delta / (3t(1 - t))`,
/// which moves that point of the cubic by exactly `delta` (research R-06). Corner ends gain a
/// handle; a smooth node turns its other handle to stay opposite, keeping its length.
pub fn bend_segment(
    shape: &fairyflow_core::Shape,
    segment: usize,
    t: f64,
    delta: kurbo::Vec2,
) -> Option<fairyflow_core::Shape> {
    let nodes = shape.nodes();
    let count = nodes.len();
    let from = segment;
    let to = if segment + 1 < count {
        segment + 1
    } else if shape.is_closed() {
        0
    } else {
        return None;
    };
    let t = t.clamp(0.1, 0.9);
    let shift = delta / (3.0 * t * (1.0 - t));
    let coord = |v: f64| Coord::from_f64(v).ok();
    let vec_of = |h: Option<(Coord, Coord)>| {
        h.map_or(kurbo::Vec2::ZERO, |(x, y)| {
            kurbo::Vec2::new(x.to_f64(), y.to_f64())
        })
    };
    let handle_of = |v: kurbo::Vec2| -> Option<Option<(Coord, Coord)>> {
        let rounded = (coord(v.x)?, coord(v.y)?);
        Some((rounded != (Coord::ZERO, Coord::ZERO)).then_some(rounded))
    };
    // The other handle of a smooth node points away from the moved one, at its own length.
    let opposite =
        |moved: kurbo::Vec2, other: Option<(Coord, Coord)>| -> Option<Option<(Coord, Coord)>> {
            let length = vec_of(other).hypot();
            if other.is_none() || moved.hypot() < 1e-9 {
                return Some(other);
            }
            handle_of(-moved / moved.hypot() * length)
        };
    let mut changed = nodes.to_vec();
    let a = &nodes[from];
    let out = vec_of(a.out_handle()) + shift;
    let a_in = if a.is_smooth() {
        opposite(out, a.in_handle())?
    } else {
        a.in_handle()
    };
    changed[from] = fairyflow_core::Node::new((a.x(), a.y()), a_in, handle_of(out)?, a.is_smooth());
    let b = &changed[to].clone();
    let incoming = vec_of(b.in_handle()) + shift;
    let b_out = if b.is_smooth() {
        opposite(incoming, b.out_handle())?
    } else {
        b.out_handle()
    };
    changed[to] =
        fairyflow_core::Node::new((b.x(), b.y()), handle_of(incoming)?, b_out, b.is_smooth());
    Some(fairyflow_core::Shape::new(changed, shape.is_closed()))
}

/// The echo of a segment bend: the two handles it moved, in slide units.
pub fn bend_echo(
    id: &ElementId,
    shape: &fairyflow_core::Shape,
    segment: usize,
    to_slide: kurbo::Affine,
) -> String {
    let count = shape.nodes().len();
    let to = if segment + 1 < count { segment + 1 } else { 0 };
    let slide = |handle: Option<(Coord, Coord)>| match handle {
        None => "None".to_string(),
        Some((hx, hy)) => {
            let v = to_slide * kurbo::Point::new(hx.to_f64(), hy.to_f64())
                - to_slide * kurbo::Point::ORIGIN;
            point_expression((v.x, v.y))
        }
    };
    let nodes = shape.nodes();
    format!(
        "{id}.nodes[{segment}].out = {}\n{id}.nodes[{to}].in_ = {}",
        slide(nodes[segment].out_handle()),
        slide(nodes[to].in_handle())
    )
}

/// The overlay of a selected arrow: its handles, labels and targets.
pub fn overlay(scene: &Scene, resolved: &ResolvedScene, id: &ElementId) -> Option<OverlayArrow> {
    scene.element(id)?;
    let current = resolved.get(id)?;
    let ResolvedKind::Path {
        ends: Some(ends), ..
    } = &current.kind
    else {
        return None;
    };
    let start = current.transform.apply(ends.start.0, ends.start.1);
    let end = current.transform.apply(ends.end.0, ends.end.1);
    Some(OverlayArrow {
        start: [start.0, start.1],
        end: [end.0, end.1],
        // Feature 012: bending is the node tool's, so the select tool shows no middle handle.
        mid: None,
        labels: Vec::new(),
        targets: Vec::new(),
    })
}
