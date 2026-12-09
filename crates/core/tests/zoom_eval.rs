//! Zoom groups and the slide camera in the evaluator (feature 036).

use fairyflow_core::eval::NullMeasurer;
use fairyflow_core::expr::{Expr, Problem};
use fairyflow_core::{
    Bounds, Color, Coord, Diagnostic, Direction, Ease, Element, ElementId, ElementKind, Group, Key,
    Placement, PropKey, Property, Ratio, Rect, ResolvedScene, Scene, SegmentId, Settings, Value,
    evaluate,
};

mod support;
use support::{px, scene};

fn ratio(value: f64) -> Ratio {
    Ratio::from_f64(value).unwrap()
}

fn rect(n: u64, x: i32, y: i32, w: i32, h: i32) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::at(px(x), px(y)),
        ElementKind::Rect(Rect::new(
            (px(w), px(h)),
            Color::from_rgba8(1, 2, 3, 255),
            None,
            Coord::ZERO,
        )),
    )
    .with_name(format!("r{n}"))
}

fn group(n: u64, x: i32, y: i32, group: Group, children: Vec<Element>) -> Element {
    Element::new(
        ElementId::new("group", n),
        Placement::at(px(x), px(y)),
        ElementKind::Group(group),
    )
    .with_name(format!("g{n}"))
    .with_children(children)
}

/// A 400×200 box zoomed by `zoom` onto `focus`.
fn zoomed(zoom: f64, focus: Option<(i32, i32)>) -> Group {
    Group::default()
        .with_size(Some(px(400)), Some(px(200)))
        .with_zoom(ratio(zoom))
        .with_focus(focus.map(|(x, y)| (px(x), px(y))))
}

fn bind(element: Element, key: PropKey, text: &str) -> Element {
    let fallback = match key.value_type() {
        fairyflow_core::ValueType::Point => Value::Point(px(0), px(0)),
        _ => Value::Number(ratio(0.0)),
    };
    let expr = Expr::parse(text, key)
        .unwrap_or_else(|e| panic!("{text}: {e}"))
        .with_fallback(fallback);
    element.with_expr(key, expr)
}

fn resolve(elements: Vec<Element>) -> ResolvedScene {
    resolve_at(&scene(elements), 0.0)
}

fn resolve_at(scene: &Scene, t: f64) -> ResolvedScene {
    scene.validate().unwrap();
    evaluate(scene, &Settings::default(), 0, t, &NullMeasurer)
}

fn id(prefix: &str, n: u64) -> ElementId {
    ElementId::new(prefix, n)
}

fn bounds(resolved: &ResolvedScene, prefix: &str, n: u64) -> Bounds {
    resolved.bounds_of(&id(prefix, n)).unwrap()
}

fn assert_bounds(actual: Bounds, (x, y, w, h): (f64, f64, f64, f64)) {
    let close = |a: f64, b: f64| (a - b).abs() < 1e-6;
    assert!(
        close(actual.x, x) && close(actual.y, y) && close(actual.w, w) && close(actual.h, h),
        "{actual:?} is not {:?}",
        (x, y, w, h)
    );
}

fn cycles(resolved: &ResolvedScene) -> usize {
    resolved
        .diagnostics
        .iter()
        .filter(|d| {
            matches!(
                d,
                Diagnostic::Expression {
                    problem: Problem::Cycle,
                    ..
                }
            )
        })
        .count()
}

#[test]
fn zoom_magnifies_the_children_about_the_focus_and_the_box_stays() {
    let out = resolve(vec![group(
        1,
        100,
        100,
        zoomed(2.0, Some((100, 50))),
        vec![rect(2, 100, 50, 20, 10)],
    )]);
    // The focus is drawn at the box centre, (200, 100) in the box.
    assert_bounds(bounds(&out, "rect", 2), (300.0, 200.0, 40.0, 20.0));
    assert_bounds(bounds(&out, "group", 1), (100.0, 100.0, 400.0, 200.0));
}

#[test]
fn the_focus_defaults_to_the_centre_of_the_box_and_follows_its_size() {
    let out = resolve(vec![group(
        1,
        0,
        0,
        zoomed(2.0, None),
        vec![rect(2, 200, 100, 10, 10)],
    )]);
    assert_bounds(bounds(&out, "rect", 2), (200.0, 100.0, 20.0, 20.0));
    let wider = zoomed(2.0, None).with_size(Some(px(600)), Some(px(200)));
    let out = resolve(vec![group(1, 0, 0, wider, vec![rect(2, 300, 100, 10, 10)])]);
    assert_bounds(bounds(&out, "rect", 2), (300.0, 100.0, 20.0, 20.0));
}

#[test]
fn a_zoom_group_in_a_row_does_not_change_the_layout() {
    let row = |zoom: f64| {
        let inner = Group::default()
            .with_size(Some(px(100)), Some(px(50)))
            .with_zoom(ratio(zoom));
        let run = Group::run(Direction::Row, ratio(0.0), px(10), true);
        resolve(vec![group(
            1,
            0,
            0,
            run,
            vec![
                group(2, 0, 0, inner, vec![rect(3, 0, 0, 100, 50)]),
                rect(4, 0, 0, 20, 20),
            ],
        )])
    };
    assert_eq!(bounds(&row(3.0), "rect", 4), bounds(&row(1.0), "rect", 4));
}

#[test]
fn readers_outside_see_drawn_positions_and_readers_inside_do_not() {
    let child = rect(2, 100, 50, 20, 10);
    let sibling = bind(rect(4, 0, 0, 5, 5), PropKey::X, "r2.right");
    let outside = bind(rect(3, 0, 0, 5, 5), PropKey::X, "g1.r2.center_x");
    let out = resolve(vec![
        group(
            1,
            100,
            100,
            zoomed(2.0, Some((100, 50))),
            vec![child, sibling],
        ),
        outside,
    ]);
    // Drawn: the child spans 300..340 on the slide.
    assert_eq!(out.get(&id("rect", 3)).unwrap().local.x, 320.0);
    // Inside, in the group's content frame: unchanged by the zoom.
    assert_eq!(out.get(&id("rect", 4)).unwrap().local.x, 120.0);
}

#[test]
fn a_focus_bound_to_a_descendant_has_no_cycle() {
    let inner = group(5, 0, 0, Group::default(), vec![rect(2, 100, 50, 20, 10)]);
    let zoom = bind(
        group(1, 0, 0, zoomed(2.0, None), vec![inner]),
        PropKey::Focus,
        "self.g5.r2.center",
    );
    let out = resolve(vec![zoom]);
    assert_eq!(cycles(&out), 0, "{:?}", out.diagnostics);
    // The child's centre (110, 55) is drawn at the box centre (200, 100).
    assert_bounds(bounds(&out, "rect", 2), (180.0, 90.0, 40.0, 20.0));
}

#[test]
fn nested_zoom_groups_compose() {
    let inner = Group::default()
        .with_size(Some(px(100)), Some(px(100)))
        .with_zoom(ratio(2.0));
    let out = resolve(vec![group(
        1,
        0,
        0,
        zoomed(2.0, None),
        vec![group(6, 150, 50, inner, vec![rect(2, 45, 45, 10, 10)])],
    )]);
    // The inner box (150..250, 50..150) is drawn twice as large about the outer centre; the
    // rectangle at its centre, 4× as large about that.
    assert_bounds(bounds(&out, "group", 6), (100.0, 0.0, 200.0, 200.0));
    assert_bounds(bounds(&out, "rect", 2), (180.0, 80.0, 40.0, 40.0));
}

fn zoom_keys(values: &[(u32, f64)]) -> Vec<Key> {
    values
        .iter()
        .map(|(at, z)| Key {
            seg: SegmentId::new(1),
            at: *at,
            v: Value::Number(ratio(*z)),
            ease: Ease::Linear,
        })
        .collect()
}

#[test]
fn only_zoom_groups_clip_and_they_clip_at_every_moment() {
    let overflowing = || vec![rect(2, -50, -50, 600, 300)];
    let plain = Group::default().with_size(Some(px(400)), Some(px(200)));
    let out = resolve(vec![group(1, 0, 0, plain, overflowing())]);
    assert_eq!(out.get(&id("group", 1)).unwrap().clip, None);

    let keyed = group(1, 0, 0, zoomed(1.0, None), overflowing())
        .with_track(Property::Zoom, zoom_keys(&[(0, 1.0), (1000, 3.0)]));
    let out = resolve_at(&scene(vec![keyed]), 0.0);
    let clip = out.get(&id("group", 1)).unwrap().clip.unwrap();
    assert_eq!(
        (clip.left, clip.top, clip.right, clip.bottom),
        (Some(0.0), Some(0.0), Some(400.0), Some(200.0))
    );

    let unclipped = zoomed(2.0, None).with_zoom_clip(false);
    let out = resolve(vec![group(1, 0, 0, unclipped, overflowing())]);
    assert_eq!(out.get(&id("group", 1)).unwrap().clip, None);
}

#[test]
fn trims_and_the_box_intersect() {
    let trimmed = group(1, 0, 0, zoomed(2.0, None), vec![rect(2, 0, 0, 400, 200)]).with_transform(
        fairyflow_core::Transform::default().with_clip(
            Ratio::ZERO,
            Ratio::ZERO,
            ratio(0.5),
            Ratio::ZERO,
        ),
    );
    let out = resolve(vec![trimmed]);
    let clip = out.get(&id("group", 1)).unwrap().clip.unwrap();
    // The children reach past the box; the box cuts them, and the trim cuts half the box.
    assert_eq!(clip.right, Some(200.0));
    assert_eq!(clip.left, Some(0.0));
}

#[test]
fn a_zoomed_child_is_hit_where_it_is_drawn() {
    let out = resolve(vec![group(
        1,
        100,
        100,
        zoomed(2.0, Some((100, 50))),
        vec![rect(2, 100, 50, 20, 10)],
    )]);
    assert_eq!(
        out.hit_leaf(310.0, 205.0, &NullMeasurer),
        Some(&id("rect", 2))
    );
    assert_eq!(out.hit_leaf(205.0, 152.0, &NullMeasurer), None);
}

#[test]
fn a_part_cut_off_by_the_box_takes_no_clicks() {
    let out = resolve(vec![group(
        1,
        0,
        0,
        zoomed(2.0, None),
        vec![rect(2, 0, 0, 400, 200)],
    )]);
    assert_eq!(
        out.hit_leaf(390.0, 190.0, &NullMeasurer),
        Some(&id("rect", 2))
    );
    assert_eq!(out.hit_leaf(450.0, 100.0, &NullMeasurer), None);
}

#[test]
fn a_drag_inside_a_zoom_group_moves_by_half() {
    let out = resolve(vec![group(
        1,
        0,
        0,
        zoomed(2.0, None),
        vec![rect(2, 0, 0, 20, 20)],
    )]);
    assert_eq!(out.delta_to_parent(&id("rect", 2), 10.0, -6.0), (5.0, -3.0));
}

#[test]
fn a_changing_zoom_redraws_the_whole_box() {
    // The child fills the box, so whatever the zoom, the box shows only the child.
    let at = |zoom| {
        resolve(vec![group(
            1,
            100,
            100,
            zoomed(zoom, None),
            vec![rect(1, 0, 0, 400, 200)],
        )])
    };
    let (before, after) = (at(1.0), at(2.0));
    let area = after
        .changed_area(&before)
        .expect("the zoom changes the frame");
    let covers = |outer: Bounds, inner: Bounds| {
        outer.x <= inner.x
            && outer.y <= inner.y
            && outer.x + outer.w >= inner.x + inner.w
            && outer.y + outer.h >= inner.y + inner.h
    };
    let shown = Bounds {
        x: 100.0,
        y: 100.0,
        w: 400.0,
        h: 200.0,
    };
    assert!(covers(area, shown), "{area:?}");
    assert!(after.changed_area(&after).is_none());
}

/// A scene with a slide camera at 2× about (480, 270): content point p is drawn at
/// (960, 540) + 2·(p − (480, 270)).
fn with_slide_camera(elements: Vec<Element>) -> Scene {
    scene(elements).with_camera(fairyflow_core::SceneCamera {
        zoom: ratio(2.0),
        focus: Some((px(480), px(270))),
        ..Default::default()
    })
}

fn drawn(x: f64, y: f64) -> (f64, f64) {
    (960.0 + 2.0 * (x - 480.0), 540.0 + 2.0 * (y - 270.0))
}

#[test]
fn the_slide_camera_draws_every_element_magnified() {
    let resolved = resolve_at(&with_slide_camera(vec![rect(1, 100, 50, 40, 20)]), 0.0);
    let r = resolved.get(&id("rect", 1)).unwrap();
    let (x, y) = drawn(100.0, 50.0);
    assert_eq!(
        (r.bounds.x, r.bounds.y, r.bounds.w, r.bounds.h),
        (x, y, 80.0, 40.0)
    );
    // Placement stays in content coordinates.
    assert_eq!((r.local.x, r.local.y), (100.0, 50.0));
    assert!(resolved.slide_camera.is_some());
    // The background is the slide's, not magnified: it is not an element.
    assert_eq!(resolved.background, None);
}

#[test]
fn a_top_level_expression_stays_in_content_coordinates() {
    let title = bind(rect(1, 0, 0, 40, 20), PropKey::X, "100");
    let resolved = resolve_at(&with_slide_camera(vec![title]), 0.0);
    let r = resolved.get(&id("rect", 1)).unwrap();
    assert_eq!(r.local.x, 100.0);
    assert_eq!(r.bounds.x, drawn(100.0, 0.0).0);
}

#[test]
fn to_content_and_parent_transform_follow_the_camera() {
    let resolved = resolve_at(&with_slide_camera(vec![rect(1, 100, 50, 40, 20)]), 0.0);
    let (x, y) = drawn(300.0, 200.0);
    let (cx, cy) = resolved.to_content(x, y);
    assert!((cx - 300.0).abs() < 1e-9 && (cy - 200.0).abs() < 1e-9);
    let r = resolved.get(&id("rect", 1)).unwrap();
    assert_eq!(resolved.parent_transform(r), resolved.camera);
}

#[test]
fn a_click_on_a_zoomed_slide_finds_what_is_drawn_there() {
    let resolved = resolve_at(&with_slide_camera(vec![rect(1, 100, 50, 40, 20)]), 0.0);
    // Drawn at (200, 100)–(280, 140).
    let (x, y) = drawn(130.0, 60.0);
    assert_eq!(resolved.hit_test(x, y, &NullMeasurer), Some(&id("rect", 1)));
    // Where the rect is in content coordinates, nothing is drawn now.
    assert_eq!(resolved.hit_test(110.0, 55.0, &NullMeasurer), None);
}

#[test]
fn a_zoom_group_inside_a_zoomed_slide_composes() {
    let scene = with_slide_camera(vec![group(
        1,
        100,
        100,
        zoomed(2.0, Some((200, 100))),
        vec![rect(1, 190, 95, 20, 10)],
    )]);
    let resolved = resolve_at(&scene, 0.0);
    let r = resolved.get(&id("rect", 1)).unwrap();
    // In the group the rect's centre is the focus, drawn at the box centre (300, 200) in
    // content coordinates, 40×20; the slide camera doubles that again.
    let (cx, cy) = drawn(300.0, 200.0);
    assert!(
        (r.bounds.x + r.bounds.w / 2.0 - cx).abs() < 1e-6,
        "{:?}",
        r.bounds
    );
    assert!(
        (r.bounds.y + r.bounds.h / 2.0 - cy).abs() < 1e-6,
        "{:?}",
        r.bounds
    );
    assert!((r.bounds.w - 80.0).abs() < 1e-6 && (r.bounds.h - 40.0).abs() < 1e-6);
}

#[test]
fn scene_zoom_and_focus_read_the_slide_camera() {
    let reader = bind(
        rect(1, 0, 0, 40, 20),
        PropKey::X,
        "scene.zoom * 10 + scene.focus.x",
    );
    let resolved = resolve_at(&with_slide_camera(vec![reader]), 0.0);
    assert_eq!(resolved.get(&id("rect", 1)).unwrap().local.x, 500.0);
}

// The camera frame of the flat view (feature 036, US4).

fn resolve_flat(scene: &Scene, t: f64) -> ResolvedScene {
    scene.validate().unwrap();
    fairyflow_core::evaluate_with(
        scene,
        &Settings::default(),
        0,
        t,
        &NullMeasurer,
        &fairyflow_core::NoCalls,
        &fairyflow_core::Place::alone(scene),
        true,
    )
}

fn assert_point(actual: (f64, f64), expected: (f64, f64)) {
    assert!(
        (actual.0 - expected.0).abs() < 1e-6 && (actual.1 - expected.1).abs() < 1e-6,
        "{actual:?} != {expected:?}"
    );
}

#[test]
fn the_frame_of_a_zoom_group_is_the_box_seen_through_its_camera() {
    // Zoom 2 about (300, 40): the 400×200 box at (100, 100) shows 200×100 of the content, with
    // (300, 40) at its centre.
    let scene = scene(vec![group(
        1,
        100,
        100,
        zoomed(2.0, Some((300, 40))),
        vec![rect(2, 0, 0, 40, 40)],
    )]);
    let resolved = resolve_flat(&scene, 0.0);
    let frame = resolved
        .camera_frame(Some(&id("group", 1)), false, 12.0)
        .unwrap();
    // Content (200, -10)..(400, 90) is drawn at the group's place, offset (100, 100).
    assert_point(frame.corners[0], (300.0, 90.0));
    assert_point(frame.corners[1], (500.0, 90.0));
    assert_point(frame.corners[2], (500.0, 190.0));
    assert_point(frame.corners[3], (300.0, 190.0));
    // 12 px in from the bottom right corner, along both edges.
    assert_point(frame.handle, (488.0, 178.0));
    assert_eq!(frame.label, "2×");
}

#[test]
fn the_label_shows_the_zoom_and_whether_it_is_keyed() {
    let scene = scene(vec![group(1, 0, 0, zoomed(2.75, None), vec![])]);
    let resolved = resolve_flat(&scene, 800.0);
    let name = |keyed| {
        resolved
            .camera_frame(Some(&id("group", 1)), keyed, 12.0)
            .unwrap()
            .label
    };
    assert_eq!(name(false), "2.8×");
    // 800 ms is frame 24 at 30 frames a second.
    assert_eq!(name(true), "◆ f 24 · 2.8×");
}

#[test]
fn the_slide_cameras_frame_is_the_slide_seen_through_it() {
    // At 2× about (480, 270), the slide shows the content from (0, 0) to (960, 540).
    let resolved = resolve_flat(&with_slide_camera(vec![rect(1, 100, 50, 40, 20)]), 0.0);
    let frame = resolved.camera_frame(None, false, 12.0).unwrap();
    assert_point(frame.corners[0], (0.0, 0.0));
    assert_point(frame.corners[2], (960.0, 540.0));
    assert_eq!(frame.label, "2×");
}

#[test]
fn a_frame_at_one_is_the_box_and_the_handle_is_inside_it() {
    // A focus at the box centre makes it a zoom group at 1×.
    let scene = scene(vec![group(
        1,
        100,
        100,
        zoomed(1.0, Some((200, 100))),
        vec![],
    )]);
    let resolved = resolve_flat(&scene, 0.0);
    let frame = resolved
        .camera_frame(Some(&id("group", 1)), false, 12.0)
        .unwrap();
    assert_point(frame.corners[0], (100.0, 100.0));
    assert_point(frame.corners[2], (500.0, 300.0));
    assert!(frame.handle.0 < 500.0 && frame.handle.1 < 300.0);
    assert!(frame.handle.0 > 100.0 && frame.handle.1 > 100.0);
    assert_eq!(frame.label, "1×");
}
