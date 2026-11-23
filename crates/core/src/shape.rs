//! Bézier shapes: the nodes of a path or an arrow's body, and the geometry the
//! evaluator, hit testing and node editing need from them.

use crate::coord::Coord;
use crate::op::OpError;
use kurbo::{CubicBez, ParamCurve, ParamCurveExtrema, ParamCurveNearest, Point, Rect, Vec2};
use serde::{Deserialize, Serialize};

/// A cubic Bézier segment, as the evaluator resolves curves.
pub type CubicSegment = CubicBez;

/// How close a smooth node's handles must be to opposite, in degrees.
const SMOOTH_TOLERANCE_DEGREES: f64 = 0.5;
/// Handles shorter than this are not checked for direction.
const MIN_CHECKED_HANDLE: f64 = 1.0;
/// How precisely curves are measured, in slide units.
pub const ACCURACY: f64 = 1e-3;

fn is_false(value: &bool) -> bool {
    !*value
}

/// A point of a shape, with optional handles given as offsets from it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    pub(crate) x: Coord,
    pub(crate) y: Coord,
    #[serde(rename = "in", default, skip_serializing_if = "Option::is_none")]
    pub(crate) in_: Option<(Coord, Coord)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) out: Option<(Coord, Coord)>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub(crate) smooth: bool,
}

impl Node {
    /// A node with no handles.
    pub fn corner(x: Coord, y: Coord) -> Node {
        Node {
            x,
            y,
            in_: None,
            out: None,
            smooth: false,
        }
    }

    pub fn new(
        (x, y): (Coord, Coord),
        in_: Option<(Coord, Coord)>,
        out: Option<(Coord, Coord)>,
        smooth: bool,
    ) -> Node {
        Node {
            x,
            y,
            in_,
            out,
            smooth,
        }
    }

    pub fn x(&self) -> Coord {
        self.x
    }
    pub fn y(&self) -> Coord {
        self.y
    }
    pub fn in_handle(&self) -> Option<(Coord, Coord)> {
        self.in_
    }
    pub fn out_handle(&self) -> Option<(Coord, Coord)> {
        self.out
    }
    pub fn is_smooth(&self) -> bool {
        self.smooth
    }

    pub fn point(&self) -> Point {
        Point::new(self.x.to_f64(), self.y.to_f64())
    }

    fn handle_point(&self, handle: Option<(Coord, Coord)>) -> Point {
        let p = self.point();
        handle.map_or(p, |(dx, dy)| p + Vec2::new(dx.to_f64(), dy.to_f64()))
    }

    /// Whether a smooth node's handles point in opposite directions. Corner
    /// nodes always pass. Handles under one unit long are too short for their
    /// rounded direction to mean anything, so they pass too.
    fn handles_are_opposite(&self) -> bool {
        if !self.smooth {
            return true;
        }
        let (Some(a), Some(b)) = (self.in_, self.out) else {
            return true;
        };
        let a = Vec2::new(a.0.to_f64(), a.1.to_f64());
        let b = Vec2::new(b.0.to_f64(), b.1.to_f64());
        if a.hypot() < MIN_CHECKED_HANDLE || b.hypot() < MIN_CHECKED_HANDLE {
            return true;
        }
        let cos = (a.dot(b) / (a.hypot() * b.hypot())).clamp(-1.0, 1.0);
        let angle = cos.acos().to_degrees();
        (180.0 - angle).abs() <= SMOOTH_TOLERANCE_DEGREES
    }
}

/// The nodes of a path or an arrow body, and whether the last joins the first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shape {
    pub(crate) closed: bool,
    pub(crate) nodes: Vec<Node>,
}

fn coord(value: f64, fallback: Coord) -> Coord {
    Coord::from_f64(value).unwrap_or(fallback)
}

fn offset(from: Point, to: Point) -> Option<(Coord, Coord)> {
    let d = to - from;
    let rounded = (coord(d.x, Coord::ZERO), coord(d.y, Coord::ZERO));
    (rounded != (Coord::ZERO, Coord::ZERO)).then_some(rounded)
}

fn lerp_pair(a: (Coord, Coord), b: (Coord, Coord), u: f64) -> (Coord, Coord) {
    let l = |a: Coord, b: Coord| coord(a.to_f64() + (b.to_f64() - a.to_f64()) * u, a);
    (l(a.0, b.0), l(a.1, b.1))
}

/// The point on a shape nearest to another point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NearestPoint {
    pub segment: usize,
    pub t: f64,
    pub distance: f64,
}

impl Shape {
    /// The shape passed through `map`: positions fully, handles by its linear part. `None` when a
    /// coordinate leaves the range a shape can store (feature 024: one copy for node editing and
    /// the console).
    pub fn mapped(&self, map: kurbo::Affine) -> Option<Shape> {
        let origin = map * Point::ORIGIN;
        let c = |v: f64| Coord::from_f64(v).ok();
        let vector = |(x, y): (Coord, Coord)| {
            let v = map * Point::new(x.to_f64(), y.to_f64()) - origin;
            Some((c(v.x)?, c(v.y)?))
        };
        let nodes = self
            .nodes()
            .iter()
            .map(|n| {
                let p = map * n.point();
                let in_ = match n.in_handle() {
                    Some(h) => Some(vector(h)?),
                    None => None,
                };
                let out = match n.out_handle() {
                    Some(h) => Some(vector(h)?),
                    None => None,
                };
                Some(Node::new((c(p.x)?, c(p.y)?), in_, out, n.is_smooth()))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Shape::new(nodes, self.is_closed()))
    }

    pub fn new(nodes: Vec<Node>, closed: bool) -> Shape {
        Shape { closed, nodes }
    }

    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    pub fn validate(&self) -> Result<(), OpError> {
        if self.nodes.len() < 2 || !self.nodes.iter().all(Node::handles_are_opposite) {
            return Err(OpError::InvalidGeometry);
        }
        Ok(())
    }

    /// How many segments the shape has.
    pub fn segment_count(&self) -> usize {
        match self.nodes.len() {
            0 | 1 => 0,
            n if self.closed => n,
            n => n - 1,
        }
    }

    /// The segments as cubic Béziers, in the shape's own coordinates.
    pub fn segments(&self) -> Vec<CubicBez> {
        self.segments_mapped(|p| p)
    }

    /// The segments with every point passed through `map`.
    pub fn segments_mapped(&self, map: impl Fn(Point) -> Point) -> Vec<CubicBez> {
        let n = self.nodes.len();
        (0..self.segment_count())
            .map(|i| {
                let (a, b) = (&self.nodes[i], &self.nodes[(i + 1) % n]);
                CubicBez::new(
                    map(a.point()),
                    map(a.handle_point(a.out)),
                    map(b.handle_point(b.in_)),
                    map(b.point()),
                )
            })
            .collect()
    }

    /// The tight box around the curve, in the shape's own coordinates.
    pub fn bounds(&self) -> Rect {
        bounds_of(&self.segments())
    }

    /// The point of the curve nearest to `point`.
    pub fn nearest(&self, point: Point) -> Option<NearestPoint> {
        nearest_on(&self.segments(), point)
    }

    /// Adds a node at parameter `t` of `segment`, keeping the curve's shape.
    pub fn subdivide(&self, segment: usize, t: f64) -> Result<Shape, OpError> {
        if segment >= self.segment_count() || !(0.0..=1.0).contains(&t) {
            return Err(OpError::IndexOutOfRange);
        }
        let n = self.nodes.len();
        let next = (segment + 1) % n;
        let curve = self.segments()[segment];
        let mut nodes = self.nodes.clone();
        let (a, b) = (&self.nodes[segment], &self.nodes[next]);
        let at = curve.eval(t);
        let added = if a.out.is_none() && b.in_.is_none() {
            // A straight segment stays straight with a plain node on it.
            Node::corner(coord(at.x, a.x), coord(at.y, a.y))
        } else {
            let left = curve.subsegment(0.0..t);
            let right = curve.subsegment(t..1.0);
            nodes[segment].out = offset(left.p0, left.p1);
            nodes[next].in_ = offset(right.p3, right.p2);
            let mut added = Node {
                x: coord(at.x, a.x),
                y: coord(at.y, a.y),
                in_: offset(left.p3, left.p2),
                out: offset(right.p0, right.p1),
                smooth: true,
            };
            // Rounding can tilt short handles; such a node becomes a corner.
            added.smooth = added.handles_are_opposite();
            added
        };
        nodes.insert(segment + 1, added);
        Ok(Shape {
            closed: self.closed,
            nodes,
        })
    }

    /// Removes node `index`; its neighbours keep their handles.
    pub fn delete_node(&self, index: usize) -> Result<Shape, OpError> {
        if index >= self.nodes.len() {
            return Err(OpError::IndexOutOfRange);
        }
        if self.nodes.len() <= 2 {
            return Err(OpError::InvalidGeometry);
        }
        let mut nodes = self.nodes.clone();
        nodes.remove(index);
        Ok(Shape {
            closed: self.closed,
            nodes,
        })
    }

    /// The shape a fraction `u` of the way from `self` to `other`, node by
    /// node. Shapes with different node counts do not blend: `self` holds.
    pub fn blend(&self, other: &Shape, u: f64) -> Shape {
        if self.nodes.len() != other.nodes.len() {
            return self.clone();
        }
        let zero = (Coord::ZERO, Coord::ZERO);
        let handle = |a: Option<(Coord, Coord)>, b: Option<(Coord, Coord)>| match (a, b) {
            (None, None) => None,
            _ => Some(lerp_pair(a.unwrap_or(zero), b.unwrap_or(zero), u)),
        };
        let nodes = self
            .nodes
            .iter()
            .zip(&other.nodes)
            .map(|(a, b)| {
                let (x, y) = lerp_pair((a.x, a.y), (b.x, b.y), u);
                Node {
                    x,
                    y,
                    in_: handle(a.in_, b.in_),
                    out: handle(a.out, b.out),
                    smooth: a.smooth,
                }
            })
            .collect();
        Shape {
            closed: self.closed,
            nodes,
        }
    }

    /// The same shape with every node and handle moved by `(dx, dy)` per node.
    pub fn moved_by(&self, deltas: &[(f64, f64)]) -> Shape {
        let nodes = self
            .nodes
            .iter()
            .zip(deltas.iter().chain(std::iter::repeat(&(0.0, 0.0))))
            .map(|(node, (dx, dy))| Node {
                x: coord(node.x.to_f64() + dx, node.x),
                y: coord(node.y.to_f64() + dy, node.y),
                ..node.clone()
            })
            .collect();
        Shape {
            closed: self.closed,
            nodes,
        }
    }
}

/// The tight box around some segments.
pub fn bounds_of(segments: &[CubicBez]) -> Rect {
    segments
        .iter()
        .map(ParamCurveExtrema::bounding_box)
        .reduce(|a, b| a.union(b))
        .unwrap_or(Rect::ZERO)
}

/// The point of some segments nearest to `point`.
pub fn nearest_on(segments: &[CubicBez], point: Point) -> Option<NearestPoint> {
    segments
        .iter()
        .enumerate()
        .map(|(segment, curve)| {
            let found = curve.nearest(point, ACCURACY);
            NearestPoint {
                segment,
                t: found.t,
                distance: found.distance_sq.sqrt(),
            }
        })
        .min_by(|a, b| a.distance.total_cmp(&b.distance))
}

/// The winding number of a closed outline made of `segments` around `point`.
pub fn winding_of(segments: &[CubicBez], point: Point) -> i32 {
    let mut path = kurbo::BezPath::new();
    if let Some(first) = segments.first() {
        path.move_to(first.p0);
        for s in segments {
            path.curve_to(s.p1, s.p2, s.p3);
        }
        path.close_path();
    }
    kurbo::Shape::winding(&path, point)
}

/// A circle as four cubic arcs.
pub fn circle_segments((cx, cy): (f64, f64), r: f64) -> Vec<CubicBez> {
    let k = 0.552_284_749_830_793_4 * r;
    let p = |x: f64, y: f64| Point::new(cx + x, cy + y);
    vec![
        CubicBez::new(p(r, 0.0), p(r, k), p(k, r), p(0.0, r)),
        CubicBez::new(p(0.0, r), p(-k, r), p(-r, k), p(-r, 0.0)),
        CubicBez::new(p(-r, 0.0), p(-r, -k), p(-k, -r), p(0.0, -r)),
        CubicBez::new(p(0.0, -r), p(k, -r), p(r, -k), p(r, 0.0)),
    ]
}
