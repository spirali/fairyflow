use fairyflow_core::{Coord, Node, OpError, Shape};
use kurbo::ParamCurve;

use proptest::prelude::*;

fn c(v: f64) -> Coord {
    Coord::from_f64(v).unwrap()
}

fn node(x: f64, y: f64) -> Node {
    Node::corner(c(x), c(y))
}

fn smooth(x: f64, y: f64, h: (f64, f64)) -> Node {
    Node::new(
        (c(x), c(y)),
        Some((c(-h.0), c(-h.1))),
        Some((c(h.0), c(h.1))),
        true,
    )
}

fn sample(shape: &Shape, steps: usize) -> Vec<kurbo::Point> {
    shape
        .segments()
        .iter()
        .flat_map(|s| (0..=steps).map(move |i| s.eval(i as f64 / steps as f64)))
        .collect()
}

/// The distance from a point to a curve. The nearest-point search runs on
/// small pieces of each segment, because on a whole segment with a tight loop
/// it can stop at a local minimum, which would wrongly blame the subdivision.
fn distance_to(shape: &Shape, p: kurbo::Point) -> f64 {
    use kurbo::ParamCurveNearest;
    const PIECES: usize = 64;
    shape
        .segments()
        .iter()
        .flat_map(|s| {
            (0..PIECES).map(move |k| {
                let piece = s.subsegment(k as f64 / PIECES as f64..(k + 1) as f64 / PIECES as f64);
                piece.nearest(p, 1e-6).distance_sq.sqrt()
            })
        })
        .fold(f64::INFINITY, f64::min)
}

/// The largest distance from any sampled point of `a` to the curve of `b`.
fn deviation(a: &Shape, b: &Shape) -> f64 {
    sample(a, 40)
        .into_iter()
        .map(|p| distance_to(b, p))
        .fold(0.0, f64::max)
}

#[test]
fn needs_two_nodes() {
    assert_eq!(
        Shape::new(vec![node(0.0, 0.0)], false).validate(),
        Err(OpError::InvalidGeometry)
    );
    assert!(
        Shape::new(vec![node(0.0, 0.0), node(10.0, 0.0)], false)
            .validate()
            .is_ok()
    );
}

#[test]
fn smooth_handles_must_be_opposite() {
    let bent = Node::new(
        (c(0.0), c(0.0)),
        Some((c(-10.0), c(0.0))),
        Some((c(10.0), c(5.0))),
        true,
    );
    let shape = Shape::new(vec![bent.clone(), node(50.0, 0.0)], false);
    assert_eq!(shape.validate(), Err(OpError::InvalidGeometry));
    // The same handles on a corner node are fine.
    let corner = Node::new((c(0.0), c(0.0)), bent.in_handle(), bent.out_handle(), false);
    assert!(
        Shape::new(vec![corner, node(50.0, 0.0)], false)
            .validate()
            .is_ok()
    );
    // Different lengths are fine on a smooth node.
    let long = Node::new(
        (c(0.0), c(0.0)),
        Some((c(-30.0), c(0.0))),
        Some((c(10.0), c(0.0))),
        true,
    );
    assert!(
        Shape::new(vec![long, node(50.0, 0.0)], false)
            .validate()
            .is_ok()
    );
}

#[test]
fn closed_shapes_have_a_closing_segment() {
    let open = Shape::new(
        vec![node(0.0, 0.0), node(10.0, 0.0), node(10.0, 10.0)],
        false,
    );
    let closed = Shape::new(open.nodes().to_vec(), true);
    assert_eq!(open.segment_count(), 2);
    assert_eq!(closed.segment_count(), 3);
}

#[test]
fn bounds_are_tight_around_curves() {
    // A curve bulging up to y = -75 at its middle (handles reach -100).
    let shape = Shape::new(
        vec![
            Node::new((c(0.0), c(0.0)), None, Some((c(0.0), c(-100.0))), false),
            Node::new((c(100.0), c(0.0)), Some((c(0.0), c(-100.0))), None, false),
        ],
        false,
    );
    let b = shape.bounds();
    assert!((b.y0 + 75.0).abs() < 1e-6, "{b:?}");
    assert!((b.x0 - 0.0).abs() < 1e-6 && (b.x1 - 100.0).abs() < 1e-6);
}

#[test]
fn subdividing_a_straight_segment_adds_a_plain_node() {
    let shape = Shape::new(vec![node(0.0, 0.0), node(100.0, 0.0)], false);
    let split = shape.subdivide(0, 0.5).unwrap();
    assert_eq!(split.nodes().len(), 3);
    assert_eq!(split.nodes()[1], node(50.0, 0.0));
}

#[test]
fn subdividing_out_of_range_is_refused() {
    let shape = Shape::new(vec![node(0.0, 0.0), node(100.0, 0.0)], false);
    assert_eq!(shape.subdivide(1, 0.5), Err(OpError::IndexOutOfRange));
    assert_eq!(shape.subdivide(0, 1.5), Err(OpError::IndexOutOfRange));
}

#[test]
fn deleting_keeps_neighbours_and_two_nodes() {
    let shape = Shape::new(
        vec![
            node(0.0, 0.0),
            smooth(50.0, 20.0, (10.0, 0.0)),
            node(100.0, 0.0),
        ],
        false,
    );
    for i in 0..3 {
        let left = shape.delete_node(i).unwrap();
        assert_eq!(left.nodes().len(), 2);
        assert!(left.validate().is_ok());
    }
    let first = shape.delete_node(0).unwrap();
    assert_eq!(first.nodes()[0], shape.nodes()[1]);
    let two = Shape::new(vec![node(0.0, 0.0), node(1.0, 1.0)], false);
    assert_eq!(two.delete_node(0), Err(OpError::InvalidGeometry));
    assert_eq!(shape.delete_node(3), Err(OpError::IndexOutOfRange));
}

#[test]
fn blending_moves_nodes_and_handles_together() {
    let a = Shape::new(vec![node(0.0, 0.0), node(100.0, 0.0)], false);
    let b = Shape::new(
        vec![
            Node::new((c(0.0), c(100.0)), None, Some((c(0.0), c(40.0))), false),
            node(200.0, 0.0),
        ],
        false,
    );
    let mid = a.blend(&b, 0.5);
    assert_eq!(mid.nodes()[0].y(), c(50.0));
    assert_eq!(mid.nodes()[0].out_handle(), Some((c(0.0), c(20.0))));
    assert_eq!(mid.nodes()[1].x(), c(150.0));
    assert_eq!(mid.nodes()[1].in_handle(), None);
    // Different node counts do not blend.
    let three = a.subdivide(0, 0.5).unwrap();
    assert_eq!(a.blend(&three, 0.5), a);
}

fn arb_shape() -> impl Strategy<Value = Shape> {
    let point = (-500i32..500, -500i32..500);
    let handle = proptest::option::of((-300i32..300, -300i32..300));
    let raw = (point, handle.clone(), handle);
    (prop::collection::vec(raw, 2..6), any::<bool>()).prop_map(|(nodes, closed)| {
        let nodes = nodes
            .into_iter()
            .map(|((x, y), i, o)| {
                let h = |v: Option<(i32, i32)>| {
                    v.map(|(a, b)| (Coord::from_pixels(a), Coord::from_pixels(b)))
                };
                Node::new(
                    (Coord::from_pixels(x), Coord::from_pixels(y)),
                    h(i),
                    h(o),
                    false,
                )
            })
            .collect();
        Shape::new(nodes, closed)
    })
}

proptest! {
    #[test]
    fn blending_a_shape_with_itself_changes_nothing(shape in arb_shape(), u in 0.0f64..1.0) {
        prop_assert_eq!(shape.blend(&shape, u), shape);
    }

    #[test]
    fn subdividing_keeps_the_curve(shape in arb_shape(), pick in 0usize..8, t in 0.05f64..0.95) {
        let segment = pick % shape.segment_count();
        let split = shape.subdivide(segment, t).unwrap();
        prop_assert_eq!(split.nodes().len(), shape.nodes().len() + 1);
        prop_assert!(split.validate().is_ok());
        // Stored coordinates are rounded to hundredths, so allow a little.
        prop_assert!(deviation(&split, &shape) < 0.05, "split moved off the curve");
        prop_assert!(deviation(&shape, &split) < 0.05, "curve not covered by split");
    }
}

/// Found by the property test: a segment with a tight loop near its end,
/// where a whole-segment nearest-point search stopped at a local minimum.
#[test]
fn subdividing_near_a_loop_keeps_the_curve() {
    let h = |a: i32, b: i32| Some((Coord::from_hundredths(a), Coord::from_hundredths(b)));
    let shape = Shape::new(
        vec![
            Node::new(
                (
                    Coord::from_hundredths(-36800),
                    Coord::from_hundredths(40300),
                ),
                None,
                h(-19500, 10300),
                false,
            ),
            Node::new(
                (
                    Coord::from_hundredths(-34300),
                    Coord::from_hundredths(45100),
                ),
                h(4700, 0),
                None,
                false,
            ),
        ],
        false,
    );
    let split = shape.subdivide(0, 0.05).unwrap();
    assert!(deviation(&split, &shape) < 0.05);
    assert!(deviation(&shape, &split) < 0.05);
}
