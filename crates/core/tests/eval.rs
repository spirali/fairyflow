//! The evaluator's geometry, measured with a fake `Measurer`.

use fairyflow_core::eval::{Measurer, fit_rect};
use fairyflow_core::{
    Anchor, Bounds, Code, Color, Coord, Diagnostic, Document, Element, ElementId, ElementKind,
    Ellipse, Group, Image, Op, OpError, Path, Placement, Ratio, Rect, Scene, SceneId, Settings,
    Stroke, TagMetrics, Text, TextMetrics, Transform, evaluate,
};
use std::sync::Arc;

mod support;
use support::px;

struct Fake;

impl Measurer for Fake {
    fn text(
        &self,
        _markup: &fairyflow_core::Text,
        _defaults: &fairyflow_core::Settings,
    ) -> Arc<TextMetrics> {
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
                member: None,
                font: "Nope".to_string(),
            }],
        })
    }
    fn code(&self, _code: &Code, _defaults: &fairyflow_core::Settings) -> Arc<TextMetrics> {
        Arc::new(TextMetrics::default())
    }
    fn math(
        &self,
        _: &fairyflow_core::Math,
        _: &fairyflow_core::Settings,
    ) -> Arc<fairyflow_core::MathMetrics> {
        Arc::default()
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

#[test]
fn fit_rect_places_the_image_inside_the_box() {
    assert_eq!(
        fit_rect(100.0, 300.0, 400.0, 200.0, false),
        (0.0, 125.0, 100.0, 50.0)
    );
    assert_eq!(
        fit_rect(100.0, 300.0, 400.0, 200.0, true),
        (0.0, 0.0, 100.0, 300.0)
    );
    assert_eq!(
        fit_rect(200.0, 100.0, 40.0, 20.0, false),
        (0.0, 0.0, 200.0, 100.0)
    );
    assert_eq!(
        fit_rect(100.0, 300.0, 0.0, 0.0, false),
        (0.0, 0.0, 100.0, 300.0)
    );
}

fn rect_id(n: u64) -> ElementId {
    ElementId::new("rect", n)
}

fn group_id(n: u64) -> ElementId {
    ElementId::new("group", n)
}

fn stroke(width: i32) -> Stroke {
    Stroke::solid(Color::from_rgba8(255, 255, 255, 255), px(width))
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

fn group(n: u64, placement: Placement, transform: Transform, children: Vec<Element>) -> Element {
    Element::new(group_id(n), placement, ElementKind::Group(Group::default()))
        .with_transform(transform)
        .with_children(children)
}

fn scene(elements: Vec<Element>) -> Scene {
    Scene::new(SceneId::parse("abc").unwrap(), "demo".to_string(), elements)
}

fn resolve(elements: Vec<Element>) -> fairyflow_core::ResolvedScene {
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
fn diagnostics_are_reported_once() {
    let text = |n| {
        Element::new(
            ElementId::new("text", n),
            at(0, 0),
            ElementKind::Text(Text::new("x", fairyflow_core::TextStyle::default())),
        )
    };
    let out = resolve(vec![text(1), text(2)]);
    assert_eq!(
        out.diagnostics,
        vec![Diagnostic::MissingFont {
            element: None,
            member: None,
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
    let order: Vec<String> = out.elements.iter().map(|e| e.id.to_string()).collect();
    assert_eq!(order, ["group1", "rect1", "rect2"]);
    assert_eq!(out.get(&rect_id(1)).unwrap().outermost, group_id(1));
}

fn run(
    direction: fairyflow_core::Direction,
    align: fairyflow_core::Ratio,
    children: Vec<Element>,
) -> Element {
    Element::new(
        ElementId::new("column", 1),
        at(100, 100),
        ElementKind::Group(fairyflow_core::Group::run(direction, align, px(10), true)),
    )
    .with_children(children)
}

#[test]
fn a_column_lays_out_its_children() {
    let out = resolve(vec![run(
        fairyflow_core::Direction::Column,
        fairyflow_core::Ratio::from_ten_thousandths(5000),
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
        fairyflow_core::Direction::Row,
        fairyflow_core::Ratio::from_ten_thousandths(10000),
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
        ElementId::new("path", 21),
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
        ElementId::new("path", 21),
        at(100, 100),
        ElementKind::Path(Path::line((px(-50), px(-20)), stroke(2))),
    )]);
    assert_close(
        out.bounds_of(&ElementId::new("path", 21)).unwrap(),
        (50.0, 80.0, 50.0, 20.0),
    );
}

#[test]
fn painted_bounds_include_the_text_margin_and_rotation() {
    let text = Element::new(
        ElementId::new("text", 1),
        at(100, 100),
        ElementKind::Text(Text::new("x", fairyflow_core::TextStyle::default())),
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
fn a_column_aligns_to_start() {
    let out = resolve(vec![run(
        fairyflow_core::Direction::Column,
        fairyflow_core::Ratio::from_ten_thousandths(0),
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
        fairyflow_core::Direction::Row,
        fairyflow_core::Ratio::from_ten_thousandths(5000),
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
        fairyflow_core::Direction::Row,
        fairyflow_core::Ratio::from_ten_thousandths(0),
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
        ElementKind::Group(fairyflow_core::Group::run(
            fairyflow_core::Direction::Row,
            fairyflow_core::Ratio::from_ten_thousandths(0),
            px(5),
            true,
        )),
    )
    .with_children(vec![rect(1, at(0, 0), 10, 10), rect(2, at(0, 0), 10, 10)]);
    let out = resolve(vec![run(
        fairyflow_core::Direction::Column,
        fairyflow_core::Ratio::from_ten_thousandths(0),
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
    assert!(moved_rects(&pairs).len() <= fairyflow_core::eval::MAX_CHANGED_RECTS);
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
        ElementKind::Image(fairyflow_core::model::Image::new(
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

fn stretched(element: Element) -> Element {
    let ElementKind::Image(img) = element.kind().clone() else {
        panic!("not an image");
    };
    Element::new(
        element.id().clone(),
        element.placement().clone(),
        ElementKind::Image(img.with_stretch(true)),
    )
}

#[test]
fn a_fitted_image_keeps_its_bands_and_its_pixels_under_the_drawn_area() {
    // half.png is 64×48 and painted on its left half. In a 100×300 box it is drawn 100×75,
    // centered vertically (y from 112.5 to 187.5).
    let fitted = resolve(vec![image(1, "half.png", at(0, 0), Some((100, 300)))]);
    let id = ElementId::new("img", 1);
    // The top band belongs to the element.
    assert_eq!(fitted.hit_test(20.0, 20.0, &Fake), Some(&id));
    assert_eq!(fitted.hit_test(80.0, 20.0, &Fake), Some(&id));
    // Over the drawn image, only the painted left half hits.
    assert_eq!(fitted.hit_test(20.0, 150.0, &Fake), Some(&id));
    assert_eq!(fitted.hit_test(80.0, 150.0, &Fake), None);
    // Stretched, the image fills the box, so the right side is clear at every height.
    let filled = resolve(vec![stretched(image(
        1,
        "half.png",
        at(0, 0),
        Some((100, 300)),
    ))]);
    assert_eq!(filled.hit_test(20.0, 20.0, &Fake), Some(&id));
    assert_eq!(filled.hit_test(80.0, 20.0, &Fake), None);
    assert_eq!(filled.hit_test(80.0, 150.0, &Fake), None);
    // The box is the full w×h either way.
    let (a, b) = (fitted.elements.first(), filled.elements.first());
    assert_eq!(a.map(|e| e.local_bounds), b.map(|e| e.local_bounds));
}

fn fraction(x: f64, y: f64) -> Anchor {
    Anchor::Fraction(Ratio::from_f64(x).unwrap(), Ratio::from_f64(y).unwrap())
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
            fairyflow_core::Direction::Column,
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
        .with_size(w.map(px), h.map(px))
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
        fairyflow_core::Direction::Column,
        Ratio::from_ten_thousandths(5000),
        px(10),
        true,
    )
    .with_align((Ratio::from_ten_thousandths(5000), Ratio::ZERO))
    .with_size(Some(px(600)), Some(px(900)));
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
    let bottom = Group::run(fairyflow_core::Direction::Column, Ratio::ZERO, px(10), true)
        .with_align((Ratio::ZERO, Ratio::ONE))
        .with_size(None, Some(px(900)));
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

// Feature 015: project colors resolve in the evaluator.

const NAMED_SCENE: &str = r##"{
  "schema_version": 9,
  "id": "named",
  "background": "muted",
  "elements": [
    {"id": "rect1", "kind": "rect", "x": 0, "y": 0, "w": 10, "h": 10, "fill": "accent",
     "corner_radius": 0,
     "tracks": {"stroke_color": [
       {"seg": "s1", "at": 0, "v": "accent", "ease": "linear"},
       {"seg": "s1", "at": 1000, "v": "#000000ff", "ease": "linear"}]},
     "stroke_color": "muted", "stroke_width": 2},
    {"id": "rect2", "kind": "rect", "x": 0, "y": 0, "w": 10, "h": 10, "fill": "nosuch",
     "corner_radius": 0}
  ]
}"##;

fn named_settings() -> Settings {
    Settings {
        constants: [("accent", (200, 100, 0)), ("muted", (10, 20, 30))]
            .map(|(name, (r, g, b))| {
                let color = Color::from_rgba8(r, g, b, 255);
                (name.to_string(), fairyflow_core::ConstValue::Color(color))
            })
            .into(),
        ..Settings::default()
    }
}

#[test]
fn named_colors_resolve_and_animate_between_current_values() {
    let scene = fairyflow_core::format::parse_scene("named", NAMED_SCENE)
        .unwrap()
        .with_appearance(&named_settings());
    let resolved = evaluate(&scene, &named_settings(), 0, 500.0, &Fake);
    assert_eq!(
        resolved.background,
        Some(Color::from_rgba8(10, 20, 30, 255))
    );
    let fairyflow_core::ResolvedKind::Rect { fill, stroke, .. } = &resolved.elements[0].kind else {
        panic!("a rect")
    };
    assert_eq!(
        *fill,
        Some(fairyflow_core::ResolvedFill::Solid(Color::from_rgba8(
            200, 100, 0, 255
        )))
    );
    // Halfway from accent to black.
    assert_eq!(
        stroke.as_ref().unwrap().color,
        Color::from_rgba8(100, 50, 0, 255),
        "the animation runs between the colors' current values"
    );
}

#[test]
fn an_undefined_color_name_is_drawn_magenta() {
    let scene = fairyflow_core::format::parse_scene("named", NAMED_SCENE)
        .unwrap()
        .with_appearance(&named_settings());
    let resolved = evaluate(&scene, &named_settings(), 0, 0.0, &Fake);
    let fairyflow_core::ResolvedKind::Rect { fill, .. } = &resolved.elements[1].kind else {
        panic!("a rect")
    };
    // Ops refuse undefined names, so this only happens with hand-edited files (R-08).
    assert_eq!(
        *fill,
        Some(fairyflow_core::ResolvedFill::Solid(
            fairyflow_core::model::UNKNOWN_COLOR
        ))
    );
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
                fairyflow_core::ColorRef::parse(fill).unwrap(),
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

// ----- Components (feature 023) -----

/// A component with a fixed box and stored children, and a free group of the same box.
fn component_and_group(transform: Transform) -> (Element, Element) {
    let children = || {
        vec![
            rect(1, at(10, 20), 30, 40),
            rect(2, at(60, 5), 20, 20),
            rect(3, Placement::Auto { align: None }, 10, 10),
        ]
    };
    let component = Element::new(
        ElementId::new("component", 1),
        at(100, 50),
        ElementKind::Component(fairyflow_core::Component::new("stack", px(200), px(100))),
    )
    .with_transform(transform)
    .with_children(children());
    let free = Element::new(
        group_id(1),
        at(100, 50),
        ElementKind::Group(Group::default().with_size(Some(px(200)), Some(px(100)))),
    )
    .with_transform(transform)
    .with_children(children());
    (component, free)
}

#[test]
fn a_component_evaluates_like_a_sized_group_with_the_same_children() {
    let turned = Transform::new(
        Ratio::from_ten_thousandths(12_000),
        Ratio::ONE,
        px(15),
        Ratio::from_ten_thousandths(5_000),
    );
    for transform in [Transform::identity(), turned] {
        let (component, free) = component_and_group(transform);
        let a = resolve(vec![component]);
        let b = resolve(vec![free]);
        assert_eq!(a.elements.len(), b.elements.len());
        for (x, y) in a.elements.iter().zip(&b.elements) {
            assert_eq!(x.local, y.local, "{}", x.id);
            assert_eq!(x.local_bounds, y.local_bounds, "{}", x.id);
            assert_eq!(x.transform, y.transform, "{}", x.id);
            assert_eq!(x.bounds, y.bounds, "{}", x.id);
            assert_eq!(x.opacity, y.opacity, "{}", x.id);
            assert_eq!(x.alive, y.alive, "{}", x.id);
        }
    }
}

#[test]
fn a_component_has_the_size_of_its_box_whatever_its_children_are() {
    let (component, _) = component_and_group(Transform::identity());
    let out = resolve(vec![component]);
    assert_close(
        out.bounds_of(&ElementId::new("component", 1)).unwrap(),
        (100.0, 50.0, 200.0, 100.0),
    );
}

// ---- clips (feature 032) ----------------------------------------------------------------

fn ratio_of(v: f64) -> Ratio {
    Ratio::from_f64(v).unwrap()
}

/// Left, top, right and bottom.
fn clip(left: f64, top: f64, right: f64, bottom: f64) -> Transform {
    Transform::identity().with_clip(
        ratio_of(left),
        ratio_of(top),
        ratio_of(right),
        ratio_of(bottom),
    )
}

fn element_of<'a>(
    out: &'a fairyflow_core::ResolvedScene,
    id: &ElementId,
) -> &'a fairyflow_core::ResolvedElement {
    out.get(id).unwrap()
}

#[test]
fn the_reference_area_of_a_shape_includes_its_stroke() {
    let stroked = Element::new(
        rect_id(1),
        at(100, 100),
        ElementKind::Rect(Rect::new(
            (px(200), px(100)),
            Color::from_rgba8(1, 2, 3, 255),
            Some(stroke(20)),
            Coord::ZERO,
        )),
    )
    .with_transform(clip(0.5, 0.0, 0.0, 0.0));
    let out = resolve(vec![stroked]);
    let e = element_of(&out, &rect_id(1));
    // The box plus half the stroke on each side is 220 wide, from -10: half of it is 100.
    let window = e.clip.unwrap();
    assert_eq!(window.left, Some(-10.0 + 110.0));
    assert_eq!(
        (window.top, window.right, window.bottom),
        (None, None, None)
    );
    assert_close(e.visible.unwrap(), (200.0, 90.0, 110.0, 120.0));
}

#[test]
fn the_reference_area_of_a_text_is_its_box() {
    let text = Element::new(
        ElementId::new("text", 1),
        at(10, 10),
        ElementKind::Text(Text::new("x", fairyflow_core::TextStyle::default())),
    )
    .with_transform(clip(0.0, 0.0, 0.5, 0.0));
    let out = resolve(vec![text]);
    // The fake measurer makes a text 200 by 80.
    let e = element_of(&out, &ElementId::new("text", 1));
    assert_eq!(e.clip.unwrap().right, Some(100.0));
    assert_close(e.visible.unwrap(), (10.0, 10.0, 100.0, 80.0));
}

#[test]
fn the_reference_area_of_a_group_is_the_union_of_its_children() {
    let turned = Transform::new(Ratio::ONE, Ratio::ONE, px(90), Ratio::ONE);
    let out = resolve(vec![group(
        1,
        at(0, 0),
        clip(0.0, 0.0, 0.5, 0.0),
        vec![
            rect(1, at(0, 0), 100, 20),
            rect(2, at(0, 200), 60, 20).with_transform(turned),
        ],
    )]);
    let window = element_of(&out, &group_id(1)).clip.unwrap();
    let right = window.right.unwrap();
    // The second child turns about its center (30, 210): it spans x 20..40 and y 180..240.
    // The union is x 0..100, so half of it is 50.
    assert!((right - 50.0).abs() < 1e-6, "{right}");
}

#[test]
fn nothing_is_clipped_when_every_side_is_zero() {
    let out = resolve(vec![rect(1, at(0, 0), 10, 10)]);
    let e = element_of(&out, &rect_id(1));
    assert!(e.clip.is_none() && e.visible.is_none());
}

#[test]
fn an_empty_window_shows_nothing() {
    let out = resolve(vec![
        rect(1, at(0, 0), 100, 100).with_transform(clip(0.6, 0.0, 0.5, 0.0)),
    ]);
    let e = element_of(&out, &rect_id(1));
    assert!(e.clip.unwrap().is_empty());
    let visible = e.visible.unwrap();
    assert_eq!((visible.w, visible.h), (0.0, 0.0));
    assert_eq!(out.hit_test(50.0, 50.0, &Fake), None);
}

#[test]
fn a_clip_over_one_refuses_nothing_and_a_clip_over_one_is_refused() {
    let mut document = Document::new(
        Settings::default(),
        vec![scene(vec![rect(1, at(0, 0), 10, 10)])],
    )
    .unwrap();
    let id = document.scenes()[0].id().clone();
    let op = Op::SetTransform {
        scene: id,
        id: rect_id(1),
        transform: Transform::identity().with_clip(
            ratio_of(1.5),
            Ratio::ZERO,
            Ratio::ZERO,
            Ratio::ZERO,
        ),
    };
    let error = document.apply(op).unwrap_err();
    assert!(
        matches!(
            &error,
            OpError::InvalidValue {
                member: "clip_left",
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn clips_change_no_layout() {
    // A child of a row clipped away completely keeps its slot, and the next one does not move.
    let row = Element::new(
        group_id(1),
        at(0, 0),
        ElementKind::Group(Group::run(
            fairyflow_core::Direction::Row,
            Ratio::ZERO,
            px(10),
            true,
        )),
    )
    .with_children(vec![
        rect(1, Placement::Auto { align: None }, 50, 20).with_transform(clip(0.0, 0.0, 1.0, 0.0)),
        rect(2, Placement::Auto { align: None }, 50, 20),
    ]);
    let plain = {
        let mut row = row.clone();
        row = row.with_children(vec![
            rect(1, Placement::Auto { align: None }, 50, 20),
            rect(2, Placement::Auto { align: None }, 50, 20),
        ]);
        row
    };
    let (clipped, whole) = (resolve(vec![row]), resolve(vec![plain]));
    for id in [rect_id(1), rect_id(2)] {
        assert_eq!(
            element_of(&clipped, &id).bounds,
            element_of(&whole, &id).bounds
        );
    }
}

#[test]
fn a_hidden_part_takes_no_clicks() {
    let out = resolve(vec![
        rect(1, at(0, 0), 100, 100),
        rect(2, at(0, 0), 100, 100).with_transform(clip(0.0, 0.0, 0.5, 0.0)),
    ]);
    assert_eq!(out.hit_test(25.0, 50.0, &Fake), Some(&rect_id(2)));
    // The right half of the top rectangle is clipped away: the one below is hit.
    assert_eq!(out.hit_test(75.0, 50.0, &Fake), Some(&rect_id(1)));
}

#[test]
fn a_child_outside_its_groups_window_is_not_hit() {
    let out = resolve(vec![group(
        1,
        at(0, 0),
        clip(0.0, 0.0, 0.5, 0.0),
        vec![rect(1, at(0, 0), 100, 100)],
    )]);
    assert_eq!(out.hit_leaf(25.0, 50.0, &Fake), Some(&rect_id(1)));
    assert_eq!(out.hit_leaf(75.0, 50.0, &Fake), None);
}

#[test]
fn expressions_read_the_unclipped_box() {
    use fairyflow_core::PropKey;
    use fairyflow_core::expr::Expr;
    let follower = rect(2, at(0, 0), 10, 10).with_expr(
        PropKey::Pos,
        Expr::parse("ids.rect1.top_right + (5, 0)", PropKey::Pos)
            .unwrap()
            .with_fallback(fairyflow_core::Value::Point(Coord::ZERO, Coord::ZERO)),
    );
    let out = resolve(vec![
        rect(1, at(100, 100), 80, 40).with_transform(clip(0.0, 0.0, 0.5, 0.0)),
        follower,
    ]);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    // Still at the right edge of the whole rectangle, not of the visible half.
    assert_close(
        element_of(&out, &rect_id(2)).bounds,
        (185.0, 100.0, 10.0, 10.0),
    );
    assert_close(
        element_of(&out, &rect_id(1)).bounds,
        (100.0, 100.0, 80.0, 40.0),
    );
}

#[test]
fn a_clip_on_an_element_or_its_group_changes_the_area_to_redraw() {
    let whole = resolve(vec![group(
        1,
        at(0, 0),
        Transform::identity(),
        vec![rect(1, at(0, 0), 100, 100)],
    )]);
    let cut = resolve(vec![group(
        1,
        at(0, 0),
        clip(0.0, 0.0, 0.5, 0.0),
        vec![rect(1, at(0, 0), 100, 100)],
    )]);
    assert!(!cut.changed_areas(&whole).is_empty());
    let alone = resolve(vec![rect(1, at(0, 0), 100, 100)]);
    let alone_cut = resolve(vec![
        rect(1, at(0, 0), 100, 100).with_transform(clip(0.5, 0.0, 0.0, 0.0)),
    ]);
    assert!(!alone_cut.changed_areas(&alone).is_empty());
    assert!(alone.changed_areas(&alone).is_empty());
}

// Gradient fills (feature 033): the evaluator normalizes once for every output.

fn gradient(angle: f64, stops: &[(f64, &str)]) -> fairyflow_core::Gradient {
    fairyflow_core::Gradient {
        angle: Ratio::from_f64(angle).unwrap(),
        stops: stops
            .iter()
            .map(|(pos, color)| fairyflow_core::GradientStop {
                pos: Ratio::from_f64(*pos).unwrap(),
                color: fairyflow_core::ColorRef::parse(color).unwrap(),
            })
            .collect(),
    }
}

fn gradient_rect(fill: fairyflow_core::Gradient) -> Element {
    Element::new(
        rect_id(1),
        at(0, 0),
        ElementKind::Rect(Rect::new((px(100), px(40)), fill, None, Coord::ZERO)),
    )
}

fn fill_of(resolved: &fairyflow_core::ResolvedScene) -> fairyflow_core::ResolvedFill {
    match &resolved.elements[0].kind {
        fairyflow_core::ResolvedKind::Rect { fill, .. }
        | fairyflow_core::ResolvedKind::Path { fill, .. } => fill.clone().unwrap(),
        other => panic!("not a filled shape: {other:?}"),
    }
}

#[test]
fn a_one_stop_gradient_is_drawn_solid() {
    let resolved = resolve(vec![gradient_rect(gradient(90.0, &[(0.0, "red")]))]);
    assert_eq!(
        fill_of(&resolved),
        fairyflow_core::ResolvedFill::Solid(Color::from_rgba8(255, 0, 0, 255))
    );
}

#[test]
fn a_gradient_angle_is_taken_modulo_360() {
    let resolved = resolve(vec![gradient_rect(gradient(
        450.0,
        &[(0.0, "red"), (1.0, "blue")],
    ))]);
    let fairyflow_core::ResolvedFill::Linear { angle, bounds, .. } = fill_of(&resolved) else {
        panic!("a gradient");
    };
    assert_eq!(angle, 90.0);
    assert_eq!(bounds, (0.0, 0.0, 100.0, 40.0));
}

#[test]
fn a_rect_gradient_box_follows_a_keyframed_width() {
    let key = |at: u32, w: f64| fairyflow_core::Key {
        seg: fairyflow_core::SegmentId::new(1),
        at,
        v: fairyflow_core::Value::Number(Ratio::from_f64(w).unwrap()),
        ease: fairyflow_core::Ease::Linear,
    };
    let element = gradient_rect(gradient(90.0, &[(0.0, "red"), (1.0, "blue")])).with_track(
        fairyflow_core::Property::W,
        vec![key(0, 100.0), key(1000, 300.0)],
    );
    let scene = scene(vec![element]);
    let resolved = evaluate(&scene, &Settings::default(), 0, 500.0, &Fake);
    let fairyflow_core::ResolvedFill::Linear { bounds, .. } = fill_of(&resolved) else {
        panic!("a gradient");
    };
    assert_eq!(bounds, (0.0, 0.0, 200.0, 40.0));
}

#[test]
fn a_curved_path_gradient_spans_the_curve_not_its_control_points() {
    use fairyflow_core::Node;
    // A smooth node pulls the curve out between the corners; its handles reach further.
    let shape = fairyflow_core::Shape::new(
        vec![
            Node::corner(px(0), px(0)),
            Node::new(
                (px(50), px(-50)),
                Some((px(-40), px(-40))),
                Some((px(40), px(-40))),
                false,
            ),
            Node::corner(px(100), px(0)),
        ],
        true,
    );
    let element = Element::new(
        ElementId::new("path", 1),
        at(0, 0),
        ElementKind::Path(Path::new(
            shape.clone(),
            gradient(90.0, &[(0.0, "red"), (1.0, "blue")]),
            None,
        )),
    );
    let resolved = resolve(vec![element]);
    let fairyflow_core::ResolvedFill::Linear { bounds, .. } = fill_of(&resolved) else {
        panic!("a gradient");
    };
    use kurbo::ParamCurveExtrema;
    let tight = shape
        .segments()
        .iter()
        .map(|s| s.bounding_box())
        .reduce(|a, b| a.union(b))
        .unwrap();
    let control = shape
        .segments()
        .iter()
        .flat_map(|s| [s.p0, s.p1, s.p2, s.p3])
        .fold(
            kurbo::Rect::from_points(kurbo::Point::ZERO, kurbo::Point::ZERO),
            |r, p| r.union_pt(p),
        );
    assert_eq!(bounds, (tight.x0, tight.y0, tight.width(), tight.height()));
    assert!(tight.area() < control.area(), "{tight:?} vs {control:?}");
}

#[test]
fn a_gradient_stop_naming_no_constant_draws_unknown_and_is_reported() {
    let resolved = resolve(vec![gradient_rect(gradient(
        0.0,
        &[(0.0, "nosuch"), (1.0, "white")],
    ))]);
    let fairyflow_core::ResolvedFill::Linear { stops, .. } = fill_of(&resolved) else {
        panic!("a gradient");
    };
    assert_eq!(stops[0].1, fairyflow_core::model::UNKNOWN_COLOR);
    assert!(resolved.diagnostics.iter().any(|d| matches!(
        d,
        Diagnostic::UnknownColor { name, .. } if name == "nosuch"
    )));
}

#[test]
fn a_solid_key_blends_into_a_gradient_key_on_the_shapes_box() {
    let key = |at: u32, v| fairyflow_core::Key {
        seg: fairyflow_core::SegmentId::new(1),
        at,
        v,
        ease: fairyflow_core::Ease::Linear,
    };
    let red = fairyflow_core::Value::Color(Color::from_rgba8(255, 0, 0, 255).into());
    let to = gradient(90.0, &[(0.0, "blue"), (1.0, "white")]);
    let element = gradient_rect(gradient(0.0, &[(0.0, "black"), (1.0, "black")])).with_track(
        fairyflow_core::Property::Fill,
        vec![
            key(0, red),
            key(1000, fairyflow_core::Value::Linear(std::sync::Arc::new(to))),
        ],
    );
    let scene = scene(vec![element]);
    scene.validate().unwrap();
    let resolved = evaluate(&scene, &Settings::default(), 0, 500.0, &Fake);
    let fairyflow_core::ResolvedFill::Linear {
        angle,
        stops,
        bounds,
    } = fill_of(&resolved)
    else {
        panic!("a gradient");
    };
    assert_eq!(angle, 90.0);
    let rgba: Vec<_> = stops.iter().map(|(p, c)| (*p, c.rgba8())).collect();
    assert_eq!(
        rgba,
        vec![(0.0, [128, 0, 128, 255]), (1.0, [255, 128, 128, 255])]
    );
    assert_eq!(bounds, (0.0, 0.0, 100.0, 40.0));
}
