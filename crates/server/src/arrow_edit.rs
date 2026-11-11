//! Arrows on the canvas: candidate anchors for attaching ends, the console
//! expressions that echo them, and the ops that set an end.

use crate::protocol::{ArrowSide, ElementBounds, OverlayArrow, OverlayLabel};
use ff2_core::arrow::{Arrow, ArrowEnd, DEFAULT_GAP, Head, straight_body};
use ff2_core::eval::Bounds;
use ff2_core::{
    Anchor, Coord, Element, ElementId, ElementKind, Op, Part, Placement, Reference, Relative,
    ResolvedKind, ResolvedScene, Scene, SceneId, Stroke,
};

/// How far from the pointer elements offer anchor dots, in slide units (R-11).
pub const CANDIDATE_RANGE: f64 = 200.0;
/// How near a dot the pointer must be to attach, in screen pixels (R-11).
pub const SNAP_PIXELS: f64 = 12.0;

const BOX_ANCHORS: [Anchor; 9] = [
    Anchor::TopLeft,
    Anchor::Top,
    Anchor::TopRight,
    Anchor::Left,
    Anchor::Center,
    Anchor::Right,
    Anchor::BottomLeft,
    Anchor::Bottom,
    Anchor::BottomRight,
];

/// A place an arrow end can attach to, and where it is on the slide.
#[derive(Debug, Clone, PartialEq)]
pub struct AnchorTarget {
    pub reference: Reference,
    pub anchor: Anchor,
    pub point: (f64, f64),
}

fn distance_to_box(b: &Bounds, (x, y): (f64, f64)) -> f64 {
    let dx = (b.x - x).max(0.0).max(x - (b.x + b.w));
    let dy = (b.y - y).max(0.0).max(y - (b.y + b.h));
    dx.hypot(dy)
}

/// The anchors near `point` that an end of `arrow` may attach to: the nine
/// anchors of elements' boxes, arrows' ends, and the left, center and right
/// of tags.
pub fn candidates(
    scene: &Scene,
    resolved: &ResolvedScene,
    point: (f64, f64),
    arrow: Option<&ElementId>,
) -> Vec<AnchorTarget> {
    let mut found = Vec::new();
    for element in &resolved.elements {
        if !element.alive || element.kind.is_container() {
            continue;
        }
        if arrow.is_some_and(|a| scene.is_within(&element.id, a)) {
            continue;
        }
        if distance_to_box(&element.bounds, point) > CANDIDATE_RANGE {
            continue;
        }
        let reference = |part: Option<Part>| Reference::Element {
            id: element.id.clone(),
            part,
        };
        if let ResolvedKind::Arrow { start, end, .. } = &element.kind {
            for (anchor, p) in [(Anchor::Start, start), (Anchor::End, end)] {
                found.push(AnchorTarget {
                    reference: reference(None),
                    anchor,
                    point: element.transform.apply(p.0, p.1),
                });
            }
        } else {
            for anchor in BOX_ANCHORS {
                found.push(AnchorTarget {
                    reference: reference(None),
                    anchor,
                    point: element.bounds.anchor(anchor),
                });
            }
        }
        if let Some(metrics) = resolved.text_metrics.get(&element.id) {
            for tag in &metrics.tags {
                let part = Part::Tag(tag.name.clone());
                let Some(b) = resolved.part_bounds(&element.id, &part) else {
                    continue;
                };
                for anchor in [Anchor::Left, Anchor::Center, Anchor::Right] {
                    found.push(AnchorTarget {
                        reference: reference(Some(part.clone())),
                        anchor,
                        point: b.anchor(anchor),
                    });
                }
            }
        }
    }
    found
}

/// The candidate within `reach` of `point`, nearest first.
pub fn nearest(
    candidates: &[AnchorTarget],
    point: (f64, f64),
    reach: f64,
) -> Option<&AnchorTarget> {
    candidates
        .iter()
        .map(|c| ((c.point.0 - point.0).hypot(c.point.1 - point.1), c))
        .filter(|(d, _)| *d <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, c)| c)
}

/// The anchor as a console member: `right`, or `at(0.25, 1)` for a fraction.
pub fn anchor_member(anchor: Anchor) -> std::borrow::Cow<'static, str> {
    anchor_name(anchor)
}

fn anchor_name(anchor: Anchor) -> std::borrow::Cow<'static, str> {
    if let Anchor::Fraction(fx, fy) = anchor {
        return format!("at({}, {})", ratio(fx), ratio(fy)).into();
    }
    let name = match anchor {
        Anchor::Center => "center",
        Anchor::Left => "left",
        Anchor::Right => "right",
        Anchor::Top => "top",
        Anchor::Bottom => "bottom",
        Anchor::TopLeft => "top_left",
        Anchor::TopRight => "top_right",
        Anchor::BottomLeft => "bottom_left",
        Anchor::BottomRight => "bottom_right",
        Anchor::Baseline => "baseline",
        Anchor::Start => "start",
        Anchor::End => "end",
        Anchor::Fraction(..) => unreachable!("handled above"),
    };
    name.into()
}

fn ratio(value: ff2_core::Ratio) -> String {
    serde_json::to_string(&value).expect("a ratio always serializes")
}

fn number(value: Coord) -> String {
    value.to_string()
}

/// The console expression of a reference and anchor, such as
/// `code1.tag("ret").right`, plus an offset when it has one.
pub fn anchor_expression(reference: &Reference, anchor: Anchor, dx: Coord, dy: Coord) -> String {
    let base = reference_expression(reference);
    let offset = if dx == Coord::ZERO && dy == Coord::ZERO {
        String::new()
    } else {
        format!(" + ({}, {})", number(dx), number(dy))
    };
    format!("{base}.{}{offset}", anchor_name(anchor))
}

/// A reference as a console expression: `slide`, `box1`, `code1.tag("ret")`, `code1.line(3)`.
pub fn reference_expression(reference: &Reference) -> String {
    match reference {
        Reference::Slide => "slide".to_string(),
        Reference::Element { id, part: None } => id.to_string(),
        Reference::Element {
            id,
            part: Some(Part::Tag(tag)),
        } => format!("{id}.tag(\"{tag}\")"),
        Reference::Element {
            id,
            part: Some(Part::Lines(first, last)),
        } if first == last => format!("{id}.line({first})"),
        Reference::Element {
            id,
            part: Some(Part::Lines(first, last)),
        } => format!("{id}.lines({first}, {last})"),
    }
}

/// How a relation reads in the overlay label: `code1«ret».right + (10, 0)`.
pub fn label_text(relative: &Relative) -> String {
    let expression = anchor_expression(
        &relative.reference,
        relative.anchor,
        relative.dx,
        relative.dy,
    );
    let readable = match &relative.reference {
        Reference::Element {
            id,
            part: Some(Part::Tag(tag)),
        } => expression.replacen(&format!("{id}.tag(\"{tag}\")"), &format!("{id}«{tag}»"), 1),
        _ => expression,
    };
    format!("→ {readable}")
}

/// A point in console notation.
pub fn point_expression((x, y): (f64, f64)) -> String {
    let c = |v: f64| Coord::from_f64(v).unwrap_or(Coord::ZERO);
    format!("({}, {})", c(x), c(y))
}

/// Where one end of an arrow goes.
#[derive(Debug, Clone, PartialEq)]
pub enum EndChoice {
    /// A point on the slide.
    Point((f64, f64)),
    Attached(AnchorTarget),
}

impl EndChoice {
    pub fn expression(&self) -> String {
        match self {
            EndChoice::Point(p) => point_expression(*p),
            EndChoice::Attached(t) => {
                anchor_expression(&t.reference, t.anchor, Coord::ZERO, Coord::ZERO)
            }
        }
    }

    /// The placement of an end, given how to bring slide points into the
    /// arrow's parent.
    pub fn placement(
        &self,
        side: ArrowSide,
        to_parent: impl Fn((f64, f64)) -> (f64, f64),
    ) -> Option<Placement> {
        match self {
            EndChoice::Point(p) => {
                let (x, y) = to_parent(*p);
                Some(Placement::at(
                    Coord::from_f64(x).ok()?,
                    Coord::from_f64(y).ok()?,
                ))
            }
            EndChoice::Attached(t) => Some(Placement::Relative(Relative {
                own_anchor: match side {
                    ArrowSide::Start => Anchor::Start,
                    ArrowSide::End => Anchor::End,
                },
                reference: t.reference.clone(),
                anchor: t.anchor,
                dx: Coord::ZERO,
                dy: Coord::ZERO,
                held: None,
            })),
        }
    }
}

/// A new top-level arrow from `start` to `end`, styled by the defaults.
pub fn new_arrow(
    id: ElementId,
    start: &EndChoice,
    end: &EndChoice,
    stroke: Stroke,
) -> Option<Element> {
    let same = |p| p;
    let start_placement = start.placement(ArrowSide::Start, same)?;
    let end_placement = end.placement(ArrowSide::End, same)?;
    Some(Element::new(
        id,
        start_placement,
        ElementKind::Arrow(Arrow::new(
            ArrowEnd {
                placement: end_placement,
                gap: DEFAULT_GAP,
            },
            straight_body(),
            stroke,
            Head::none(),
            Head::triangle(),
        )),
    ))
}

/// The op changing one end of an arrow to `placement`.
pub fn set_end_op(
    scene: &SceneId,
    element: &Element,
    side: ArrowSide,
    placement: Placement,
) -> Option<Op> {
    match side {
        ArrowSide::Start => Some(Op::SetPlacement {
            scene: scene.clone(),
            id: element.id().clone(),
            placement,
        }),
        ArrowSide::End => {
            let ElementKind::Arrow(arrow) = element.kind() else {
                return None;
            };
            let mut changed = arrow.clone();
            changed.set_end(ArrowEnd {
                placement,
                gap: arrow.end().gap,
            });
            Some(Op::SetElementKind {
                scene: scene.clone(),
                id: element.id().clone(),
                kind: ElementKind::Arrow(changed),
            })
        }
    }
}

/// An end's relation, if it has one.
pub fn end_relation(element: &Element, side: ArrowSide) -> Option<&Relative> {
    let placement = match (side, element.kind()) {
        (ArrowSide::Start, _) => element.placement(),
        (ArrowSide::End, ElementKind::Arrow(arrow)) => &arrow.end().placement,
        _ => return None,
    };
    match placement {
        Placement::Relative(relative) => Some(relative),
        Placement::Absolute { .. } | Placement::Auto { .. } => None,
    }
}

fn target_bounds(resolved: &ResolvedScene, reference: &Reference) -> Option<ElementBounds> {
    let Reference::Element { id, part } = reference else {
        return None;
    };
    let b = match part {
        None => resolved.bounds_of(id)?,
        Some(part) => resolved.part_bounds(id, part)?,
    };
    Some(ElementBounds {
        id: id.to_string(),
        x: b.x,
        y: b.y,
        w: b.w,
        h: b.h,
    })
}

/// The transform from an arrow's chord frame to the slide, and its body.
pub fn body_frame(
    scene: &Scene,
    resolved: &ResolvedScene,
    id: &ElementId,
) -> Option<(kurbo::Affine, ff2_core::Shape)> {
    let element = scene.element(id)?;
    let current = resolved.get(id)?;
    let (ResolvedKind::Arrow { chord, .. }, ElementKind::Arrow(arrow)) =
        (&current.kind, element.kind())
    else {
        return None;
    };
    let frame = ff2_core::arrow::chord_frame(
        kurbo::Point::new(chord.0.0, chord.0.1),
        kurbo::Point::new(chord.1.0, chord.1.1),
    )?;
    let t = current.transform;
    let to_slide = kurbo::Affine::new([t.a, t.b, t.c, t.d, t.e, t.f]) * frame;
    // An animated body is where its track puts it now.
    let body = ff2_core::timeline::value_at(scene, element, ff2_core::Property::Shape, resolved.at)
        .as_shape()
        .map_or_else(|| arrow.body().clone(), |shape| (**shape).clone());
    Some((to_slide, body))
}

/// The middle of a two-node body on the slide: the handle that bends it.
pub fn bend_handle(scene: &Scene, resolved: &ResolvedScene, id: &ElementId) -> Option<(f64, f64)> {
    let (to_slide, body) = body_frame(scene, resolved, id)?;
    if body.nodes().len() != 2 {
        return None;
    }
    let segment = body.segments_mapped(|p| to_slide * p)[0];
    let mid = kurbo::ParamCurve::eval(&segment, 0.5);
    Some((mid.x, mid.y))
}

/// A two-node body bent so its middle moves by `delta` in the chord frame:
/// both end handles move together by 4/3 of it.
pub fn bent_body(body: &ff2_core::Shape, delta: kurbo::Vec2) -> Option<ff2_core::Shape> {
    let [first, last] = body.nodes() else {
        return None;
    };
    let shift = |handle: Option<(Coord, Coord)>| -> Option<Option<(Coord, Coord)>> {
        let (hx, hy) = handle.map_or((0.0, 0.0), |(x, y)| (x.to_f64(), y.to_f64()));
        let moved = (hx + delta.x / 0.75, hy + delta.y / 0.75);
        let rounded = (
            Coord::from_f64(moved.0).ok()?,
            Coord::from_f64(moved.1).ok()?,
        );
        Some((rounded != (Coord::ZERO, Coord::ZERO)).then_some(rounded))
    };
    let start = ff2_core::Node::new(
        (first.x(), first.y()),
        first.in_handle(),
        shift(first.out_handle())?,
        false,
    );
    let end = ff2_core::Node::new(
        (last.x(), last.y()),
        shift(last.in_handle())?,
        last.out_handle(),
        false,
    );
    Some(ff2_core::Shape::new(vec![start, end], false))
}

/// The overlay of a selected arrow: its handles, labels and targets.
pub fn overlay(scene: &Scene, resolved: &ResolvedScene, id: &ElementId) -> Option<OverlayArrow> {
    let element = scene.element(id)?;
    let current = resolved.get(id)?;
    let ResolvedKind::Arrow { start, end, .. } = &current.kind else {
        return None;
    };
    let start = current.transform.apply(start.0, start.1);
    let end = current.transform.apply(end.0, end.1);
    let mut labels = Vec::new();
    let mut targets = Vec::new();
    for (side, point) in [(ArrowSide::Start, start), (ArrowSide::End, end)] {
        if let Some(relative) = end_relation(element, side) {
            labels.push(OverlayLabel {
                end: side,
                text: label_text(relative),
                x: point.0,
                y: point.1,
            });
            targets.extend(target_bounds(resolved, &relative.reference));
        }
    }
    Some(OverlayArrow {
        start: [start.0, start.1],
        end: [end.0, end.1],
        mid: bend_handle(scene, resolved, id).map(|(x, y)| [x, y]),
        labels,
        targets,
    })
}
