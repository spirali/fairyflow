//! Path ends (feature 012, formerly arrows): the stored frame, clipping at outlines, heads, path
//! ends as anchors, relations through path ends, and the rules for heads and pinned ends.

use fairyflow_core::eval::NullMeasurer;
use fairyflow_core::path_end::{Head, HeadStyle, PathEnd, chord_frame, straight_body};
use fairyflow_core::{
    Color, Coord, Document, Element, ElementId, ElementKind, OpError, Path, Placement,
    ResolvedKind, ResolvedScene, Scene, SceneId, Segment, SegmentId, Settings, Stroke, evaluate,
};
use kurbo::Point;

fn c(v: f64) -> Coord {
    Coord::from_f64(v).unwrap()
}

fn stroke() -> Stroke {
    Stroke::solid(Color::from_rgba8(255, 255, 255, 255), c(2.0))
}

fn arrow_kind(end: (f64, f64), end_head: Head) -> ElementKind {
    ElementKind::Path(Path::arrow(
        PathEnd::at(c(end.0), c(end.1)),
        straight_body(),
        stroke(),
        Head::none(),
        end_head,
    ))
}

fn arrow(n: u64, start: (f64, f64), end: (f64, f64)) -> Element {
    Element::new(
        ElementId::new("path", n + 10),
        Placement::at(c(start.0), c(start.1)),
        arrow_kind(end, Head::none()),
    )
}

fn document(elements: Vec<Element>) -> Result<Document, OpError> {
    let scene =
        Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), elements).with_segments(vec![
            Segment::new(SegmentId::new(1), Some("one".to_string())),
            Segment::new(SegmentId::new(2), None),
        ]);
    Document::new(Settings::default(), vec![scene])
}

fn resolve(doc: &Document, segment: usize) -> ResolvedScene {
    evaluate(
        &doc.scenes()[0],
        doc.settings(),
        segment,
        0.0,
        &NullMeasurer,
    )
}

/// An arrow's resolved end on the slide.
fn end_on_slide(scene: &ResolvedScene, id: &str) -> (f64, f64) {
    let element = scene.get(&ElementId::parse(id).unwrap()).unwrap();
    let ResolvedKind::Path {
        ends: Some(ends), ..
    } = &element.kind
    else {
        panic!("{id} is not an open path");
    };
    element.transform.apply(ends.end.0, ends.end.1)
}

fn close(actual: (f64, f64), expected: (f64, f64)) {
    assert!(
        (actual.0 - expected.0).abs() < 0.02 && (actual.1 - expected.1).abs() < 0.02,
        "{actual:?} is not {expected:?}"
    );
}

#[test]
fn the_chord_frame_maps_the_body_onto_the_ends() {
    let frame = chord_frame(Point::new(100.0, 100.0), Point::new(100.0, 600.0)).unwrap();
    let end = frame * Point::new(1000.0, 0.0);
    close((end.x, end.y), (100.0, 600.0));
    // A quarter turn and half the scale: (500, -100) lands at (150, 350).
    let bent = frame * Point::new(500.0, -100.0);
    close((bent.x, bent.y), (150.0, 350.0));
    assert!(chord_frame(Point::new(5.0, 5.0), Point::new(5.0, 5.0)).is_none());
}

#[test]
fn a_triangle_head_ends_the_body_at_its_base() {
    let element = Element::new(
        ElementId::new("path", 11),
        Placement::at(c(0.0), c(0.0)),
        arrow_kind((300.0, 0.0), Head::triangle()),
    );
    let doc = document(vec![element]).unwrap();
    let scene = resolve(&doc, 0);
    let ResolvedKind::Path {
        segments, heads, ..
    } = &scene.elements[0].kind
    else {
        panic!();
    };
    assert!((segments.last().unwrap().p3.x - 280.0).abs() < 0.01);
    assert_eq!(heads.len(), 1);
}

#[test]
fn a_zero_length_arrow_draws_nothing() {
    let doc = document(vec![arrow(1, (10.0, 10.0), (10.0, 10.0))]).unwrap();
    let scene = resolve(&doc, 0);
    let ResolvedKind::Path {
        segments, heads, ..
    } = &scene.elements[0].kind
    else {
        panic!();
    };
    assert!(segments.is_empty() && heads.is_empty());
}

#[test]
fn heads_shrink_together_on_a_short_arrow() {
    let element = Element::new(
        ElementId::new("path", 11),
        Placement::at(c(0.0), c(0.0)),
        ElementKind::Path(Path::arrow(
            PathEnd::at(c(20.0), c(0.0)),
            straight_body(),
            stroke(),
            Head {
                style: HeadStyle::Triangle,
                size: c(20.0),
            },
            Head::triangle(),
        )),
    );
    let doc = document(vec![element]).unwrap();
    let scene = resolve(&doc, 0);
    let ResolvedKind::Path { heads, .. } = &scene.elements[0].kind else {
        panic!();
    };
    // Each head is 9 long: together 90% of the 20-unit body.
    let fairyflow_core::path_end::HeadShape::Polygon { points, .. } = &heads[1] else {
        panic!();
    };
    assert!((points[0].0 - points[1].0 - 9.0).abs() < 0.01, "{points:?}");
}

fn geometry_of(
    heads: (Head, Head),
    body: fairyflow_core::Shape,
    end: (f64, f64),
) -> fairyflow_core::path_end::ArrowGeometry {
    use fairyflow_core::path_end::{EndInput, geometry};
    geometry(
        &body,
        &EndInput {
            aim: Point::ZERO,
            head: heads.0,
        },
        &EndInput {
            aim: Point::new(end.0, end.1),
            head: heads.1,
        },
        4.0,
    )
}

fn head(style: HeadStyle) -> Head {
    Head {
        style,
        size: c(20.0),
    }
}

#[test]
fn each_style_has_its_shape_and_inset() {
    use fairyflow_core::path_end::HeadShape;
    let last_x = |g: &fairyflow_core::path_end::ArrowGeometry| g.segments.last().unwrap().p3.x;
    let triangle = geometry_of(
        (Head::none(), head(HeadStyle::Triangle)),
        straight_body(),
        (300.0, 0.0),
    );
    assert!((last_x(&triangle) - 280.0).abs() < 0.01);
    assert!(matches!(
        triangle.heads[0],
        HeadShape::Polygon { filled: true, .. }
    ));
    let chevron = geometry_of(
        (Head::none(), head(HeadStyle::Chevron)),
        straight_body(),
        (300.0, 0.0),
    );
    // The body reaches the tip, less half the stroke.
    assert!((last_x(&chevron) - 298.0).abs() < 0.01);
    assert!(matches!(chevron.heads[0], HeadShape::Polyline { .. }));
    let dot = geometry_of(
        (Head::none(), head(HeadStyle::Dot)),
        straight_body(),
        (300.0, 0.0),
    );
    assert!((last_x(&dot) - 290.0).abs() < 0.01);
    let HeadShape::Circle { center, radius } = dot.heads[0] else {
        panic!()
    };
    assert!((center.0 - 290.0).abs() < 0.01 && (radius - 10.0).abs() < 1e-9);
    let none = geometry_of((Head::none(), Head::none()), straight_body(), (300.0, 0.0));
    assert!(none.heads.is_empty() && (last_x(&none) - 300.0).abs() < 0.01);
}

#[test]
fn heads_follow_a_curved_body() {
    use fairyflow_core::path_end::HeadShape;
    // Handles pull the curve up at both ends, so heads point down into them.
    let bent = fairyflow_core::Shape::new(
        vec![
            fairyflow_core::Node::new((c(0.0), c(0.0)), None, Some((c(0.0), c(-400.0))), false),
            fairyflow_core::Node::new((c(1000.0), c(0.0)), Some((c(0.0), c(-400.0))), None, false),
        ],
        false,
    );
    let g = geometry_of(
        (head(HeadStyle::Triangle), head(HeadStyle::Triangle)),
        bent,
        (300.0, 0.0),
    );
    let HeadShape::Polygon { points, .. } = &g.heads[1] else {
        panic!()
    };
    let (tip, base_a, base_b) = (points[0], points[1], points[2]);
    let base_mid = ((base_a.0 + base_b.0) / 2.0, (base_a.1 + base_b.1) / 2.0);
    // The base sits above the tip: the head arrives from above, not from the left.
    assert!(base_mid.1 < tip.1 - 10.0, "base {base_mid:?}, tip {tip:?}");
}

// ---- Animation (user story 4) ----------------------------------------------

fn number_key(at: u32, value: f64) -> fairyflow_core::Key {
    fairyflow_core::Key {
        seg: SegmentId::new(1),
        at,
        v: fairyflow_core::Value::Number(fairyflow_core::Ratio::from_f64(value).unwrap()),
        ease: fairyflow_core::Ease::Linear,
    }
}

fn resolve_at(doc: &Document, t: f64) -> ResolvedScene {
    evaluate(&doc.scenes()[0], doc.settings(), 0, t, &NullMeasurer)
}

#[test]
fn end_keys_move_the_end() {
    let fixed = arrow(1, (0.0, 0.0), (100.0, 0.0)).with_track(
        fairyflow_core::Property::EndX,
        vec![number_key(0, 100.0), number_key(1000, 300.0)],
    );
    let doc = document(vec![fixed]).unwrap();
    let scene = resolve_at(&doc, 500.0);
    close(end_on_slide(&scene, "path11"), (200.0, 0.0));
}

fn nodes(points: &[(f64, f64)]) -> fairyflow_core::Shape {
    fairyflow_core::Shape::new(
        points
            .iter()
            .map(|(x, y)| fairyflow_core::Node::corner(c(*x), c(*y)))
            .collect(),
        false,
    )
}

fn free_path(n: u64, origin: (f64, f64), shape: fairyflow_core::Shape) -> Element {
    Element::new(
        ElementId::new("path", n),
        Placement::at(c(origin.0), c(origin.1)),
        ElementKind::Path(Path::new(shape, None, Some(stroke()))),
    )
}

fn resolved_path(
    scene: &ResolvedScene,
    id: &str,
) -> (Vec<kurbo::CubicBez>, fairyflow_core::PathEnds) {
    let element = scene.get(&ElementId::parse(id).unwrap()).unwrap();
    let ResolvedKind::Path {
        segments,
        ends: Some(ends),
        ..
    } = &element.kind
    else {
        panic!("{id} is not an open path");
    };
    (segments.clone(), *ends)
}

#[test]
fn a_pinned_path_maps_its_stored_first_and_last_nodes_onto_its_ends() {
    // Stored from (0, 0) to (100, 0) with a middle node 50 up: pinned to an end at (0, 200),
    // the body turns a quarter and doubles.
    let shape = nodes(&[(0.0, 0.0), (50.0, -50.0), (100.0, 0.0)]);
    let path = Path::new(shape, None, Some(stroke())).with_end(Some(PathEnd::at(c(0.0), c(200.0))));
    let element = Element::new(
        ElementId::new("path", 1),
        Placement::at(c(0.0), c(0.0)),
        ElementKind::Path(path),
    );
    let doc = document(vec![element]).unwrap();
    let scene = resolve(&doc, 0);
    let (segments, ends) = resolved_path(&scene, "path1");
    assert!(ends.pinned);
    close((segments[0].p3.x, segments[0].p3.y), (100.0, 100.0));
    close((segments[1].p3.x, segments[1].p3.y), (0.0, 200.0));
}

#[test]
fn a_free_path_draws_its_nodes_unchanged() {
    let doc = document(vec![free_path(
        1,
        (10.0, 20.0),
        nodes(&[(5.0, 5.0), (50.0, 5.0), (50.0, 60.0)]),
    )])
    .unwrap();
    let scene = resolve(&doc, 0);
    let (segments, ends) = resolved_path(&scene, "path1");
    assert!(!ends.pinned);
    assert_eq!(ends.start, (5.0, 5.0));
    assert_eq!(ends.end, (50.0, 60.0));
    assert_eq!((segments[1].p3.x, segments[1].p3.y), (50.0, 60.0));
}

#[test]
fn a_free_path_draws_heads_at_its_first_and_last_nodes() {
    let path = Path::new(nodes(&[(0.0, 0.0), (300.0, 0.0)]), None, Some(stroke()))
        .with_heads(Head::none(), Head::triangle());
    let element = Element::new(
        ElementId::new("path", 1),
        Placement::at(c(0.0), c(0.0)),
        ElementKind::Path(path),
    );
    let doc = document(vec![element]).unwrap();
    let scene = resolve(&doc, 0);
    let ResolvedKind::Path {
        segments, heads, ..
    } = &scene.elements[0].kind
    else {
        panic!();
    };
    assert_eq!(heads.len(), 1);
    assert!((segments.last().unwrap().p3.x - 280.0).abs() < 0.01);
}

#[test]
fn heads_need_a_stroke() {
    let path = Path::new(nodes(&[(0.0, 0.0), (100.0, 0.0)]), None, None)
        .with_heads(Head::none(), Head::triangle());
    let element = Element::new(
        ElementId::new("path", 1),
        Placement::at(c(0.0), c(0.0)),
        ElementKind::Path(path),
    );
    let result = document(vec![element]);
    assert!(
        matches!(result, Err(OpError::HeadsNeedStroke)),
        "{result:?}"
    );
    assert_eq!(
        OpError::HeadsNeedStroke.to_string(),
        "heads: a path with arrow heads needs a stroke"
    );
}

#[test]
fn a_pinned_end_needs_an_open_path_with_distinct_ends() {
    let closed = fairyflow_core::Shape::new(
        nodes(&[(0.0, 0.0), (100.0, 0.0), (50.0, 80.0)])
            .nodes()
            .to_vec(),
        true,
    );
    let coincide = nodes(&[(0.0, 0.0), (100.0, 0.0), (0.0, 0.0)]);
    for shape in [closed, coincide] {
        let path =
            Path::new(shape, None, Some(stroke())).with_end(Some(PathEnd::at(c(9.0), c(9.0))));
        let element = Element::new(
            ElementId::new("path", 1),
            Placement::at(c(0.0), c(0.0)),
            ElementKind::Path(path),
        );
        assert!(matches!(
            document(vec![element]),
            Err(OpError::InvalidGeometry)
        ));
    }
}

#[test]
fn end_keys_need_a_pinned_end() {
    let mut element = free_path(1, (0.0, 0.0), nodes(&[(0.0, 0.0), (100.0, 0.0)]));
    element = element.with_track(fairyflow_core::Property::EndX, vec![number_key(0, 10.0)]);
    assert!(matches!(
        document(vec![element]),
        Err(OpError::PropertyNotOnKind(..))
    ));
}

#[test]
fn a_closed_path_keeps_its_heads_without_drawing_them() {
    let shape = fairyflow_core::Shape::new(
        nodes(&[(0.0, 0.0), (100.0, 0.0), (50.0, 80.0)])
            .nodes()
            .to_vec(),
        true,
    );
    let path =
        Path::new(shape, None, Some(stroke())).with_heads(Head::triangle(), Head::triangle());
    let element = Element::new(
        ElementId::new("path", 1),
        Placement::at(c(0.0), c(0.0)),
        ElementKind::Path(path),
    );
    let doc = document(vec![element]).unwrap();
    let ElementKind::Path(stored) = doc.scenes()[0].elements()[0].kind() else {
        panic!();
    };
    assert!(stored.start_head().is_shown());
    let scene = resolve(&doc, 0);
    let ResolvedKind::Path { heads, .. } = &scene.elements[0].kind else {
        panic!();
    };
    assert!(heads.is_empty());
}

#[test]
fn unpinning_bakes_the_mapping_so_nothing_moves() {
    let doc = document(vec![arrow(1, (100.0, 100.0), (500.0, 300.0))]).unwrap();
    let scene = &doc.scenes()[0];
    let before = resolve(&doc, 0);
    let element = scene.element(&ElementId::new("path", 11)).unwrap();
    let ops = fairyflow_core::timeline::unpin(scene, element, &before).unwrap();
    let mut changed = doc.clone();
    changed
        .apply_transaction(fairyflow_core::Transaction::new(ops))
        .unwrap();
    let after = resolve(&changed, 0);
    let ElementKind::Path(path) = changed.scenes()[0].elements()[0].kind() else {
        panic!();
    };
    assert!(!path.is_pinned());
    close(end_on_slide(&after, "path11"), (500.0, 300.0));
    close(end_on_slide(&before, "path11"), (500.0, 300.0));
}

#[test]
fn a_dashed_arrow_body_keeps_its_pattern_measured_from_the_first_point() {
    let dashed = Stroke {
        dash: vec![c(10.0), c(5.0)],
        ..stroke()
    };
    let element = |n: u64, start_head: Head| {
        Element::new(
            ElementId::new("path", n),
            Placement::at(c(0.0), c(0.0)),
            ElementKind::Path(Path::arrow(
                PathEnd::at(c(300.0), c(0.0)),
                straight_body(),
                dashed.clone(),
                start_head,
                Head::triangle(),
            )),
        )
    };
    let doc = document(vec![
        element(11, Head::triangle()),
        element(12, Head::none()),
    ])
    .unwrap();
    let scene = resolve(&doc, 0);
    let drawn = |index: usize| {
        let ResolvedKind::Path {
            segments,
            stroke: Some(stroke),
            ..
        } = &scene.elements[index].kind
        else {
            panic!("a stroked path");
        };
        (segments[0].p0.x, stroke.dash_offset)
    };
    let (start, offset) = drawn(0);
    assert!(
        start > 0.0 && (offset - start).abs() < 0.01,
        "{start} {offset}"
    );
    assert_eq!(drawn(1), (0.0, 0.0));
}
