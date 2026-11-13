//! The evaluator's geometry, measured with a fake `Measurer`.

use ff2_core::eval::Measurer;
use ff2_core::{
    Anchor, Bounds, Code, Color, Coord, Diagnostic, Document, Element, ElementId, ElementKind,
    Ellipse, Group, Image, Op, OpError, Part, Path, Placement, Ratio, Rect, Reference, Relative,
    Scene, SceneId, Settings, Stroke, TagMetrics, Text, TextMetrics, Transform, evaluate,
};
use std::sync::Arc;

struct Fake;

impl Measurer for Fake {
    fn text(&self, _markup: &ff2_core::Text, _defaults: &ff2_core::Settings) -> Arc<TextMetrics> {
        Arc::new(TextMetrics {
            w: 200.0,
            h: 80.0,
            lines: vec![
                Bounds::new(0.0, 0.0, 200.0, 40.0),
                Bounds::new(0.0, 40.0, 100.0, 40.0),
            ],
            tags: vec![TagMetrics {
                name: "who".to_string(),
                bounds: Bounds::new(50.0, 40.0, 30.0, 40.0),
                baseline: 70.0,
            }],
            max_font_size: 32.0,
            diagnostics: vec![Diagnostic::MissingFont {
                element: None,
                font: "Nope".to_string(),
            }],
        })
    }
    fn code(&self, _code: &Code, _defaults: &ff2_core::Settings) -> Arc<TextMetrics> {
        Arc::new(TextMetrics::default())
    }
    fn image_size(&self, path: &str) -> Result<(f64, f64), String> {
        match path {
            "found.png" | "half.png" => Ok((64.0, 48.0)),
            _ => Err("no such file".to_string()),
        }
    }
    /// `half.png` is painted on its left half only. Other images have no pixels at hand.
    fn image_opaque_at(&self, path: &str, u: f64, _v: f64) -> Option<bool> {
        (path == "half.png").then_some(u < 0.5)
    }
}

fn px(value: i32) -> Coord {
    Coord::from_pixels(value)
}

fn rect_id(n: u64) -> ElementId {
    ElementId::new("rect", n)
}

fn group_id(n: u64) -> ElementId {
    ElementId::new("group", n)
}

fn stroke(width: i32) -> Stroke {
    Stroke {
        color: Color::from_rgba8(255, 255, 255, 255).into(),
        width: px(width),
    }
}

fn rect(n: u64, placement: Placement, w: i32, h: i32) -> Element {
    Element::new(
        rect_id(n),
        placement,
        ElementKind::Rect(Rect::new(
            (px(w), px(h)),
            Color::from_rgba8(1, 2, 3, 255),
            None,
            Coord::ZERO,
        )),
    )
}

fn at(x: i32, y: i32) -> Placement {
    Placement::at(px(x), px(y))
}

fn relation(own_anchor: Anchor, id: ElementId, anchor: Anchor) -> Placement {
    Placement::Relative(Relative {
        own_anchor,
        reference: Reference::Element { id, part: None },
        anchor,
        dx: Coord::ZERO,
        dy: Coord::ZERO,
        held: None,
    })
}

fn group(n: u64, placement: Placement, transform: Transform, children: Vec<Element>) -> Element {
    Element::new(group_id(n), placement, ElementKind::Group(Group::default()))
        .with_transform(transform)
        .with_children(children)
}

fn scene(elements: Vec<Element>) -> Scene {
    Scene::new(SceneId::parse("abc").unwrap(), "demo".to_string(), elements)
}

fn resolve(elements: Vec<Element>) -> ff2_core::ResolvedScene {
    let scene = scene(elements);
    scene.validate().unwrap();
    evaluate(&scene, &Settings::default(), 0, 0.0, &Fake)
}

fn assert_close(actual: Bounds, expected: (f64, f64, f64, f64)) {
    let (x, y, w, h) = expected;
    let close = |a: f64, b: f64| (a - b).abs() < 1e-6;
    assert!(
        close(actual.x, x) && close(actual.y, y) && close(actual.w, w) && close(actual.h, h),
        "{actual:?} is not {expected:?}"
    );
}

#[test]
fn absolute_placement_is_used_directly() {
    let out = resolve(vec![rect(1, at(10, 20), 30, 40)]);
    assert_close(
        out.bounds_of(&rect_id(1)).unwrap(),
        (10.0, 20.0, 30.0, 40.0),
    );
}

#[test]
fn every_anchor_of_a_relation() {
    // The target spans x 100..300 and y 100..200. The element is 20 by 10.
    let cases = [
        (Anchor::Center, (200.0, 150.0)),
        (Anchor::Left, (100.0, 150.0)),
        (Anchor::Right, (300.0, 150.0)),
        (Anchor::Top, (200.0, 100.0)),
        (Anchor::Bottom, (200.0, 200.0)),
        (Anchor::TopLeft, (100.0, 100.0)),
        (Anchor::TopRight, (300.0, 100.0)),
        (Anchor::BottomLeft, (100.0, 200.0)),
        (Anchor::BottomRight, (300.0, 200.0)),
    ];
    for (anchor, (x, y)) in cases {
        let out = resolve(vec![
            rect(1, at(100, 100), 200, 100),
            rect(2, relation(Anchor::TopLeft, rect_id(1), anchor), 20, 10),
        ]);
        assert_close(out.bounds_of(&rect_id(2)).unwrap(), (x, y, 20.0, 10.0));
    }
}

#[test]
fn own_anchors_shift_the_element() {
    let out = resolve(vec![
        rect(1, at(100, 100), 200, 100),
        rect(
            2,
            relation(Anchor::Center, rect_id(1), Anchor::Center),
            20,
            10,
        ),
        rect(
            3,
            relation(Anchor::BottomRight, rect_id(1), Anchor::TopLeft),
            20,
            10,
        ),
    ]);
    assert_close(
        out.bounds_of(&rect_id(2)).unwrap(),
        (190.0, 145.0, 20.0, 10.0),
    );
    assert_close(
        out.bounds_of(&rect_id(3)).unwrap(),
        (80.0, 90.0, 20.0, 10.0),
    );
}

#[test]
fn a_relation_adds_its_offset() {
    let placement = Placement::Relative(Relative {
        own_anchor: Anchor::Left,
        reference: Reference::Element {
            id: rect_id(1),
            part: None,
        },
        anchor: Anchor::Right,
        dx: px(10),
        dy: px(-5),
        held: None,
    });
    let out = resolve(vec![
        rect(1, at(0, 0), 100, 100),
        rect(2, placement, 20, 10),
    ]);
    assert_close(
        out.bounds_of(&rect_id(2)).unwrap(),
        (110.0, 40.0, 20.0, 10.0),
    );
}

#[test]
fn a_relation_to_the_slide() {
    let placement = Placement::Relative(Relative {
        own_anchor: Anchor::Center,
        reference: Reference::Slide,
        anchor: Anchor::Center,
        dx: Coord::ZERO,
        dy: Coord::ZERO,
        held: None,
    });
    let out = resolve(vec![rect(1, placement, 100, 100)]);
    assert_close(
        out.bounds_of(&rect_id(1)).unwrap(),
        (910.0, 490.0, 100.0, 100.0),
    );
}

#[test]
fn a_chain_of_relations_resolves_in_any_order() {
    let out = resolve(vec![
        rect(3, relation(Anchor::Left, rect_id(2), Anchor::Right), 10, 10),
        rect(2, relation(Anchor::Left, rect_id(1), Anchor::Right), 10, 10),
        rect(1, at(0, 0), 10, 10),
    ]);
    assert_eq!(out.bounds_of(&rect_id(3)).unwrap().x, 20.0);
}

#[test]
fn tags_and_lines_narrow_a_reference() {
    let text = Element::new(
        ElementId::new("text", 1),
        at(100, 100),
        ElementKind::Text(Text::new("x", ff2_core::TextStyle::builtin_text())),
    );
    let relation_to_part = |anchor, part| {
        Placement::Relative(Relative {
            own_anchor: Anchor::TopLeft,
            reference: Reference::Element {
                id: ElementId::new("text", 1),
                part: Some(part),
            },
            anchor,
            dx: Coord::ZERO,
            dy: Coord::ZERO,
            held: None,
        })
    };
    let out = resolve(vec![
        text,
        rect(
            1,
            relation_to_part(Anchor::Right, Part::Tag("who".to_string())),
            2,
            2,
        ),
        rect(
            2,
            relation_to_part(Anchor::Baseline, Part::Tag("who".to_string())),
            2,
            2,
        ),
        rect(3, relation_to_part(Anchor::Bottom, Part::Lines(1, 1)), 2, 2),
    ]);
    assert_close(
        out.bounds_of(&rect_id(1)).unwrap(),
        (180.0, 160.0, 2.0, 2.0),
    );
    assert_close(
        out.bounds_of(&rect_id(2)).unwrap(),
        (150.0, 170.0, 2.0, 2.0),
    );
    assert_close(
        out.bounds_of(&rect_id(3)).unwrap(),
        (200.0, 140.0, 2.0, 2.0),
    );
}

#[test]
fn a_missing_tag_warns_and_uses_the_whole_element() {
    let text = Element::new(
        ElementId::new("text", 1),
        at(100, 100),
        ElementKind::Text(Text::new("x", ff2_core::TextStyle::builtin_text())),
    );
    let placement = Placement::Relative(Relative {
        own_anchor: Anchor::TopLeft,
        reference: Reference::Element {
            id: ElementId::new("text", 1),
            part: Some(Part::Tag("nope".to_string())),
        },
        anchor: Anchor::TopLeft,
        dx: Coord::ZERO,
        dy: Coord::ZERO,
        held: None,
    });
    let out = resolve(vec![text, rect(1, placement, 2, 2)]);
    assert_eq!(out.bounds_of(&rect_id(1)).unwrap().x, 100.0);
    assert!(out.diagnostics.contains(&Diagnostic::MissingTag {
        element: ElementId::new("text", 1),
        tag: "nope".to_string(),
    }));
}

#[test]
fn diagnostics_are_reported_once() {
    let text = |n| {
        Element::new(
            ElementId::new("text", n),
            at(0, 0),
            ElementKind::Text(Text::new("x", ff2_core::TextStyle::builtin_text())),
        )
    };
    let out = resolve(vec![text(1), text(2)]);
    assert_eq!(
        out.diagnostics,
        vec![Diagnostic::MissingFont {
            element: None,
            font: "Nope".to_string()
        }]
    );
}

#[test]
fn children_sit_inside_a_translated_group() {
    let out = resolve(vec![group(
        1,
        at(100, 200),
        Transform::identity(),
        vec![rect(1, at(10, 20), 30, 40)],
    )]);
    assert_close(
        out.bounds_of(&rect_id(1)).unwrap(),
        (110.0, 220.0, 30.0, 40.0),
    );
    assert_close(
        out.bounds_of(&group_id(1)).unwrap(),
        (110.0, 220.0, 30.0, 40.0),
    );
}

#[test]
fn group_bounds_cover_all_children() {
    let out = resolve(vec![group(
        1,
        at(0, 0),
        Transform::identity(),
        vec![rect(1, at(10, 10), 10, 10), rect(2, at(100, 50), 20, 20)],
    )]);
    assert_close(
        out.bounds_of(&group_id(1)).unwrap(),
        (10.0, 10.0, 110.0, 60.0),
    );
}

#[test]
fn scale_keeps_the_center_of_the_group() {
    let scaled = Transform::new(
        Ratio::from_f64(2.0).unwrap(),
        Ratio::from_f64(2.0).unwrap(),
        Coord::ZERO,
        Ratio::ONE,
    );
    let out = resolve(vec![group(
        1,
        at(0, 0),
        scaled,
        vec![rect(1, at(100, 100), 100, 50)],
    )]);
    assert_close(
        out.bounds_of(&rect_id(1)).unwrap(),
        (50.0, 75.0, 200.0, 100.0),
    );
}

#[test]
fn rotation_turns_about_the_center_of_the_group() {
    let turned = Transform::new(Ratio::ONE, Ratio::ONE, px(90), Ratio::ONE);
    let out = resolve(vec![group(
        1,
        at(0, 0),
        turned,
        vec![rect(1, at(100, 100), 100, 50)],
    )]);
    assert_close(
        out.bounds_of(&rect_id(1)).unwrap(),
        (125.0, 75.0, 50.0, 100.0),
    );
}

#[test]
fn a_relation_to_a_rotated_group_uses_its_bounds_on_the_slide() {
    let turned = Transform::new(Ratio::ONE, Ratio::ONE, px(90), Ratio::ONE);
    let out = resolve(vec![
        group(1, at(0, 0), turned, vec![rect(1, at(100, 100), 100, 50)]),
        rect(
            2,
            relation(Anchor::Left, group_id(1), Anchor::Right),
            10,
            10,
        ),
    ]);
    assert_close(
        out.bounds_of(&rect_id(2)).unwrap(),
        (175.0, 120.0, 10.0, 10.0),
    );
}

#[test]
fn opacity_multiplies_down_the_tree() {
    let half = || {
        Transform::new(
            Ratio::ONE,
            Ratio::ONE,
            Coord::ZERO,
            Ratio::from_f64(0.5).unwrap(),
        )
    };
    let out = resolve(vec![group(
        1,
        at(0, 0),
        half(),
        vec![group(2, at(0, 0), half(), vec![rect(1, at(0, 0), 10, 10)])],
    )]);
    assert_eq!(out.get(&rect_id(1)).unwrap().opacity, 0.25);
}

#[test]
fn painting_order_is_depth_first() {
    let out = resolve(vec![
        group(
            1,
            at(0, 0),
            Transform::identity(),
            vec![rect(1, at(0, 0), 1, 1)],
        ),
        rect(2, at(0, 0), 1, 1),
    ]);
    let order: Vec<&str> = out.elements.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(order, ["group1", "rect1", "rect2"]);
    assert_eq!(out.get(&rect_id(1)).unwrap().outermost, group_id(1));
}

#[test]
fn a_child_related_to_a_sibling_is_not_a_cycle() {
    let turned = Transform::new(Ratio::ONE, Ratio::ONE, px(45), Ratio::ONE);
    let out = resolve(vec![group(
        1,
        at(100, 0),
        turned,
        vec![
            rect(1, at(0, 0), 10, 10),
            rect(2, relation(Anchor::Left, rect_id(1), Anchor::Right), 10, 10),
        ],
    )]);
    assert!(out.get(&rect_id(2)).is_some());
}

#[test]
fn a_child_related_to_its_own_unsized_group_is_refused_with_the_fix() {
    let invalid = scene(vec![group(
        1,
        at(0, 0),
        Transform::identity(),
        vec![rect(
            1,
            relation(Anchor::Left, group_id(1), Anchor::Right),
            10,
            10,
        )],
    )]);
    assert_eq!(
        invalid.validate(),
        Err(OpError::NeedsFixedSize("group1".to_string()))
    );
}

#[test]
fn a_child_of_a_plain_group_may_relate_to_something_outside() {
    let out = resolve(vec![
        rect(1, at(500, 500), 100, 100),
        group(
            1,
            at(100, 100),
            Transform::identity(),
            vec![rect(
                2,
                relation(Anchor::Left, rect_id(1), Anchor::Right),
                10,
                10,
            )],
        ),
    ]);
    assert_close(
        out.bounds_of(&rect_id(2)).unwrap(),
        (600.0, 545.0, 10.0, 10.0),
    );
}

#[test]
fn a_direct_cycle_is_refused_during_apply() {
    let mut document = Document::new(
        Settings::default(),
        vec![scene(vec![
            rect(1, at(0, 0), 10, 10),
            rect(2, relation(Anchor::Left, rect_id(1), Anchor::Right), 10, 10),
        ])],
    )
    .unwrap();
    let before = document.clone();
    let result = document.apply(Op::SetPlacement {
        scene: SceneId::parse("abc").unwrap(),
        id: rect_id(1),
        placement: relation(Anchor::Left, rect_id(2), Anchor::Right),
    });
    assert!(matches!(result, Err(OpError::ReferenceCycle(_))));
    assert_eq!(document, before);
}

#[test]
fn making_a_group_automatic_is_refused_when_it_closes_a_cycle() {
    // rect3 follows rect2 inside group2, so group1's size depends on where rect2 is; centering
    // group1 would make rect2's position depend on group1's size.
    let mut document = Document::new(
        Settings::default(),
        vec![scene(vec![group(
            1,
            at(0, 0),
            Transform::identity(),
            vec![
                rect(3, relation(Anchor::Left, rect_id(2), Anchor::Center), 1, 1),
                group(
                    2,
                    at(5, 5),
                    Transform::identity(),
                    vec![rect(2, at(2, 2), 2, 2)],
                ),
            ],
        )])],
    )
    .unwrap();
    let before = document.clone();
    let result = document.apply(Op::SetPlacement {
        scene: SceneId::parse("abc").unwrap(),
        id: group_id(1),
        placement: Placement::Auto { align: None },
    });
    assert!(
        matches!(result, Err(OpError::ReferenceCycle(_))),
        "{result:?}"
    );
    assert_eq!(document, before);
}

#[test]
fn a_very_long_chain_is_refused_instead_of_overflowing() {
    // Each element depends on the next, so resolving the first walks the whole chain.
    let mut elements: Vec<Element> = (0..5000)
        .map(|n| {
            rect(
                n,
                relation(Anchor::Left, rect_id(n + 1), Anchor::Right),
                1,
                1,
            )
        })
        .collect();
    elements.push(rect(5000, at(0, 0), 1, 1));
    assert!(scene(elements).validate().is_err());
}

#[test]
fn removing_a_referenced_element_is_refused() {
    let mut document = Document::new(
        Settings::default(),
        vec![scene(vec![
            rect(1, at(0, 0), 10, 10),
            rect(2, relation(Anchor::Left, rect_id(1), Anchor::Right), 10, 10),
        ])],
    )
    .unwrap();
    let result = document.apply(Op::RemoveElement {
        scene: SceneId::parse("abc").unwrap(),
        id: rect_id(1),
    });
    assert!(matches!(result, Err(OpError::StillReferenced(..))));
}

fn run(direction: ff2_core::Direction, align: ff2_core::Ratio, children: Vec<Element>) -> Element {
    Element::new(
        ElementId::new("column", 1),
        at(100, 100),
        ElementKind::Group(ff2_core::Group::run(direction, align, px(10), true)),
    )
    .with_children(children)
}

#[test]
fn a_column_lays_out_its_children() {
    let out = resolve(vec![run(
        ff2_core::Direction::Column,
        ff2_core::Ratio::from_ten_thousandths(5000),
        vec![rect(1, at(999, 999), 100, 20), rect(2, at(0, 0), 40, 30)],
    )]);
    assert_close(
        out.bounds_of(&rect_id(1)).unwrap(),
        (100.0, 100.0, 100.0, 20.0),
    );
    assert_close(
        out.bounds_of(&rect_id(2)).unwrap(),
        (130.0, 130.0, 40.0, 30.0),
    );
    assert_close(
        out.bounds_of(&ElementId::new("column", 1)).unwrap(),
        (100.0, 100.0, 100.0, 60.0),
    );
}

#[test]
fn a_row_aligns_to_the_end() {
    let out = resolve(vec![run(
        ff2_core::Direction::Row,
        ff2_core::Ratio::from_ten_thousandths(10000),
        vec![rect(1, at(0, 0), 10, 50), rect(2, at(0, 0), 10, 20)],
    )]);
    assert_close(
        out.bounds_of(&rect_id(2)).unwrap(),
        (120.0, 130.0, 10.0, 20.0),
    );
}

#[test]
fn hit_tests_return_the_group_for_select_and_the_leaf_for_double_click() {
    let out = resolve(vec![group(
        1,
        at(0, 0),
        Transform::identity(),
        vec![rect(1, at(0, 0), 10, 10)],
    )]);
    assert_eq!(out.hit_test(5.0, 5.0, &Fake), Some(&group_id(1)));
    assert_eq!(out.hit_leaf(5.0, 5.0, &Fake), Some(&rect_id(1)));
    assert_eq!(out.hit_test(50.0, 50.0, &Fake), None);
}

#[test]
fn hit_tests_follow_rotation() {
    let turned = Transform::new(Ratio::ONE, Ratio::ONE, px(90), Ratio::ONE);
    let out = resolve(vec![group(
        1,
        at(0, 0),
        turned,
        vec![rect(1, at(100, 100), 100, 20)],
    )]);
    // Turned by 90 degrees about (150, 110), so the bar is now vertical.
    assert!(out.hit_test(150.0, 70.0, &Fake).is_some());
    assert!(out.hit_test(110.0, 110.0, &Fake).is_none());
}

#[test]
fn an_ellipse_is_hit_inside_its_curve_only() {
    let out = resolve(vec![Element::new(
        ElementId::new("ellipse", 1),
        at(0, 0),
        ElementKind::Ellipse(Ellipse::new((px(100), px(100)), None, None)),
    )]);
    assert!(out.hit_test(50.0, 50.0, &Fake).is_some());
    assert!(out.hit_test(2.0, 2.0, &Fake).is_none());
}

#[test]
fn a_line_is_hit_within_six_pixels() {
    let out = resolve(vec![Element::new(
        ElementId::new("line", 1),
        at(0, 100),
        ElementKind::Path(Path::line((px(100), px(0)), stroke(2))),
    )]);
    assert!(out.hit_test(50.0, 105.5, &Fake).is_some());
    assert!(out.hit_test(50.0, 107.0, &Fake).is_none());
}

#[test]
fn an_image_keeps_its_aspect_with_one_side_set() {
    let image = |w, h, path: &str| {
        Element::new(
            ElementId::new("img", 1),
            at(0, 0),
            ElementKind::Image(Image::new(path, w, h)),
        )
    };
    let bounds = |e: Element| {
        resolve(vec![e])
            .bounds_of(&ElementId::new("img", 1))
            .unwrap()
    };
    assert_close(
        bounds(image(None, None, "found.png")),
        (0.0, 0.0, 64.0, 48.0),
    );
    assert_close(
        bounds(image(Some(px(128)), None, "found.png")),
        (0.0, 0.0, 128.0, 96.0),
    );
    assert_close(
        bounds(image(None, None, "gone.png")),
        (0.0, 0.0, 400.0, 300.0),
    );
}

#[test]
fn a_missing_image_is_reported() {
    let out = resolve(vec![Element::new(
        ElementId::new("img", 1),
        at(0, 0),
        ElementKind::Image(Image::new("gone.png", None, None)),
    )]);
    assert_eq!(
        out.diagnostics,
        vec![Diagnostic::MissingImage {
            path: "gone.png".to_string(),
            reason: "no such file".to_string(),
        }]
    );
}

#[test]
fn a_line_going_backwards_has_positive_bounds() {
    let out = resolve(vec![Element::new(
        ElementId::new("line", 1),
        at(100, 100),
        ElementKind::Path(Path::line((px(-50), px(-20)), stroke(2))),
    )]);
    assert_close(
        out.bounds_of(&ElementId::new("line", 1)).unwrap(),
        (50.0, 80.0, 50.0, 20.0),
    );
}

#[test]
fn painted_bounds_include_the_text_margin_and_rotation() {
    let text = Element::new(
        ElementId::new("text", 1),
        at(100, 100),
        ElementKind::Text(Text::new("x", ff2_core::TextStyle::builtin_text())),
    );
    let out = resolve(vec![text]);
    assert_close(
        out.get(&ElementId::new("text", 1)).unwrap().painted,
        (92.0, 92.0, 216.0, 96.0),
    );
}

#[test]
fn a_group_change_marks_its_children_as_changed() {
    let with_opacity = |o: f64| {
        resolve(vec![group(
            1,
            at(0, 0),
            Transform::new(
                Ratio::ONE,
                Ratio::ONE,
                Coord::ZERO,
                Ratio::from_f64(o).unwrap(),
            ),
            vec![rect(1, at(10, 10), 10, 10)],
        )])
    };
    let area = with_opacity(0.5).changed_area(&with_opacity(1.0)).unwrap();
    assert_close(area, (10.0, 10.0, 10.0, 10.0));
    assert!(with_opacity(1.0).changed_area(&with_opacity(1.0)).is_none());
}

#[test]
fn delta_conversion_undoes_the_parent_transform() {
    let doubled = Transform::new(
        Ratio::from_f64(2.0).unwrap(),
        Ratio::from_f64(2.0).unwrap(),
        Coord::ZERO,
        Ratio::ONE,
    );
    let out = resolve(vec![group(
        1,
        at(0, 0),
        doubled,
        vec![rect(1, at(0, 0), 10, 10)],
    )]);
    assert_eq!(out.delta_to_parent(&rect_id(1), 10.0, 20.0), (5.0, 10.0));
}

#[test]
fn a_stored_pivot_keeps_a_group_steady_when_a_child_moves() {
    let turned = || {
        Transform::new(
            Ratio::from_f64(2.0).unwrap(),
            Ratio::from_f64(2.0).unwrap(),
            Coord::ZERO,
            Ratio::ONE,
        )
        .with_pivot(px(250), px(200))
    };
    let with_first_at = |x| {
        resolve(vec![group(
            1,
            at(0, 0),
            turned(),
            vec![
                rect(1, at(x, 100), 100, 100),
                rect(2, at(300, 200), 100, 100),
            ],
        )])
    };
    let before = with_first_at(100);
    let after = with_first_at(120);
    assert_eq!(after.bounds_of(&rect_id(2)), before.bounds_of(&rect_id(2)));
    assert_close(
        after.bounds_of(&rect_id(1)).unwrap(),
        (-10.0, 0.0, 200.0, 200.0),
    );
}

#[test]
fn with_a_stored_pivot_a_child_of_a_turned_group_may_relate_outside() {
    let turned =
        Transform::new(Ratio::ONE, Ratio::ONE, px(90), Ratio::ONE).with_pivot(px(0), px(0));
    let out = resolve(vec![
        rect(1, at(500, 500), 100, 100),
        group(
            1,
            at(0, 0),
            turned,
            vec![rect(
                2,
                relation(Anchor::Left, rect_id(1), Anchor::Right),
                10,
                10,
            )],
        ),
    ]);
    assert!(out.get(&rect_id(2)).is_some());
}

#[test]
fn a_column_aligns_to_start() {
    let out = resolve(vec![run(
        ff2_core::Direction::Column,
        ff2_core::Ratio::from_ten_thousandths(0),
        vec![rect(1, at(0, 0), 100, 20), rect(2, at(0, 0), 40, 30)],
    )]);
    assert_close(
        out.bounds_of(&rect_id(2)).unwrap(),
        (100.0, 130.0, 40.0, 30.0),
    );
}

#[test]
fn a_row_centers_across_its_axis() {
    let out = resolve(vec![run(
        ff2_core::Direction::Row,
        ff2_core::Ratio::from_ten_thousandths(5000),
        vec![rect(1, at(0, 0), 10, 50), rect(2, at(0, 0), 10, 20)],
    )]);
    assert_close(
        out.bounds_of(&rect_id(2)).unwrap(),
        (120.0, 115.0, 10.0, 20.0),
    );
}

#[test]
fn a_run_without_children_has_no_size() {
    let out = resolve(vec![run(
        ff2_core::Direction::Row,
        ff2_core::Ratio::from_ten_thousandths(0),
        vec![],
    )]);
    assert_close(
        out.bounds_of(&ElementId::new("column", 1)).unwrap(),
        (100.0, 100.0, 0.0, 0.0),
    );
}

#[test]
fn rows_and_columns_nest() {
    let inner = Element::new(
        ElementId::new("column", 2),
        at(0, 0),
        ElementKind::Group(ff2_core::Group::run(
            ff2_core::Direction::Row,
            ff2_core::Ratio::from_ten_thousandths(0),
            px(5),
            true,
        )),
    )
    .with_children(vec![rect(1, at(0, 0), 10, 10), rect(2, at(0, 0), 10, 10)]);
    let out = resolve(vec![run(
        ff2_core::Direction::Column,
        ff2_core::Ratio::from_ten_thousandths(0),
        vec![inner, rect(3, at(0, 0), 10, 10)],
    )]);
    assert_close(
        out.bounds_of(&rect_id(2)).unwrap(),
        (115.0, 100.0, 10.0, 10.0),
    );
    assert_close(
        out.bounds_of(&rect_id(3)).unwrap(),
        (100.0, 120.0, 10.0, 10.0),
    );
}

fn moved_rects(pairs: &[(u64, i32, i32)]) -> Vec<Bounds> {
    let before = resolve(
        pairs
            .iter()
            .map(|(n, _, _)| rect(*n, at(0, 0), 10, 10))
            .collect(),
    );
    let after = resolve(
        pairs
            .iter()
            .map(|(n, x, y)| rect(*n, at(*x, *y), 10, 10))
            .collect(),
    );
    after.changed_areas(&before)
}

#[test]
fn far_apart_changes_stay_separate() {
    let before = resolve(vec![
        rect(1, at(0, 0), 10, 10),
        rect(2, at(1000, 1000), 10, 10),
    ]);
    let after = resolve(vec![
        rect(1, at(5, 0), 10, 10),
        rect(2, at(1005, 1000), 10, 10),
    ]);
    assert_eq!(after.changed_areas(&before).len(), 2);
    assert!(after.changed_area(&before).unwrap().w > 1000.0);
}

#[test]
fn changed_rectangles_are_limited() {
    let pairs: Vec<(u64, i32, i32)> = (1..=30).map(|n| (n, n as i32 * 60, 500)).collect();
    assert!(moved_rects(&pairs).len() <= ff2_core::eval::MAX_CHANGED_RECTS);
}

#[test]
fn overlapping_changes_are_joined() {
    let before = resolve(vec![rect(1, at(0, 0), 100, 100)]);
    let after = resolve(vec![rect(1, at(10, 0), 100, 100)]);
    let areas = after.changed_areas(&before);
    assert_eq!(areas.len(), 1);
}

fn image(n: u64, path: &str, placement: Placement, size: Option<(i32, i32)>) -> Element {
    Element::new(
        ElementId::new("img", n),
        placement,
        ElementKind::Image(ff2_core::model::Image::new(
            path,
            size.map(|(w, _)| px(w)),
            size.map(|(_, h)| px(h)),
        )),
    )
}

#[test]
fn a_click_passes_through_transparent_image_pixels_to_what_is_below() {
    let out = resolve(vec![
        rect(1, at(0, 0), 200, 200),
        image(1, "half.png", at(0, 0), Some((128, 96))),
    ]);
    // The painted left half hits the image, the right half reaches the rectangle.
    assert_eq!(
        out.hit_test(20.0, 20.0, &Fake),
        Some(&ElementId::new("img", 1))
    );
    assert_eq!(out.hit_test(100.0, 20.0, &Fake), Some(&rect_id(1)));
    assert_eq!(out.hit_leaf(100.0, 20.0, &Fake), Some(&rect_id(1)));
}

#[test]
fn an_image_in_a_group_and_turned_still_uses_its_pixels() {
    let turned = Transform::new(Ratio::ONE, Ratio::ONE, px(180), Ratio::ONE);
    let out = resolve(vec![group(
        1,
        at(0, 0),
        turned,
        vec![image(1, "half.png", at(0, 0), Some((128, 96)))],
    )]);
    // Turned half a circle, the painted half is now on the right.
    assert_eq!(
        out.hit_leaf(100.0, 20.0, &Fake),
        Some(&ElementId::new("img", 1))
    );
    assert_eq!(out.hit_test(100.0, 20.0, &Fake), Some(&group_id(1)));
    assert_eq!(out.hit_leaf(20.0, 20.0, &Fake), None);
}

#[test]
fn an_image_without_pixels_at_hand_is_hit_everywhere_inside() {
    let out = resolve(vec![image(1, "found.png", at(0, 0), None)]);
    assert!(out.hit_test(60.0, 40.0, &Fake).is_some());
    let missing = resolve(vec![image(2, "missing.png", at(0, 0), Some((50, 50)))]);
    assert!(
        missing.hit_test(40.0, 40.0, &Fake).is_some(),
        "the placeholder stays clickable"
    );
}

fn fraction(x: f64, y: f64) -> Anchor {
    Anchor::Fraction(Ratio::from_f64(x).unwrap(), Ratio::from_f64(y).unwrap())
}

#[test]
fn fraction_anchors_match_named_ones_and_interpolate() {
    // The target spans x 100..300 and y 100..200. The element is 20 by 10.
    let cases = [
        (fraction(0.0, 0.0), (100.0, 100.0)),
        (fraction(0.5, 0.5), (200.0, 150.0)),
        (fraction(1.0, 1.0), (300.0, 200.0)),
        (fraction(0.25, 0.1), (150.0, 110.0)),
    ];
    for (anchor, (x, y)) in cases {
        let out = resolve(vec![
            rect(1, at(100, 100), 200, 100),
            rect(2, relation(Anchor::TopLeft, rect_id(1), anchor), 20, 10),
        ]);
        assert_close(out.bounds_of(&rect_id(2)).unwrap(), (x, y, 20.0, 10.0));
    }
    // As an own anchor: the element's quarter point lands on the target's.
    let out = resolve(vec![
        rect(1, at(100, 100), 200, 100),
        rect(
            2,
            relation(fraction(0.25, 0.0), rect_id(1), fraction(0.25, 0.0)),
            20,
            10,
        ),
    ]);
    assert_close(
        out.bounds_of(&rect_id(2)).unwrap(),
        (145.0, 100.0, 20.0, 10.0),
    );
}

#[test]
fn a_fraction_anchor_is_stored_as_a_pair() {
    let text = serde_json::to_string(&fraction(0.25, 1.0)).unwrap();
    assert_eq!(text, r#"{"fraction":[0.25,1]}"#);
    let back: Anchor = serde_json::from_str(&text).unwrap();
    assert_eq!(back, fraction(0.25, 1.0));
}

// ---- Feature 011, US1: automatic placement ------------------------------------------------

fn auto() -> Placement {
    Placement::Auto { align: None }
}

fn auto_at(x: f64, y: f64) -> Placement {
    Placement::Auto {
        align: Some((Ratio::from_f64(x).unwrap(), Ratio::from_f64(y).unwrap())),
    }
}

fn column(n: u64, placement: Placement, gap: i32, children: Vec<Element>) -> Element {
    Element::new(
        ElementId::new("column", n),
        placement,
        ElementKind::Group(Group::run(
            ff2_core::Direction::Column,
            Ratio::from_ten_thousandths(5000),
            px(gap),
            true,
        )),
    )
    .with_children(children)
}

#[test]
fn a_top_level_automatic_element_is_centered_on_the_slide() {
    let out = resolve(vec![rect(1, auto(), 100, 50)]);
    assert_close(
        out.bounds_of(&rect_id(1)).unwrap(),
        (910.0, 515.0, 100.0, 50.0),
    );
}

#[test]
fn an_own_alignment_places_it_by_fractions_of_the_slide() {
    let out = resolve(vec![rect(1, auto_at(0.0, 1.0), 100, 50)]);
    assert_close(
        out.bounds_of(&rect_id(1)).unwrap(),
        (0.0, 1030.0, 100.0, 50.0),
    );
}

#[test]
fn an_automatic_column_is_centered_and_stays_centered_when_a_child_grows() {
    let children = |w: i32| vec![rect(1, auto(), w, 80), rect(2, auto(), 100, 80)];
    let out = resolve(vec![column(1, auto(), 20, children(200))]);
    assert_close(
        out.bounds_of(&ElementId::new("column", 1)).unwrap(),
        (860.0, 450.0, 200.0, 180.0),
    );
    assert_close(
        out.bounds_of(&rect_id(1)).unwrap(),
        (860.0, 450.0, 200.0, 80.0),
    );
    assert_close(
        out.bounds_of(&rect_id(2)).unwrap(),
        (910.0, 550.0, 100.0, 80.0),
    );
    let out = resolve(vec![column(1, auto(), 20, children(600))]);
    assert_close(
        out.bounds_of(&ElementId::new("column", 1)).unwrap(),
        (660.0, 450.0, 600.0, 180.0),
    );
}

#[test]
fn a_free_groups_automatic_child_sits_at_the_groups_alignment() {
    let group = Element::new(
        group_id(1),
        at(100, 100),
        ElementKind::Group(Group::default()),
    )
    .with_children(vec![rect(1, at(0, 0), 400, 200), rect(2, auto(), 100, 50)]);
    let out = resolve(vec![group]);
    assert_close(
        out.bounds_of(&rect_id(2)).unwrap(),
        (250.0, 175.0, 100.0, 50.0),
    );
    assert_close(
        out.bounds_of(&group_id(1)).unwrap(),
        (100.0, 100.0, 400.0, 200.0),
    );
}

#[test]
fn a_childs_own_alignment_overrides_the_cross_axis_of_a_column() {
    let out = resolve(vec![column(
        1,
        at(0, 0),
        0,
        vec![
            rect(1, at(0, 0), 200, 10),
            rect(2, auto_at(1.0, 0.0), 50, 10),
        ],
    )]);
    assert_close(
        out.bounds_of(&rect_id(2)).unwrap(),
        (150.0, 10.0, 50.0, 10.0),
    );
}

// ---- Feature 011, US2: sized groups, padding and overlays ---------------------------------

fn sized(w: Option<i32>, h: Option<i32>, padding: i32) -> Group {
    Group::default()
        .with_size(w.map(|v| px(v).into()), h.map(|v| px(v).into()))
        .with_padding(px(padding))
}

#[test]
fn a_sized_groups_box_does_not_depend_on_its_children() {
    let group = Element::new(
        group_id(1),
        at(100, 100),
        ElementKind::Group(sized(Some(800), Some(400), 0)),
    )
    .with_children(vec![rect(1, at(-50, 20), 2000, 10)]);
    let out = resolve(vec![group]);
    assert_close(
        out.bounds_of(&group_id(1)).unwrap(),
        (100.0, 100.0, 800.0, 400.0),
    );
}

#[test]
fn automatic_children_align_inside_the_padded_box() {
    let card = |align: (f64, f64)| {
        let group = sized(Some(800), Some(400), 40).with_align((
            Ratio::from_f64(align.0).unwrap(),
            Ratio::from_f64(align.1).unwrap(),
        ));
        Element::new(group_id(1), at(100, 100), ElementKind::Group(group))
            .with_children(vec![rect(1, auto(), 100, 50)])
    };
    let out = resolve(vec![card((0.5, 0.5))]);
    assert_close(
        out.bounds_of(&rect_id(1)).unwrap(),
        (450.0, 275.0, 100.0, 50.0),
    );
    let out = resolve(vec![card((0.0, 0.0))]);
    assert_close(
        out.bounds_of(&rect_id(1)).unwrap(),
        (140.0, 140.0, 100.0, 50.0),
    );
    let out = resolve(vec![card((1.0, 1.0))]);
    assert_close(
        out.bounds_of(&rect_id(1)).unwrap(),
        (760.0, 410.0, 100.0, 50.0),
    );
}

#[test]
fn an_unsized_group_overlays_its_automatic_children() {
    // Explicit rect at (0, 0) 300 × 100; automatic ones 200 × 50 and 100 × 150 overlay on top.
    let group = Element::new(
        group_id(1),
        at(10, 10),
        ElementKind::Group(sized(None, None, 10)),
    )
    .with_children(vec![
        rect(1, at(0, 0), 300, 100),
        rect(2, auto(), 200, 50),
        rect(3, auto(), 100, 150),
    ]);
    let out = resolve(vec![group]);
    // Content box: (0, 0, 300, 150); with padding 10 the group is 320 × 170 around it.
    assert_close(
        out.bounds_of(&group_id(1)).unwrap(),
        (0.0, 0.0, 320.0, 170.0),
    );
    assert_close(
        out.bounds_of(&rect_id(2)).unwrap(),
        (60.0, 60.0, 200.0, 50.0),
    );
    assert_close(
        out.bounds_of(&rect_id(3)).unwrap(),
        (110.0, 10.0, 100.0, 150.0),
    );
}

#[test]
fn a_sized_column_starts_at_the_top_and_centers_across() {
    let column = Group::run(
        ff2_core::Direction::Column,
        Ratio::from_ten_thousandths(5000),
        px(10),
        true,
    )
    .with_align((Ratio::from_ten_thousandths(5000), Ratio::ZERO))
    .with_size(Some(px(600).into()), Some(px(900).into()));
    let element = Element::new(
        ElementId::new("column", 1),
        at(0, 0),
        ElementKind::Group(column),
    )
    .with_children(vec![
        rect(1, at(0, 0), 200, 100),
        rect(2, at(0, 0), 100, 100),
    ]);
    let out = resolve(vec![element]);
    assert_close(
        out.bounds_of(&rect_id(1)).unwrap(),
        (200.0, 0.0, 200.0, 100.0),
    );
    assert_close(
        out.bounds_of(&rect_id(2)).unwrap(),
        (250.0, 110.0, 100.0, 100.0),
    );
    let bottom = Group::run(ff2_core::Direction::Column, Ratio::ZERO, px(10), true)
        .with_align((Ratio::ZERO, Ratio::ONE))
        .with_size(None, Some(px(900).into()));
    let element = Element::new(
        ElementId::new("column", 1),
        at(0, 0),
        ElementKind::Group(bottom),
    )
    .with_children(vec![
        rect(1, at(0, 0), 200, 100),
        rect(2, at(0, 0), 100, 100),
    ]);
    let out = resolve(vec![element]);
    assert_close(
        out.bounds_of(&rect_id(2)).unwrap(),
        (0.0, 800.0, 100.0, 100.0),
    );
    assert_close(
        out.bounds_of(&ElementId::new("column", 1)).unwrap(),
        (0.0, 0.0, 200.0, 900.0),
    );
}

#[test]
fn a_group_sized_on_one_axis_grows_on_the_other() {
    let group = Element::new(
        group_id(1),
        at(0, 0),
        ElementKind::Group(sized(Some(500), None, 0)),
    )
    .with_children(vec![rect(1, auto(), 100, 300)]);
    let out = resolve(vec![group]);
    assert_close(
        out.bounds_of(&group_id(1)).unwrap(),
        (0.0, 0.0, 500.0, 300.0),
    );
    assert_close(
        out.bounds_of(&rect_id(1)).unwrap(),
        (200.0, 0.0, 100.0, 300.0),
    );
}

// ---- Feature 011, US3: relative sizes -------------------------------------------------------

fn rel(fraction: f64, offset: i32) -> ff2_core::Length {
    ff2_core::Length::Rel {
        fraction: Ratio::from_f64(fraction).unwrap(),
        offset: px(offset),
    }
}

fn rel_rect(n: u64, placement: Placement, w: ff2_core::Length, h: ff2_core::Length) -> Element {
    Element::new(
        rect_id(n),
        placement,
        ElementKind::Rect(Rect::new(
            (w, h),
            Color::from_rgba8(1, 2, 3, 255),
            None,
            Coord::ZERO,
        )),
    )
}

#[test]
fn relative_sizes_fill_a_sized_groups_content_box() {
    let group = Element::new(
        group_id(1),
        at(100, 100),
        ElementKind::Group(sized(Some(600), Some(300), 20)),
    )
    .with_children(vec![
        rel_rect(1, auto(), rel(1.0, 0), rel(1.0, 0)),
        rel_rect(2, auto(), rel(0.5, 0), rel(1.0, -40)),
    ]);
    let out = resolve(vec![group]);
    assert_close(
        out.bounds_of(&rect_id(1)).unwrap(),
        (120.0, 120.0, 560.0, 260.0),
    );
    assert_close(
        out.bounds_of(&rect_id(2)).unwrap(),
        (260.0, 140.0, 280.0, 220.0),
    );
}

#[test]
fn a_fill_background_hugs_the_other_children_plus_padding() {
    let group = Element::new(
        group_id(1),
        at(0, 0),
        ElementKind::Group(sized(None, None, 20)),
    )
    .with_children(vec![
        rel_rect(1, auto(), rel(1.0, 0), rel(1.0, 0)),
        rect(2, auto(), 200, 80),
    ]);
    let out = resolve(vec![group]);
    assert_close(
        out.bounds_of(&group_id(1)).unwrap(),
        (-20.0, -20.0, 240.0, 120.0),
    );
    assert_close(out.bounds_of(&rect_id(1)).unwrap(), (0.0, 0.0, 200.0, 80.0));
}

#[test]
fn top_level_relative_sizes_use_the_slide() {
    let out = resolve(vec![rel_rect(1, at(0, 0), rel(0.5, 0), rel(0.25, 10))]);
    assert_close(
        out.bounds_of(&rect_id(1)).unwrap(),
        (0.0, 0.0, 960.0, 280.0),
    );
}

#[test]
fn a_relative_size_of_nothing_is_reported() {
    let out = resolve(vec![rel_rect(1, at(0, 0), rel(0.0, 0), rel(1.0, 0))]);
    assert!(
        out.diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::EmptySize { .. }))
    );
}

#[test]
fn a_column_stretches_relative_widths_to_its_widest_child() {
    let column = Element::new(
        ElementId::new("column", 1),
        at(0, 0),
        ElementKind::Group(Group::run(
            ff2_core::Direction::Column,
            Ratio::ZERO,
            px(0),
            true,
        )),
    )
    .with_children(vec![
        rect(1, at(0, 0), 300, 20),
        rel_rect(2, at(0, 0), rel(1.0, 0), px(10).into()),
    ]);
    let out = resolve(vec![column]);
    assert_close(
        out.bounds_of(&rect_id(2)).unwrap(),
        (0.0, 20.0, 300.0, 10.0),
    );
}

// Feature 015: project colors resolve in the evaluator.

const NAMED_SCENE: &str = r##"{
  "schema_version": 6,
  "id": "named",
  "background": "muted",
  "elements": [
    {"id": "rect1", "kind": "rect", "x": 0, "y": 0, "w": 10, "h": 10, "fill": "accent",
     "corner_radius": 0,
     "tracks": {"stroke_color": [
       {"seg": "s1", "at": 0, "v": "accent", "ease": "linear"},
       {"seg": "s1", "at": 1000, "v": "#000000ff", "ease": "linear"}]},
     "stroke": {"color": "muted", "width": 2}},
    {"id": "rect2", "kind": "rect", "x": 0, "y": 0, "w": 10, "h": 10, "fill": "nosuch",
     "corner_radius": 0}
  ]
}"##;

fn named_settings() -> Settings {
    Settings {
        colors: vec![
            ("accent".to_string(), Color::from_rgba8(200, 100, 0, 255)),
            ("muted".to_string(), Color::from_rgba8(10, 20, 30, 255)),
        ],
        ..Settings::default()
    }
}

#[test]
fn named_colors_resolve_and_animate_between_current_values() {
    let scene = ff2_core::format::parse_scene("named", NAMED_SCENE).unwrap();
    let resolved = evaluate(&scene, &named_settings(), 0, 500.0, &Fake);
    assert_eq!(
        resolved.background,
        Some(Color::from_rgba8(10, 20, 30, 255))
    );
    let ff2_core::ResolvedKind::Rect { fill, stroke, .. } = &resolved.elements[0].kind else {
        panic!("a rect")
    };
    assert_eq!(*fill, Some(Color::from_rgba8(200, 100, 0, 255)));
    // Halfway from accent to black.
    assert_eq!(
        stroke.unwrap().color,
        Color::from_rgba8(100, 50, 0, 255),
        "the animation runs between the colors' current values"
    );
}

#[test]
fn an_undefined_color_name_is_drawn_magenta() {
    let scene = ff2_core::format::parse_scene("named", NAMED_SCENE).unwrap();
    let resolved = evaluate(&scene, &named_settings(), 0, 0.0, &Fake);
    let ff2_core::ResolvedKind::Rect { fill, .. } = &resolved.elements[1].kind else {
        panic!("a rect")
    };
    // Ops refuse undefined names, so this only happens with hand-edited files (R-08).
    assert_eq!(*fill, Some(ff2_core::model::UNKNOWN_COLOR));
}

#[test]
fn ops_refuse_an_undefined_color_name() {
    let mut document = Document::new(named_settings(), vec![scene(vec![])]).unwrap();
    let scene_id = document.scenes()[0].id().clone();
    let insert = |fill: &str| Op::InsertElement {
        scene: scene_id.clone(),
        parent: None,
        index: 0,
        element: Element::new(
            rect_id(1),
            at(0, 0),
            ElementKind::Rect(Rect::new(
                (px(5), px(5)),
                ff2_core::ColorRef::parse(fill).unwrap(),
                None,
                Coord::ZERO,
            )),
        ),
    };
    assert_eq!(
        document.apply(insert("nosuch")),
        Err(OpError::UnknownColor("nosuch".to_string()))
    );
    assert!(
        document.scenes()[0].elements().is_empty(),
        "nothing changed"
    );
    assert!(document.apply(insert("accent")).is_ok());
}
