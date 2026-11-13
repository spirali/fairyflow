//! Paths: bounds, fill, hit testing and anchors.

use ff2_core::eval::NullMeasurer;
use ff2_core::{
    Anchor, Color, Coord, Document, Element, ElementId, ElementKind, Node, Path, Placement,
    Reference, Relative, ResolvedKind, Scene, SceneId, Settings, Shape, Stroke, evaluate,
};

fn c(v: f64) -> Coord {
    Coord::from_f64(v).unwrap()
}

fn stroke() -> Option<Stroke> {
    Some(Stroke {
        color: Color::from_rgba8(255, 255, 255, 255).into(),
        width: c(4.0),
    })
}

fn fill() -> Option<ff2_core::ColorRef> {
    Some(Color::from_rgba8(1, 2, 3, 255).into())
}

fn path(n: u64, x: f64, y: f64, shape: Shape, fill: Option<ff2_core::ColorRef>) -> Element {
    Element::new(
        ElementId::new("path", n),
        Placement::at(c(x), c(y)),
        ElementKind::Path(Path::new(shape, fill, stroke())),
    )
}

fn square(closed: bool) -> Shape {
    Shape::new(
        vec![
            Node::corner(c(0.0), c(0.0)),
            Node::corner(c(100.0), c(0.0)),
            Node::corner(c(100.0), c(100.0)),
            Node::corner(c(0.0), c(100.0)),
        ],
        closed,
    )
}

fn scene(elements: Vec<Element>) -> ff2_core::ResolvedScene {
    let scene = Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), elements);
    let doc = Document::new(Settings::default(), vec![scene]).unwrap();
    evaluate(&doc.scenes()[0], doc.settings(), 0, 0.0, &NullMeasurer)
}

#[test]
fn bounds_are_tight_around_the_curve() {
    let bump = Shape::new(
        vec![
            Node::new((c(0.0), c(100.0)), None, Some((c(0.0), c(-100.0))), false),
            Node::new((c(100.0), c(100.0)), Some((c(0.0), c(-100.0))), None, false),
        ],
        false,
    );
    let resolved = scene(vec![path(1, 50.0, 50.0, bump, None)]);
    let b = resolved.elements[0].bounds;
    assert!(
        (b.y - 75.0).abs() < 0.01 && (b.x - 50.0).abs() < 0.01,
        "{b:?}"
    );
}

#[test]
fn only_closed_paths_are_filled() {
    let resolved = scene(vec![
        path(1, 0.0, 0.0, square(false), fill()),
        path(2, 300.0, 0.0, square(true), fill()),
    ]);
    let fill_of = |i: usize| match &resolved.elements[i].kind {
        ResolvedKind::Path { fill, .. } => *fill,
        _ => panic!(),
    };
    assert_eq!(fill_of(0), None);
    assert_eq!(fill_of(1), fill().and_then(|c| c.literal()));
}

#[test]
fn hits_inside_a_filled_path_and_near_an_open_one() {
    let resolved = scene(vec![
        path(1, 0.0, 0.0, square(true), fill()),
        path(2, 300.0, 0.0, square(false), fill()),
    ]);
    let hit = |x, y| {
        resolved
            .hit_test(x, y, &NullMeasurer)
            .map(|e| e.to_string())
    };
    assert_eq!(hit(50.0, 50.0).as_deref(), Some("path1"));
    // The open square's middle is empty; its outline is not.
    assert_eq!(hit(350.0, 50.0), None);
    assert_eq!(hit(352.0, 2.0).as_deref(), Some("path2"));
}

#[test]
fn a_self_crossing_path_fills_by_the_non_zero_rule() {
    // A figure eight drawn twice around the middle square: winding 2 inside.
    let loops = Shape::new(
        vec![
            Node::corner(c(0.0), c(0.0)),
            Node::corner(c(100.0), c(0.0)),
            Node::corner(c(100.0), c(100.0)),
            Node::corner(c(0.0), c(100.0)),
            Node::corner(c(0.0), c(0.0)),
            Node::corner(c(100.0), c(0.0)),
            Node::corner(c(100.0), c(100.0)),
            Node::corner(c(0.0), c(100.0)),
        ],
        true,
    );
    let resolved = scene(vec![path(1, 0.0, 0.0, loops, fill())]);
    assert!(resolved.hit_test(50.0, 50.0, &NullMeasurer).is_some());
}

#[test]
fn a_path_has_box_anchors() {
    let follower = Element::new(
        ElementId::new("path", 2),
        Placement::Relative(Relative {
            own_anchor: Anchor::TopLeft,
            reference: Reference::Element {
                id: ElementId::new("path", 1),
                part: None,
            },
            anchor: Anchor::BottomRight,
            dx: Coord::ZERO,
            dy: Coord::ZERO,
            held: None,
        }),
        ElementKind::Path(Path::new(square(true), fill(), None)),
    );
    let resolved = scene(vec![path(1, 10.0, 20.0, square(true), fill()), follower]);
    let b = resolved.bounds_of(&ElementId::new("path", 2)).unwrap();
    assert!(
        (b.x - 110.0).abs() < 0.01 && (b.y - 120.0).abs() < 0.01,
        "{b:?}"
    );
}

#[test]
fn moving_one_node_of_a_long_path_redraws_only_near_it() {
    let long = |dy: f64| {
        let nodes = (0..200)
            .map(|i| {
                let y = if i == 100 { dy } else { 0.0 };
                Node::corner(
                    c(f64::from(i) * 9.0),
                    c(y + if i % 2 == 0 { 0.0 } else { 40.0 }),
                )
            })
            .collect();
        Shape::new(nodes, false)
    };
    let before = scene(vec![path(1, 0.0, 400.0, long(0.0), None)]);
    let after = scene(vec![path(1, 0.0, 400.0, long(30.0), None)]);
    let areas = after.changed_areas(&before);
    let total: f64 = areas.iter().map(|b| b.w * b.h).sum();
    let whole = after.elements[0].painted;
    assert!(
        total < whole.w * whole.h / 20.0,
        "{areas:?} against {whole:?}"
    );
    // The moved node's neighbourhood is covered.
    assert!(areas.iter().any(|b| b.x <= 900.0 && b.x + b.w >= 900.0));
}

/// Feature 012 review: a chevron head is a stroked polyline with a mitered tip, which reaches
/// past the head's points; the painted box (the area redrawn when the path moves) must cover it,
/// or a drag leaves the tip behind on the canvas.
#[test]
fn the_painted_box_covers_a_chevron_heads_mitered_tip() {
    use ff2_core::path_end::{Head, HeadStyle, PathEnd};
    let arrow = Path::arrow(
        PathEnd::at(c(500.0), c(400.0)),
        ff2_core::path_end::straight_body(),
        Stroke {
            color: Color::from_rgba8(0, 0, 0, 255).into(),
            width: c(10.0),
        },
        Head::none(),
        Head {
            style: HeadStyle::Chevron,
            size: c(40.0),
        },
    );
    let resolved = scene(vec![Element::new(
        ElementId::new("path", 1),
        Placement::at(c(100.0), c(400.0)),
        ElementKind::Path(arrow),
    )]);
    let painted = resolved.elements[0].painted;
    // The miter reaches (width / 2) / sin(half the chevron's angle) past the tip: about 15 px.
    let half_angle = (0.35f64).atan();
    let tip = 500.0 + 5.0 / half_angle.sin();
    assert!(
        painted.x + painted.w >= tip,
        "{painted:?} does not reach {tip}"
    );
}
