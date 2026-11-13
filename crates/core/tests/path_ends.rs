//! Path ends (feature 012, formerly arrows): the stored frame, clipping at outlines, heads, path
//! ends as anchors, relations through path ends, and the rules for heads and pinned ends.

use ff2_core::eval::NullMeasurer;
use ff2_core::path_end::{Head, HeadStyle, PathEnd, chord_frame, straight_body};
use ff2_core::{
    Anchor, Color, Coord, Diagnostic, Document, Element, ElementId, ElementKind, Ellipse, Lifetime,
    OpError, Path, Placement, Rect, Reference, Relative, ResolvedKind, ResolvedScene, Scene,
    SceneId, Segment, SegmentId, Settings, Stroke, Transform, evaluate,
};
use kurbo::Point;

fn c(v: f64) -> Coord {
    Coord::from_f64(v).unwrap()
}

fn stroke() -> Stroke {
    Stroke {
        color: Color::from_rgba8(255, 255, 255, 255).into(),
        width: c(2.0),
    }
}

fn rect(n: u64, x: f64, y: f64, w: f64, h: f64) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::at(c(x), c(y)),
        ElementKind::Rect(Rect::new(
            (c(w), c(h)),
            Color::from_rgba8(0, 0, 0, 255),
            None,
            Coord::ZERO,
        )),
    )
}

fn relation(own: Anchor, target: &str, anchor: Anchor, dx: f64, dy: f64) -> Relative {
    Relative {
        own_anchor: own,
        reference: Reference::Element {
            id: ElementId::parse(target).unwrap(),
            part: None,
        },
        anchor,
        dx: c(dx),
        dy: c(dy),
        held: None,
    }
}

fn arrow_kind(end: Placement, end_head: Head) -> ElementKind {
    ElementKind::Path(Path::arrow(
        PathEnd {
            placement: end,
            gap: c(8.0),
        },
        straight_body(),
        stroke(),
        Head::none(),
        end_head,
    ))
}

fn arrow(n: u64, start: (f64, f64), end: Placement) -> Element {
    Element::new(
        ElementId::new("arrow", n),
        Placement::at(c(start.0), c(start.1)),
        arrow_kind(end, Head::none()),
    )
}

fn to(target: &str, anchor: Anchor) -> Placement {
    Placement::Relative(relation(Anchor::End, target, anchor, 0.0, 0.0))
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
fn an_end_at_a_center_stops_short_of_a_box() {
    let doc = document(vec![
        rect(1, 500.0, 0.0, 100.0, 100.0),
        arrow(1, (0.0, 50.0), to("rect1", Anchor::Center)),
    ])
    .unwrap();
    close(end_on_slide(&resolve(&doc, 0), "arrow1"), (492.0, 50.0));
}

#[test]
fn an_end_at_a_center_follows_a_rotated_box() {
    let turned = rect(1, 500.0, 0.0, 100.0, 100.0).with_transform(Transform::new(
        ff2_core::Ratio::ONE,
        ff2_core::Ratio::ONE,
        c(45.0),
        ff2_core::Ratio::ONE,
    ));
    let doc = document(vec![
        turned,
        arrow(1, (0.0, 50.0), to("rect1", Anchor::Center)),
    ])
    .unwrap();
    let left_corner = 550.0 - 50.0 * 2f64.sqrt();
    close(
        end_on_slide(&resolve(&doc, 0), "arrow1"),
        (left_corner - 8.0, 50.0),
    );
}

#[test]
fn an_end_at_a_center_stops_at_an_ellipse() {
    let ellipse = Element::new(
        ElementId::new("ellipse", 1),
        Placement::at(c(500.0), c(0.0)),
        ElementKind::Ellipse(Ellipse::new(
            (c(200.0), c(100.0)),
            Some(Color::from_rgba8(0, 0, 0, 255).into()),
            None,
        )),
    );
    // Coming in at 45 degrees from below left, the crossing is on the curve.
    let doc = document(vec![
        ellipse,
        arrow(1, (500.0, 150.0), to("ellipse1", Anchor::Center)),
    ])
    .unwrap();
    let (x, y) = end_on_slide(&resolve(&doc, 0), "arrow1");
    // The end lies 8 units outside the ellipse, on the line to its center.
    let (nx, ny) = ((x - 600.0) / 100.0, (y - 50.0) / 50.0);
    let reach = (nx * nx + ny * ny).sqrt();
    assert!(
        reach > 1.0 && reach < 1.15,
        "end ({x}, {y}) at reach {reach}"
    );
    assert!(
        ((y - 50.0) - (600.0 - x)).abs() < 0.5,
        "end ({x}, {y}) off the line"
    );
}

#[test]
fn no_clipping_when_the_other_end_is_inside_the_target() {
    let doc = document(vec![
        rect(1, 500.0, 0.0, 100.0, 100.0),
        arrow(1, (520.0, 50.0), to("rect1", Anchor::Center)),
    ])
    .unwrap();
    close(end_on_slide(&resolve(&doc, 0), "arrow1"), (550.0, 50.0));
}

#[test]
fn an_edge_anchor_is_exact() {
    let doc = document(vec![
        rect(1, 500.0, 0.0, 100.0, 100.0),
        arrow(1, (0.0, 50.0), to("rect1", Anchor::Left)),
    ])
    .unwrap();
    close(end_on_slide(&resolve(&doc, 0), "arrow1"), (500.0, 50.0));
}

#[test]
fn a_triangle_head_ends_the_body_at_its_base() {
    let element = Element::new(
        ElementId::new("arrow", 1),
        Placement::at(c(0.0), c(0.0)),
        arrow_kind(Placement::at(c(300.0), c(0.0)), Head::triangle()),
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
    let doc = document(vec![arrow(
        1,
        (10.0, 10.0),
        Placement::at(c(10.0), c(10.0)),
    )])
    .unwrap();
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
fn other_elements_can_refer_to_an_arrow_end() {
    let label = rect(2, 0.0, 0.0, 40.0, 20.0);
    let label = Element::new(
        label.id().clone(),
        Placement::Relative(relation(Anchor::Left, "arrow1", Anchor::End, 8.0, 0.0)),
        label.kind().clone(),
    );
    let doc = document(vec![
        rect(1, 500.0, 0.0, 100.0, 100.0),
        arrow(1, (0.0, 50.0), to("rect1", Anchor::Left)),
        label,
    ])
    .unwrap();
    let scene = resolve(&doc, 0);
    let bounds = scene.bounds_of(&ElementId::new("rect", 2)).unwrap();
    close((bounds.x, bounds.y + bounds.h / 2.0), (508.0, 50.0));
}

#[test]
fn start_and_end_anchors_belong_to_arrows() {
    let wrong_own = Element::new(
        ElementId::new("rect", 2),
        Placement::Relative(relation(Anchor::Start, "rect1", Anchor::Left, 0.0, 0.0)),
        rect(2, 0.0, 0.0, 1.0, 1.0).kind().clone(),
    );
    assert!(matches!(
        document(vec![rect(1, 0.0, 0.0, 10.0, 10.0), wrong_own]),
        Err(OpError::InvalidRelation(_))
    ));
    let arrow_with_left = Element::new(
        ElementId::new("arrow", 1),
        Placement::Relative(relation(Anchor::Left, "rect1", Anchor::Left, 0.0, 0.0)),
        arrow_kind(Placement::at(c(1.0), c(1.0)), Head::none()),
    );
    assert!(matches!(
        document(vec![rect(1, 0.0, 0.0, 10.0, 10.0), arrow_with_left]),
        Err(OpError::InvalidRelation(_))
    ));
    let end_of_a_box = arrow(1, (0.0, 0.0), to("rect1", Anchor::End));
    assert!(matches!(
        document(vec![rect(1, 0.0, 0.0, 10.0, 10.0), end_of_a_box]),
        Err(OpError::InvalidRelation(_))
    ));
    let start_relation = Element::new(
        ElementId::new("arrow", 1),
        Placement::Relative(relation(Anchor::Start, "rect1", Anchor::Right, 0.0, 0.0)),
        arrow_kind(Placement::at(c(900.0), c(0.0)), Head::none()),
    );
    assert!(document(vec![rect(1, 0.0, 0.0, 10.0, 10.0), start_relation]).is_ok());
}

#[test]
fn an_arrow_pointing_at_itself_is_a_cycle() {
    let result = document(vec![arrow(1, (0.0, 0.0), to("arrow1", Anchor::Center))]);
    assert!(
        matches!(result, Err(OpError::ReferenceCycle(_))),
        "{result:?}"
    );
}

#[test]
fn two_arrows_pointing_at_each_others_ends_are_a_cycle() {
    let result = document(vec![
        arrow(1, (0.0, 0.0), to("arrow2", Anchor::End)),
        arrow(2, (0.0, 100.0), to("arrow1", Anchor::End)),
    ]);
    assert!(
        matches!(result, Err(OpError::ReferenceCycle(_))),
        "{result:?}"
    );
}

#[test]
fn an_end_whose_target_is_not_alive_holds_its_last_known_place() {
    let later = rect(1, 500.0, 0.0, 100.0, 100.0).with_lifetime(Lifetime {
        from: Some(SegmentId::new(2)),
        to: None,
    });
    let doc = document(vec![
        later,
        arrow(1, (0.0, 50.0), to("rect1", Anchor::Left)),
    ])
    .unwrap();
    let scene = resolve(&doc, 0);
    close(end_on_slide(&scene, "arrow1"), (500.0, 50.0));
    assert!(
        scene
            .diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::DeadReference { .. }))
    );
}

#[test]
fn heads_shrink_together_on_a_short_arrow() {
    let element = Element::new(
        ElementId::new("arrow", 1),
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
    let ff2_core::path_end::HeadShape::Polygon { points, .. } = &heads[1] else {
        panic!();
    };
    assert!((points[0].0 - points[1].0 - 9.0).abs() < 0.01, "{points:?}");
}

#[test]
fn removing_the_target_fixes_the_end_where_it_was() {
    let mut doc = document(vec![
        rect(1, 500.0, 0.0, 100.0, 100.0),
        arrow(1, (0.0, 50.0), to("rect1", Anchor::Left)),
    ])
    .unwrap();
    let scene = doc.scenes()[0].clone();
    let resolved = resolve(&doc, 0);
    let removed = [ElementId::new("rect", 1)];
    let mut ops = ff2_core::bake_dependents(&scene, &resolved, &removed);
    ops.push(ff2_core::Op::RemoveElement {
        scene: scene.id().clone(),
        id: removed[0].clone(),
    });
    doc.apply_transaction(ff2_core::Transaction::new(ops))
        .unwrap();
    let ElementKind::Path(arrow) = doc.scenes()[0].elements()[0].kind() else {
        panic!();
    };
    assert_eq!(
        arrow.end().unwrap().placement,
        Placement::at(c(500.0), c(50.0))
    );
}

fn geometry_of(
    heads: (Head, Head),
    body: ff2_core::Shape,
    end: (f64, f64),
) -> ff2_core::path_end::ArrowGeometry {
    use ff2_core::path_end::{EndInput, geometry};
    geometry(
        &body,
        &EndInput {
            aim: Point::ZERO,
            outline: None,
            gap: 8.0,
            head: heads.0,
        },
        &EndInput {
            aim: Point::new(end.0, end.1),
            outline: None,
            gap: 8.0,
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
    use ff2_core::path_end::HeadShape;
    let last_x = |g: &ff2_core::path_end::ArrowGeometry| g.segments.last().unwrap().p3.x;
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
    use ff2_core::path_end::HeadShape;
    // Handles pull the curve up at both ends, so heads point down into them.
    let bent = ff2_core::Shape::new(
        vec![
            ff2_core::Node::new((c(0.0), c(0.0)), None, Some((c(0.0), c(-400.0))), false),
            ff2_core::Node::new((c(1000.0), c(0.0)), Some((c(0.0), c(-400.0))), None, false),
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

#[test]
fn head_size_does_not_follow_the_stroke() {
    use ff2_core::path_end::{EndInput, HeadShape, geometry};
    let thick = geometry(
        &straight_body(),
        &EndInput {
            aim: Point::ZERO,
            outline: None,
            gap: 8.0,
            head: Head::none(),
        },
        &EndInput {
            aim: Point::new(300.0, 0.0),
            outline: None,
            gap: 8.0,
            head: head(HeadStyle::Triangle),
        },
        40.0,
    );
    let HeadShape::Polygon { points, .. } = &thick.heads[0] else {
        panic!()
    };
    assert!((points[0].0 - points[1].0 - 20.0).abs() < 0.01);
}

// ---- Animation (user story 4) ----------------------------------------------

fn number_key(at: u32, value: f64) -> ff2_core::Key {
    ff2_core::Key {
        seg: SegmentId::new(1),
        at,
        v: ff2_core::Value::Number(ff2_core::Ratio::from_f64(value).unwrap()),
        ease: ff2_core::Ease::Linear,
    }
}

fn resolve_at(doc: &Document, t: f64) -> ResolvedScene {
    evaluate(&doc.scenes()[0], doc.settings(), 0, t, &NullMeasurer)
}

#[test]
fn an_animated_body_keeps_its_attached_end() {
    use std::sync::Arc;
    let bent = ff2_core::Shape::new(
        vec![
            ff2_core::Node::new((c(0.0), c(0.0)), None, Some((c(300.0), c(-400.0))), false),
            ff2_core::Node::new(
                (c(1000.0), c(0.0)),
                Some((c(-300.0), c(-400.0))),
                None,
                false,
            ),
        ],
        false,
    );
    let key = |at, shape: ff2_core::Shape| ff2_core::Key {
        seg: SegmentId::new(1),
        at,
        v: ff2_core::Value::Shape(Arc::new(shape)),
        ease: ff2_core::Ease::Linear,
    };
    let animated = arrow(1, (0.0, 50.0), to("rect1", Anchor::Left)).with_track(
        ff2_core::Property::Shape,
        vec![key(0, straight_body()), key(1000, bent)],
    );
    let doc = document(vec![rect(1, 500.0, 0.0, 100.0, 100.0), animated]).unwrap();
    for t in [0.0, 300.0, 500.0, 1000.0] {
        close(end_on_slide(&resolve_at(&doc, t), "arrow1"), (500.0, 50.0));
    }
    // Mid-animation the body bulges halfway.
    let scene = resolve_at(&doc, 500.0);
    let element = scene.get(&ElementId::new("arrow", 1)).unwrap();
    assert!(
        element.bounds.y < 0.0 && element.bounds.y > -120.0,
        "{:?}",
        element.bounds
    );
}

#[test]
fn end_keys_move_a_fixed_end_and_an_attached_offset() {
    let fixed = arrow(1, (0.0, 0.0), Placement::at(c(100.0), c(0.0))).with_track(
        ff2_core::Property::EndX,
        vec![number_key(0, 100.0), number_key(1000, 300.0)],
    );
    let attached = arrow(2, (0.0, 200.0), to("rect1", Anchor::Left)).with_track(
        ff2_core::Property::EndY,
        vec![number_key(0, 0.0), number_key(1000, 40.0)],
    );
    let doc = document(vec![rect(1, 500.0, 200.0, 100.0, 100.0), fixed, attached]).unwrap();
    let scene = resolve_at(&doc, 500.0);
    close(end_on_slide(&scene, "arrow1"), (200.0, 0.0));
    close(end_on_slide(&scene, "arrow2"), (500.0, 270.0));
}

// ---- Feature 012: one path kind ------------------------------------------------

fn nodes(points: &[(f64, f64)]) -> ff2_core::Shape {
    ff2_core::Shape::new(
        points
            .iter()
            .map(|(x, y)| ff2_core::Node::corner(c(*x), c(*y)))
            .collect(),
        false,
    )
}

fn free_path(n: u64, origin: (f64, f64), shape: ff2_core::Shape) -> Element {
    Element::new(
        ElementId::new("path", n),
        Placement::at(c(origin.0), c(origin.1)),
        ElementKind::Path(Path::new(shape, None, Some(stroke()))),
    )
}

fn resolved_path(scene: &ResolvedScene, id: &str) -> (Vec<kurbo::CubicBez>, ff2_core::PathEnds) {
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
fn an_open_free_path_has_start_and_end_anchors() {
    let label = Element::new(
        ElementId::new("rect", 2),
        Placement::Relative(relation(Anchor::Left, "path1", Anchor::End, 0.0, 0.0)),
        rect(2, 0.0, 0.0, 40.0, 20.0).kind().clone(),
    );
    let doc = document(vec![
        free_path(1, (100.0, 100.0), nodes(&[(0.0, 0.0), (200.0, 50.0)])),
        label,
    ])
    .unwrap();
    let scene = resolve(&doc, 0);
    let bounds = scene.bounds_of(&ElementId::new("rect", 2)).unwrap();
    close((bounds.x, bounds.y + bounds.h / 2.0), (300.0, 150.0));
}

#[test]
fn a_closed_path_has_no_start_or_end() {
    let mut shape_nodes = nodes(&[(0.0, 0.0), (100.0, 0.0), (50.0, 80.0)])
        .nodes()
        .to_vec();
    let closed = ff2_core::Shape::new(std::mem::take(&mut shape_nodes), true);
    let label = Element::new(
        ElementId::new("rect", 2),
        Placement::Relative(relation(Anchor::Left, "path1", Anchor::End, 0.0, 0.0)),
        rect(2, 0.0, 0.0, 40.0, 20.0).kind().clone(),
    );
    assert!(matches!(
        document(vec![free_path(1, (0.0, 0.0), closed), label]),
        Err(OpError::InvalidRelation(_))
    ));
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
        "a path with arrow heads needs a stroke"
    );
}

#[test]
fn a_pinned_end_needs_an_open_path_with_distinct_ends() {
    let closed = ff2_core::Shape::new(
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
    element = element.with_track(ff2_core::Property::EndX, vec![number_key(0, 10.0)]);
    assert!(matches!(
        document(vec![element]),
        Err(OpError::PropertyNotOnKind(..))
    ));
}

#[test]
fn a_closed_path_keeps_its_heads_without_drawing_them() {
    let shape = ff2_core::Shape::new(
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
fn a_cycle_through_path_ends_is_found() {
    let first = Element::new(
        ElementId::new("path", 1),
        Placement::at(c(0.0), c(0.0)),
        arrow_kind(
            Placement::Relative(relation(Anchor::End, "path2", Anchor::End, 0.0, 0.0)),
            Head::none(),
        ),
    );
    let second = Element::new(
        ElementId::new("path", 2),
        Placement::at(c(0.0), c(100.0)),
        arrow_kind(
            Placement::Relative(relation(Anchor::End, "path1", Anchor::End, 0.0, 0.0)),
            Head::none(),
        ),
    );
    assert!(matches!(
        document(vec![first, second]),
        Err(OpError::ReferenceCycle(_))
    ));
}

#[test]
fn unpinning_bakes_the_mapping_so_nothing_moves() {
    let doc = document(vec![arrow(
        1,
        (100.0, 100.0),
        Placement::at(c(500.0), c(300.0)),
    )])
    .unwrap();
    let scene = &doc.scenes()[0];
    let before = resolve(&doc, 0);
    let element = scene.element(&ElementId::new("arrow", 1)).unwrap();
    let ops = ff2_core::timeline::unpin(scene, element, &before).unwrap();
    let mut changed = doc.clone();
    changed
        .apply_transaction(ff2_core::Transaction::new(ops))
        .unwrap();
    let after = resolve(&changed, 0);
    let ElementKind::Path(path) = changed.scenes()[0].elements()[0].kind() else {
        panic!();
    };
    assert!(!path.is_pinned());
    close(end_on_slide(&after, "arrow1"), (500.0, 300.0));
    close(end_on_slide(&before, "arrow1"), (500.0, 300.0));
}
