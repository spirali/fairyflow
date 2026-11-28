//! Resizing by dragging handles (feature 022). Whether the echo replays to the same document
//! is checked through the real console in `tests/python/test_resize_echo.py`.

mod support;

use fairyflow_core::expr::Expr;
use fairyflow_core::{
    Color, Coord, Ease, Element, ElementId, ElementKind, Group, Image, Key, Op, Placement, PropKey,
    Property, Ratio, Rect, Transform, Value,
};
use fairyflow_server::protocol::{
    ClientMessage, ConsoleLineKind, OverlayResize, ServerMessage, Tool,
};
use fairyflow_server::session::Session;
use support::eid;
use support::*;

fn project() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let session = session_at(&dir.path().join("talk"));
    (dir, session)
}

fn px(value: i32) -> Coord {
    Coord::from_pixels(value)
}

fn id(text: &str) -> ElementId {
    ElementId::parse(text).unwrap()
}

fn element(s: &Session, name: &str) -> Element {
    s.document()
        .scene(s.current_scene())
        .unwrap()
        .element(&id(name))
        .unwrap()
        .clone()
}

fn rect_size(s: &Session, name: &str) -> (f64, f64) {
    let ElementKind::Rect(rect) = element(s, name).kind().clone() else {
        panic!("{name} is not a rectangle");
    };
    (rect.w().to_f64(), rect.h().to_f64())
}

/// A handle's place on the slide, by its index: tl, t, tr, r, br, b, bl, l.
fn handle(s: &Session, name: &str, index: usize) -> (f64, f64) {
    let resolved = s.resolved_for_tests();
    let current = resolved.get(&id(name)).unwrap();
    let b = current.local_bounds;
    let (hx, hy) = [
        (0.0, 0.0),
        (0.5, 0.0),
        (1.0, 0.0),
        (1.0, 0.5),
        (1.0, 1.0),
        (0.5, 1.0),
        (0.0, 1.0),
        (0.0, 0.5),
    ][index];
    current.transform.apply(b.x + hx * b.w, b.y + hy * b.h)
}

const TL: usize = 0;
const R: usize = 3;
const BR: usize = 4;
const L: usize = 7;

fn select(s: &mut Session, names: &[&str]) {
    s.handle(ClientMessage::Select {
        ids: names.iter().map(|n| eid(n)).collect(),
    });
}

/// Presses on the handle and drags by `(dx, dy)` slide pixels. Shift is held with `free`.
fn pull(s: &mut Session, name: &str, index: usize, (dx, dy): (f64, f64), free: bool) {
    let (x, y) = handle(s, name, index);
    down(s, x, y, Tool::Select, false);
    for _ in 0..2 {
        s.handle(ClientMessage::PointerMove {
            x: x + dx,
            y: y + dy,
            snap: false,
            constrain: free,
            alt: false,
        });
    }
    s.handle(ClientMessage::PointerUp {
        x: x + dx,
        y: y + dy,
        snap: false,
        constrain: free,
        alt: false,
    });
}

fn echoes(s: &mut Session) -> Vec<String> {
    s.take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::ConsoleLine {
                kind: ConsoleLineKind::Echo,
                text,
                ..
            } => Some(text),
            _ => None,
        })
        .collect()
}

fn insert(s: &mut Session, element: Element) {
    let scene = s.current_scene().clone();
    let index = s.document().scene(&scene).unwrap().elements().len();
    s.commit_for_tests(vec![Op::InsertElement {
        scene,
        parent: None,
        index,
        element,
    }])
    .unwrap();
}

fn bind(s: &mut Session, name: &str, key: PropKey, text: &str) {
    let scene = s.current_scene().clone();
    s.commit_for_tests(vec![Op::SetExpression {
        scene,
        element: id(name),
        key,
        expr: Some(Expr::parse(text, key).unwrap()),
    }])
    .unwrap();
}

fn rect_at(name: u64, x: i32, y: i32, w: i32, h: i32) -> Element {
    Element::new(
        ElementId::new("rect", name),
        Placement::at(px(x), px(y)),
        ElementKind::Rect(Rect::new(
            (px(w), px(h)),
            Color::from_rgba8(1, 2, 3, 255),
            None,
            Coord::ZERO,
        )),
    )
}

#[test]
fn the_right_edge_widens_the_rectangle_in_one_undo_step_and_echoes_it() {
    let (_dir, mut s) = project();
    draw(&mut s, 100.0, 100.0);
    s.take_outbound();
    pull(&mut s, "rect1", R, (50.0, 0.0), false);
    assert_eq!(rect_size(&s, "rect1"), (150.0, 100.0));
    assert_eq!(rect_position(&s, "rect1"), (100.0, 100.0));
    assert_eq!(echoes(&mut s), ["rect1.w = 150"]);
    s.handle(ClientMessage::Undo);
    assert_eq!(rect_size(&s, "rect1"), (100.0, 100.0));
}

#[test]
fn the_top_left_corner_keeps_the_bottom_right_one_where_it_was() {
    let (_dir, mut s) = project();
    draw(&mut s, 100.0, 100.0);
    s.take_outbound();
    pull(&mut s, "rect1", TL, (-20.0, -30.0), false);
    assert_eq!(rect_size(&s, "rect1"), (120.0, 130.0));
    assert_eq!(rect_position(&s, "rect1"), (80.0, 70.0));
    assert_eq!(
        echoes(&mut s),
        ["rect1.w = 120; rect1.h = 130; rect1.move(-20, -30)"]
    );
    assert_eq!(handle(&s, "rect1", BR), (200.0, 200.0));
}

#[test]
fn a_rotated_rectangle_resizes_along_its_own_sides_and_the_far_side_stays() {
    let (_dir, mut s) = project();
    draw(&mut s, 400.0, 300.0);
    let scene = s.current_scene().clone();
    s.commit_for_tests(vec![Op::SetTransform {
        scene,
        id: id("rect1"),
        transform: Transform::new(
            Ratio::from_f64(1.0).unwrap(),
            Ratio::from_f64(1.0).unwrap(),
            Coord::from_f64(30.0).unwrap(),
            Ratio::from_f64(1.0).unwrap(),
        ),
    }])
    .unwrap();
    let before = handle(&s, "rect1", L);
    pull(&mut s, "rect1", TL, (-40.0, -25.0), false);
    let after = handle(&s, "rect1", L);
    let (w, h) = rect_size(&s, "rect1");
    assert!(w > 100.0 && h > 100.0, "{w}×{h}");
    // The opposite corner (bottom right) did not move on the slide.
    let corner = handle(&s, "rect1", BR);
    let original = {
        let t = 30f64.to_radians();
        // The unmoved corner: the rotation of the (100, 100) corner about the box center.
        let (cx, cy) = (450.0, 350.0);
        let (ox, oy) = (50.0, 50.0);
        (
            cx + ox * t.cos() - oy * t.sin(),
            cy + ox * t.sin() + oy * t.cos(),
        )
    };
    assert!((corner.0 - original.0).abs() < 0.5 && (corner.1 - original.1).abs() < 0.5);
    let _ = (before, after);
}

#[test]
fn an_image_corner_keeps_the_proportions_unless_shift_is_held() {
    let (_dir, mut s) = project();
    let add = |s: &mut Session, name: u64, x: i32| {
        insert(
            s,
            Element::new(
                ElementId::new("img", name),
                Placement::at(px(x), px(10)),
                ElementKind::Image(Image::new("a.png", Some(px(100)), Some(px(300)))),
            ),
        )
    };
    add(&mut s, 1, 10);
    add(&mut s, 2, 600);
    let size = |s: &Session, name: &str| match element(s, name).kind() {
        ElementKind::Image(image) => (image.w().map(Coord::to_f64), image.h().map(Coord::to_f64)),
        _ => panic!(),
    };
    select(&mut s, &["img1"]);
    pull(&mut s, "img1", BR, (60.0, 0.0), false);
    assert_eq!(size(&s, "img1"), (Some(160.0), Some(480.0)));
    select(&mut s, &["img2"]);
    pull(&mut s, "img2", BR, (60.0, 0.0), true);
    assert_eq!(size(&s, "img2"), (Some(160.0), Some(300.0)));
}

#[test]
fn an_image_with_an_automatic_height_changes_only_its_width_on_a_corner() {
    let (_dir, mut s) = project();
    insert(
        &mut s,
        Element::new(
            ElementId::new("img", 1),
            Placement::at(px(10), px(10)),
            ElementKind::Image(Image::new("a.png", Some(px(100)), None)),
        ),
    );
    select(&mut s, &["img1"]);
    pull(&mut s, "img1", BR, (40.0, 30.0), false);
    let ElementKind::Image(image) = element(&s, "img1").kind().clone() else {
        panic!()
    };
    assert_eq!((image.w(), image.h()), (Some(px(140)), None));
}

#[test]
fn a_width_that_is_fill_takes_an_offset_and_a_driven_one_is_refused_with_a_hint() {
    let (_dir, mut s) = project();
    insert(&mut s, rect_at(1, 100, 100, 100, 50));
    insert(&mut s, rect_at(2, 100, 300, 100, 50));
    bind(&mut s, "rect1", PropKey::W, "fill");
    bind(&mut s, "rect2", PropKey::W, "rect1.w * 2");
    select(&mut s, &["rect1"]);
    s.take_outbound();
    pull(&mut s, "rect1", R, (20.0, 0.0), false);
    assert_eq!(
        element(&s, "rect1").expr(PropKey::W).unwrap().text(),
        "fill + 20"
    );
    assert_eq!(echoes(&mut s), ["rect1.w = expr(\"fill + 20\")"]);

    select(&mut s, &["rect2"]);
    s.take_outbound();
    let (x, y) = handle(&s, "rect2", R);
    down(&mut s, x, y, Tool::Select, false);
    s.handle(ClientMessage::PointerMove {
        x: x + 30.0,
        y,
        snap: false,
        constrain: false,
        alt: false,
    });
    let hints: Vec<Option<String>> = s
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::EditHint { text } => Some(text),
            _ => None,
        })
        .collect();
    assert!(
        hints
            .iter()
            .any(|h| h.as_deref() == Some("w is driven by an expression")),
        "{hints:?}"
    );
    s.handle(ClientMessage::PointerUp {
        x: x + 30.0,
        y,
        snap: false,
        constrain: false,
        alt: false,
    });
    assert_eq!(
        element(&s, "rect2").expr(PropKey::W).unwrap().text(),
        "rect1.w * 2"
    );
}

#[test]
fn a_keyed_group_width_is_edited_as_a_key() {
    let (_dir, mut s) = project();
    let group = Element::new(
        ElementId::new("group", 1),
        Placement::at(px(100), px(100)),
        ElementKind::Group(Group::default().with_size(Some(px(100)), Some(px(50)))),
    )
    .with_children(vec![rect_at(1, 0, 0, 100, 50)]);
    insert(&mut s, group);
    let scene = s.current_scene().clone();
    let seg = s.document().scene(&scene).unwrap().segments()[0]
        .id()
        .clone();
    let key = |at, v: f64| Key {
        seg: seg.clone(),
        at,
        v: Value::Number(Ratio::from_f64(v).unwrap()),
        ease: Ease::Linear,
    };
    s.commit_for_tests(vec![Op::SetTrack {
        scene,
        id: id("group1"),
        property: Property::W,
        track: vec![key(0, 100.0), key(1000, 200.0)],
    }])
    .unwrap();
    select(&mut s, &["group1"]);
    pull(&mut s, "group1", R, (50.0, 0.0), false);
    let owner = element(&s, "group1");
    let track = owner.track(Property::W).unwrap();
    assert_eq!(track[0].v, Value::Number(Ratio::from_f64(150.0).unwrap()));
    let ElementKind::Group(group) = owner.kind() else {
        panic!()
    };
    assert_eq!(group.w(), Some(px(100)), "the stored width is untouched");
}

#[test]
fn a_group_sized_by_its_children_gets_both_sizes() {
    let (_dir, mut s) = project();
    let group = Element::new(
        ElementId::new("group", 1),
        Placement::at(px(100), px(100)),
        ElementKind::Group(Group::default()),
    )
    .with_children(vec![rect_at(1, 0, 0, 100, 50), rect_at(2, 120, 0, 80, 50)]);
    insert(&mut s, group);
    select(&mut s, &["group1"]);
    pull(&mut s, "group1", R, (40.0, 0.0), false);
    let ElementKind::Group(group) = element(&s, "group1").kind().clone() else {
        panic!()
    };
    assert_eq!((group.w(), group.h()), (Some(px(240)), Some(px(50))));
}

#[test]
fn the_child_of_a_row_only_changes_its_size() {
    let (_dir, mut s) = project();
    let auto = |mut e: Element| {
        e = e.with_placement(Placement::Auto { align: None });
        e
    };
    let row = Element::new(
        ElementId::new("group", 1),
        Placement::at(px(100), px(100)),
        ElementKind::Group(Group::run(
            fairyflow_core::Direction::Row,
            Ratio::ZERO,
            px(10),
            true,
        )),
    )
    .with_children(vec![
        auto(rect_at(1, 0, 0, 100, 50)),
        auto(rect_at(2, 0, 0, 80, 50)),
    ]);
    insert(&mut s, row);
    select(&mut s, &["rect1"]);
    pull(&mut s, "rect1", TL, (-20.0, 0.0), false);
    assert_eq!(rect_size(&s, "rect1"), (120.0, 50.0));
    assert!(matches!(
        element(&s, "rect1").placement(),
        Placement::Auto { .. }
    ));
}

#[test]
fn a_size_never_goes_below_one_and_does_not_turn_over() {
    let (_dir, mut s) = project();
    draw(&mut s, 100.0, 100.0);
    pull(&mut s, "rect1", L, (500.0, 0.0), false);
    assert_eq!(rect_size(&s, "rect1"), (1.0, 100.0));
    // The right edge stayed.
    assert_eq!(rect_position(&s, "rect1"), (199.0, 100.0));
}

#[test]
fn escape_cancels_a_resize() {
    let (_dir, mut s) = project();
    draw(&mut s, 100.0, 100.0);
    let (x, y) = handle(&s, "rect1", R);
    down(&mut s, x, y, Tool::Select, false);
    s.handle(ClientMessage::PointerMove {
        x: x + 80.0,
        y,
        snap: false,
        constrain: false,
        alt: false,
    });
    s.handle(ClientMessage::CancelGesture);
    s.handle(ClientMessage::PointerUp {
        x: x + 80.0,
        y,
        snap: false,
        constrain: false,
        alt: false,
    });
    assert_eq!(rect_size(&s, "rect1"), (100.0, 100.0));
    s.handle(ClientMessage::Undo);
    assert!(element_ids(&s).is_empty(), "only the drawing was one step");
}

fn resize_of(s: &mut Session) -> Option<OverlayResize> {
    s.next_render();
    s.take_outbound().into_iter().find_map(|m| match m {
        ServerMessage::Geometry { overlay, seq, .. } => {
            s.handle(ClientMessage::FrameAck { seq });
            Some(overlay.and_then(|o| o.resize))
        }
        _ => None,
    })?
}

#[test]
fn handles_are_sent_for_one_box_element_only() {
    use fairyflow_core::{Text, TextStyle};
    let (_dir, mut s) = project();
    draw(&mut s, 100.0, 100.0);
    draw(&mut s, 400.0, 100.0);
    insert(
        &mut s,
        Element::new(
            ElementId::new("text", 1),
            Placement::at(px(10), px(500)),
            ElementKind::Text(Text::new("hi", TextStyle::default())),
        ),
    );
    select(&mut s, &["rect1"]);
    let handles = resize_of(&mut s).expect("handles for a rectangle");
    assert_eq!(handles.id, "rect1");
    assert_eq!(handles.handles[R], [200.0, 150.0]);
    assert_eq!(handles.handles[TL], [100.0, 100.0]);
    select(&mut s, &["rect1", "rect2"]);
    assert!(resize_of(&mut s).is_none(), "none for two elements");
    select(&mut s, &["text1"]);
    assert!(resize_of(&mut s).is_none(), "none for a text");
}
