//! Path ends and heads: where a pinned path ends, the marks at its ends, and the frame its
//! stored nodes are mapped from (feature 012, research R-02).

use crate::coord::Coord;
use crate::model::{Anchor, Placement};
use crate::op::OpError;
use crate::shape::Shape;
use kurbo::{Affine, ParamCurve, Point, Vec2};
use serde::{Deserialize, Serialize};

/// The length of the chord in the frame arrow bodies were stored in before feature 012, and
/// that the arrow tool still uses: the start is at `(0, 0)` and the end at `(CHORD, 0)`.
pub const CHORD: f64 = 1000.0;

/// How far a center-attached end stops short of its target, by default.
pub const DEFAULT_GAP: Coord = Coord::from_pixels(8);

/// The length of a head, by default.
pub const DEFAULT_HEAD_SIZE: Coord = Coord::from_pixels(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeadStyle {
    None,
    Triangle,
    Chevron,
    Dot,
}

impl HeadStyle {
    pub fn name(self) -> &'static str {
        match self {
            HeadStyle::None => "none",
            HeadStyle::Triangle => "triangle",
            HeadStyle::Chevron => "chevron",
            HeadStyle::Dot => "dot",
        }
    }
}

/// The mark at one end of an open path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Head {
    pub style: HeadStyle,
    pub size: Coord,
}

impl Default for Head {
    fn default() -> Head {
        Head::none()
    }
}

impl Head {
    /// Whether the head is drawn at all.
    pub fn is_shown(&self) -> bool {
        self.style != HeadStyle::None
    }

    /// No head with the default size, which files leave out.
    pub fn is_default(&self) -> bool {
        *self == Head::none()
    }

    pub fn none() -> Head {
        Head {
            style: HeadStyle::None,
            size: DEFAULT_HEAD_SIZE,
        }
    }

    pub fn triangle() -> Head {
        Head {
            style: HeadStyle::Triangle,
            size: DEFAULT_HEAD_SIZE,
        }
    }
}

pub(crate) fn default_gap() -> Coord {
    DEFAULT_GAP
}

pub(crate) fn is_default_gap(gap: &Coord) -> bool {
    *gap == DEFAULT_GAP
}

/// Where a pinned path ends: a fixed point in its parent's coordinates
/// (`Placement::Absolute`) or an attachment (`Placement::Relative` with own anchor `end`), and
/// how far it stops short of a target it is attached to at its center.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathEnd {
    #[serde(flatten)]
    pub placement: Placement,
    #[serde(default = "default_gap", skip_serializing_if = "is_default_gap")]
    pub gap: Coord,
}

impl PathEnd {
    pub fn at(x: Coord, y: Coord) -> PathEnd {
        PathEnd {
            placement: Placement::at(x, y),
            gap: DEFAULT_GAP,
        }
    }

    pub fn is_attached(&self) -> bool {
        matches!(self.placement, Placement::Relative(_))
    }

    pub(crate) fn validate(&self) -> Result<(), OpError> {
        if self.gap < Coord::ZERO {
            return Err(OpError::InvalidGeometry);
        }
        match &self.placement {
            Placement::Absolute { .. } => Ok(()),
            Placement::Auto { .. } => Err(OpError::InvalidRelation(
                "a path's end needs a position".to_string(),
            )),
            Placement::Relative(relative) => {
                if relative.own_anchor != Anchor::End {
                    return Err(OpError::InvalidRelation(
                        "a path's end relation must place its end".to_string(),
                    ));
                }
                relative.validate()
            }
        }
    }
}

/// A body with no bend: the start and end of the chord.
pub fn straight_body() -> Shape {
    let end = Coord::from_f64(CHORD).unwrap_or(Coord::ZERO);
    Shape::new(
        vec![
            crate::shape::Node::corner(Coord::ZERO, Coord::ZERO),
            crate::shape::Node::corner(end, Coord::ZERO),
        ],
        false,
    )
}

/// The transform from the chord frame onto the chord from `start` to `end`:
/// a translation, rotation and uniform scale. `None` when the ends coincide.
pub fn chord_frame(start: Point, end: Point) -> Option<Affine> {
    let d: Vec2 = end - start;
    let length = d.hypot();
    if length < 1e-9 {
        return None;
    }
    let scale = length / CHORD;
    let angle = d.y.atan2(d.x);
    Some(Affine::translate(start.to_vec2()) * Affine::rotate(angle) * Affine::scale(scale))
}

/// The similarity transform (translate, rotate, uniform scale) taking the stored first node
/// `from.0` onto `to.0` and the stored last node `from.1` onto `to.1` (research R-02). Bodies
/// stored in the chord frame use `chord_frame` exactly, so old arrows draw as before. `None`
/// when either pair of points coincides.
pub fn stored_frame(from: (Point, Point), to: (Point, Point)) -> Option<Affine> {
    let chord_end = Point::new(CHORD, 0.0);
    if from.0 == Point::ZERO && from.1 == chord_end {
        return chord_frame(to.0, to.1);
    }
    if from == to {
        return Some(Affine::IDENTITY);
    }
    let stored: Vec2 = from.1 - from.0;
    let stored_length = stored.hypot();
    let target: Vec2 = to.1 - to.0;
    let length = target.hypot();
    if stored_length < 1e-9 || length < 1e-9 {
        return None;
    }
    let angle = target.y.atan2(target.x) - stored.y.atan2(stored.x);
    Some(
        Affine::translate(to.0.to_vec2())
            * Affine::rotate(angle)
            * Affine::scale(length / stored_length)
            * Affine::translate(-from.0.to_vec2()),
    )
}

/// A head as drawn: in the path's own coordinates.
#[derive(Debug, Clone, PartialEq)]
pub enum HeadShape {
    /// A closed polygon, filled or stroked with the arrow's stroke.
    Polygon {
        points: Vec<(f64, f64)>,
        filled: bool,
    },
    /// An open polyline stroked with the arrow's stroke.
    Polyline {
        points: Vec<(f64, f64)>,
    },
    Circle {
        center: (f64, f64),
        radius: f64,
    },
}

/// How many sides an ellipse's outline gets when clipping against it.
const ELLIPSE_SIDES: usize = 64;
/// Heads together may take at most this share of the body.
const HEADS_SHARE: f64 = 0.9;
/// A triangle head's width as a share of its length.
const TRIANGLE_WIDTH: f64 = 0.7;

/// The outline an end is clipped at, as a closed polygon in the arrow's own
/// coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    pub polygon: Vec<Point>,
}

impl Outline {
    /// A box, or the ellipse inside it, passed through `to_local`.
    pub fn of_box(x: f64, y: f64, w: f64, h: f64, ellipse: bool, to_local: Affine) -> Outline {
        let polygon = if ellipse {
            let (cx, cy, rx, ry) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
            (0..ELLIPSE_SIDES)
                .map(|i| {
                    let a = std::f64::consts::TAU * i as f64 / ELLIPSE_SIDES as f64;
                    to_local * Point::new(cx + rx * a.cos(), cy + ry * a.sin())
                })
                .collect()
        } else {
            [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
                .into_iter()
                .map(|(px, py)| to_local * Point::new(px, py))
                .collect()
        };
        Outline { polygon }
    }

    fn edges(&self) -> impl Iterator<Item = kurbo::Line> + '_ {
        let n = self.polygon.len();
        (0..n).map(move |i| kurbo::Line::new(self.polygon[i], self.polygon[(i + 1) % n]))
    }

    pub fn contains(&self, point: Point) -> bool {
        let mut path = kurbo::BezPath::new();
        for (i, p) in self.polygon.iter().enumerate() {
            if i == 0 {
                path.move_to(*p);
            } else {
                path.line_to(*p);
            }
        }
        path.close_path();
        kurbo::Shape::winding(&path, point) != 0
    }
}

/// One end of an arrow, as the evaluator found it.
#[derive(Debug, Clone, PartialEq)]
pub struct EndInput {
    /// The anchor plus offset, in the arrow's own coordinates.
    pub aim: Point,
    /// Set when the end is attached at a target's center (FR-012a).
    pub outline: Option<Outline>,
    pub gap: f64,
    pub head: Head,
}

/// An arrow resolved in its own coordinates.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ArrowGeometry {
    pub segments: Vec<kurbo::CubicBez>,
    pub heads: Vec<HeadShape>,
    /// The ends after clipping and gaps, before heads.
    pub start: Point,
    pub end: Point,
    /// The aim points the body's chord frame runs between.
    pub chord: (Point, Point),
}

impl ArrowGeometry {
    /// The box around the body and heads.
    pub fn bounds(&self) -> kurbo::Rect {
        let mut rect: Option<kurbo::Rect> = None;
        let mut add = |r: kurbo::Rect| rect = Some(rect.map_or(r, |a| a.union(r)));
        if !self.segments.is_empty() {
            add(crate::shape::bounds_of(&self.segments));
        }
        for head in &self.heads {
            match head {
                HeadShape::Polygon { points, .. } | HeadShape::Polyline { points } => {
                    for (x, y) in points {
                        add(kurbo::Rect::from_points((*x, *y), (*x, *y)));
                    }
                }
                HeadShape::Circle { center, radius } => add(kurbo::Rect::new(
                    center.0 - radius,
                    center.1 - radius,
                    center.0 + radius,
                    center.1 + radius,
                )),
            }
        }
        rect.unwrap_or_else(|| kurbo::Rect::from_points(self.start, self.start))
    }
}

/// A place on a list of segments: a segment index and a parameter in it.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
struct At {
    segment: usize,
    t: f64,
}

fn arclen(segment: &kurbo::CubicBez) -> f64 {
    kurbo::ParamCurveArclen::arclen(segment, crate::shape::ACCURACY)
}

fn total_length(segments: &[kurbo::CubicBez], from: At, to: At) -> f64 {
    if to <= from {
        return 0.0;
    }
    (from.segment..=to.segment)
        .map(|i| {
            let t0 = if i == from.segment { from.t } else { 0.0 };
            let t1 = if i == to.segment { to.t } else { 1.0 };
            if t1 <= t0 {
                0.0
            } else {
                arclen(&segments[i].subsegment(t0..t1))
            }
        })
        .sum()
}

/// The place `distance` along the curve from `from`, forwards or backwards,
/// clamped to the curve's ends.
fn walk(segments: &[kurbo::CubicBez], from: At, distance: f64, forwards: bool) -> At {
    let mut left = distance;
    let mut at = from;
    loop {
        let curve = &segments[at.segment];
        let piece = if forwards {
            curve.subsegment(at.t..1.0)
        } else {
            curve.subsegment(0.0..at.t)
        };
        let length = arclen(&piece);
        if left <= length {
            // Distances along a piece are measured from its start, which is
            // the far end when walking backwards.
            let along = if forwards { left } else { length - left };
            let u =
                kurbo::ParamCurveArclen::inv_arclen(&piece, along.max(0.0), crate::shape::ACCURACY);
            let t = if forwards {
                at.t + (1.0 - at.t) * u
            } else {
                at.t * u
            };
            return At {
                segment: at.segment,
                t,
            };
        }
        left -= length;
        if forwards {
            if at.segment + 1 >= segments.len() {
                return At {
                    segment: at.segment,
                    t: 1.0,
                };
            }
            at = At {
                segment: at.segment + 1,
                t: 0.0,
            };
        } else {
            if at.segment == 0 {
                return At { segment: 0, t: 0.0 };
            }
            at = At {
                segment: at.segment - 1,
                t: 1.0,
            };
        }
    }
}

fn point_at(segments: &[kurbo::CubicBez], at: At) -> Point {
    segments[at.segment].eval(at.t)
}

/// The curve between two places.
fn trimmed(segments: &[kurbo::CubicBez], from: At, to: At) -> Vec<kurbo::CubicBez> {
    if to <= from {
        return Vec::new();
    }
    (from.segment..=to.segment)
        .filter_map(|i| {
            let t0 = if i == from.segment { from.t } else { 0.0 };
            let t1 = if i == to.segment { to.t } else { 1.0 };
            (t1 > t0).then(|| segments[i].subsegment(t0..t1))
        })
        .collect()
}

/// Where the curve crosses an outline: the crossing nearest the other end.
fn crossing(segments: &[kurbo::CubicBez], outline: &Outline, last: bool) -> Option<At> {
    let mut found: Vec<At> = Vec::new();
    for (i, segment) in segments.iter().enumerate() {
        let seg = kurbo::PathSeg::Cubic(*segment);
        for edge in outline.edges() {
            for hit in seg.intersect_line(edge) {
                found.push(At {
                    segment: i,
                    t: hit.segment_t,
                });
            }
        }
    }
    let pick = |a: &At, b: &At| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal);
    if last {
        found.into_iter().max_by(pick)
    } else {
        found.into_iter().min_by(pick)
    }
}

fn head_shape(head: Head, tip: Point, base: Point, size: f64) -> Option<HeadShape> {
    let dir = tip - base;
    let length = dir.hypot();
    if length < 1e-9 {
        return None;
    }
    let unit = dir / length;
    let normal = kurbo::Vec2::new(-unit.y, unit.x);
    let half = size * TRIANGLE_WIDTH / 2.0;
    let pair = |p: Point| (p.x, p.y);
    match head.style {
        HeadStyle::None => None,
        HeadStyle::Triangle => Some(HeadShape::Polygon {
            points: vec![
                pair(tip),
                pair(base + normal * half),
                pair(base - normal * half),
            ],
            filled: true,
        }),
        HeadStyle::Chevron => {
            // The chevron's arms reach back the full size from its tip.
            let back = tip - unit * size;
            Some(HeadShape::Polyline {
                points: vec![
                    pair(back + normal * half),
                    pair(tip),
                    pair(back - normal * half),
                ],
            })
        }
        HeadStyle::Dot => Some(HeadShape::Circle {
            center: pair(tip - unit * (size / 2.0)),
            radius: size / 2.0,
        }),
    }
}

/// How far the body stops short of the tip for a head of this length.
fn inset(head: Head, size: f64, stroke_width: f64) -> f64 {
    match head.style {
        HeadStyle::None => 0.0,
        HeadStyle::Triangle => size,
        HeadStyle::Chevron => stroke_width / 2.0,
        HeadStyle::Dot => size / 2.0,
    }
}

/// Resolves an open path with heads or a pinned end: maps its body by `stored_frame`, clips ends attached
/// at a center, applies gaps, and adds heads (research R-05, R-07, R-08).
pub fn geometry(
    body: &Shape,
    start: &EndInput,
    end: &EndInput,
    stroke_width: f64,
) -> ArrowGeometry {
    let nodes = body.nodes();
    let stored = (
        Point::new(nodes[0].x().to_f64(), nodes[0].y().to_f64()),
        Point::new(
            nodes[nodes.len() - 1].x().to_f64(),
            nodes[nodes.len() - 1].y().to_f64(),
        ),
    );
    let Some(frame) = stored_frame(stored, (start.aim, end.aim)) else {
        return ArrowGeometry {
            start: start.aim,
            end: end.aim,
            chord: (start.aim, end.aim),
            ..ArrowGeometry::default()
        };
    };
    let chord = (start.aim, end.aim);
    let segments = body.segments_mapped(|p| frame * p);
    if segments.is_empty() {
        return ArrowGeometry {
            chord,
            ..ArrowGeometry::default()
        };
    }
    let first = At { segment: 0, t: 0.0 };
    let last = At {
        segment: segments.len() - 1,
        t: 1.0,
    };
    // Clipping: a center-attached end starts where the body leaves its target.
    let mut from = first;
    if let Some(outline) = &start.outline
        && !outline.contains(end.aim)
        && let Some(at) = crossing(&segments, outline, true)
    {
        from = walk(&segments, at, start.gap, true);
    }
    let mut to = last;
    if let Some(outline) = &end.outline
        && !outline.contains(start.aim)
        && let Some(at) = crossing(&segments, outline, false)
    {
        to = walk(&segments, at, end.gap, false);
    }
    if to <= from {
        let point = point_at(&segments, from);
        return ArrowGeometry {
            start: point,
            end: point,
            chord,
            ..ArrowGeometry::default()
        };
    }
    let (tip_start, tip_end) = (point_at(&segments, from), point_at(&segments, to));
    // Heads share the body, shrinking together when it is too short.
    let length = total_length(&segments, from, to);
    let size = |head: Head| match head.style {
        HeadStyle::None => 0.0,
        _ => head.size.to_f64(),
    };
    let (mut s, mut e) = (size(start.head), size(end.head));
    if s + e > HEADS_SHARE * length && s + e > 0.0 {
        let scale = HEADS_SHARE * length / (s + e);
        s *= scale;
        e *= scale;
    }
    let base_start = walk(&segments, from, s, true);
    let base_end = walk(&segments, to, e, false);
    let mut heads = Vec::new();
    heads.extend(head_shape(
        start.head,
        tip_start,
        point_at(&segments, base_start),
        s,
    ));
    heads.extend(head_shape(
        end.head,
        tip_end,
        point_at(&segments, base_end),
        e,
    ));
    let body_from = walk(&segments, from, inset(start.head, s, stroke_width), true);
    let body_to = walk(&segments, to, inset(end.head, e, stroke_width), false);
    ArrowGeometry {
        segments: trimmed(&segments, body_from, body_to),
        heads,
        start: tip_start,
        end: tip_end,
        chord,
    }
}
