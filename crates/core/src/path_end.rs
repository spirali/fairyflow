//! Path ends and heads: where a pinned path ends, the marks at its ends, and the frame its
//! stored nodes are mapped from (feature 012, research R-02).

use crate::coord::Coord;
use crate::shape::Shape;
use kurbo::{Affine, ParamCurve, Point, Vec2};
use serde::{Deserialize, Serialize};

/// The length of the chord in the frame arrow bodies were stored in before feature 012, and
/// that the arrow tool still uses: the start is at `(0, 0)` and the end at `(CHORD, 0)`.
pub const CHORD: f64 = 1000.0;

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
    pub const ALL: [HeadStyle; 4] = [
        HeadStyle::None,
        HeadStyle::Triangle,
        HeadStyle::Chevron,
        HeadStyle::Dot,
    ];

    /// The style with this name, or the error naming the member (`start_head` or `end_head`).
    pub fn parse(member: &'static str, name: &str) -> Result<HeadStyle, crate::op::OpError> {
        HeadStyle::ALL
            .into_iter()
            .find(|style| style.name() == name)
            .ok_or_else(|| crate::op::OpError::InvalidValue {
                member,
                reason: "must be none, triangle, chevron or dot".to_string(),
            })
    }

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

/// Where a path with an end ends: a point in the path's parent's coordinates. A path whose end
/// follows something else binds `end` with an expression (feature 017).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "(Coord, Coord)", into = "(Coord, Coord)")]
pub struct PathEnd {
    pub x: Coord,
    pub y: Coord,
}

impl PathEnd {
    pub fn at(x: Coord, y: Coord) -> PathEnd {
        PathEnd { x, y }
    }
}

impl From<(Coord, Coord)> for PathEnd {
    fn from((x, y): (Coord, Coord)) -> PathEnd {
        PathEnd { x, y }
    }
}

impl From<PathEnd> for (Coord, Coord) {
    fn from(end: PathEnd) -> (Coord, Coord) {
        (end.x, end.y)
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
/// The frame a pinned path's stored `shape` is drawn in, for its resolved `chord` (start and end
/// on its parent): `stored_frame` from the shape's first and last nodes (feature 024).
pub fn frame_of(shape: &crate::shape::Shape, chord: ((f64, f64), (f64, f64))) -> Option<Affine> {
    let nodes = shape.nodes();
    let (first, last) = (nodes.first()?, nodes.last()?);
    stored_frame(
        (first.point(), last.point()),
        (
            Point::new(chord.0.0, chord.0.1),
            Point::new(chord.1.0, chord.1.1),
        ),
    )
}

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
    /// Where the end is, in the arrow's own coordinates.
    pub aim: Point,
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
    /// The length of the body cut off before `segments` begin, where the start head is.
    pub trimmed_start: f64,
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

/// The point a fraction `t` (0 to 1, clamped) of the way along `segments` by arc length, and
/// the unit direction of the curve there. `None` for a curve without length.
pub fn point_along(segments: &[kurbo::CubicBez], t: f64) -> Option<(Point, Vec2)> {
    use kurbo::ParamCurveDeriv;
    let lengths: Vec<f64> = segments.iter().map(arclen).collect();
    let total: f64 = lengths.iter().sum();
    if total <= 0.0 || !total.is_finite() {
        return None;
    }
    let mut left = t.clamp(0.0, 1.0) * total;
    for (segment, length) in segments.iter().zip(&lengths) {
        if left <= *length || std::ptr::eq(segment, segments.last()?) {
            let u = if *length <= 0.0 {
                0.0
            } else {
                kurbo::ParamCurveArclen::inv_arclen(
                    segment,
                    left.min(*length),
                    crate::shape::ACCURACY,
                )
            };
            let point = segment.eval(u);
            let mut direction = segment.deriv().eval(u).to_vec2();
            if direction.hypot() == 0.0 {
                // A cusp: the chord is a fair direction.
                direction = segment.p3 - segment.p0;
            }
            let length = direction.hypot();
            return (length > 0.0).then(|| (point, direction / length));
        }
        left -= length;
    }
    None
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

/// The point where the ray from `center` toward `from` leaves `outline`, moved `gap` back
/// toward `from`: where an arrow's end stops short of the thing it points at. `None` when `from`
/// is inside the outline or at the center.
pub fn clip_toward(outline: &Outline, center: Point, from: Point, gap: f64) -> Option<Point> {
    const REACH: f64 = 1e6;
    let direction = from - center;
    let length = direction.hypot();
    if length < 1e-9 || outline.contains(from) {
        return None;
    }
    let unit = direction / length;
    let ray = kurbo::PathSeg::Line(kurbo::Line::new(center, center + unit * REACH));
    let distance = outline
        .edges()
        .flat_map(|edge| ray.intersect_line(edge))
        .map(|hit| hit.segment_t * REACH)
        .fold(None, |best: Option<f64>, d| {
            Some(best.map_or(d, |b| b.max(d)))
        })?;
    Some(center + unit * (distance + gap))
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
    let from = first;
    let to = last;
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
        trimmed_start: total_length(&segments, from, body_from),
        segments: trimmed(&segments, body_from, body_to),
        heads,
        start: tip_start,
        end: tip_end,
        chord,
    }
}
