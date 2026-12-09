//! The flat view and the camera frame (feature 036, US4). The group is 400×200 at (100, 100),
//! zoomed 2× about its centre, so as played it shows content (100, 50)–(300, 150) and the flat
//! view draws its frame from (200, 150) to (400, 250).

mod support;

use fairyflow_core::{
    Color, Coord, Element, ElementId, ElementKind, Group, Op, Placement, Property, Ratio, Rect,
};
use fairyflow_server::protocol::{
    CameraFrameView, ClientMessage, ConsoleLineKind, ServerMessage, Tool, ViewMode,
};
use fairyflow_server::session::Session;
use support::*;

fn px(v: i32) -> Coord {
    Coord::from_pixels(v)
}

fn setup() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session_at(&dir.path().join("talk"));
    let scene = s.current_scene().clone();
    let child = Element::new(
        ElementId::new("rect", 1),
        Placement::at(px(100), px(50)),
        ElementKind::Rect(Rect::new(
            (px(40), px(40)),
            Color::from_rgba8(1, 2, 3, 255),
            None,
            Coord::ZERO,
        )),
    );
    let group = Element::new(
        ElementId::new("group", 1),
        Placement::at(px(100), px(100)),
        ElementKind::Group(
            Group::default()
                .with_size(Some(px(400)), Some(px(200)))
                .with_zoom(Ratio::from_f64(2.0).unwrap()),
        ),
    )
    .with_children(vec![child]);
    s.commit_for_tests(vec![Op::InsertElement {
        scene,
        parent: None,
        index: 0,
        element: group,
    }])
    .unwrap();
    s.take_outbound();
    (dir, s)
}

fn flat(s: &mut Session, on: bool) {
    s.handle(ClientMessage::SetViewMode {
        mode: if on {
            ViewMode::Flat
        } else {
            ViewMode::AsPlayed
        },
    });
}

fn frame(s: &mut Session) -> Option<CameraFrameView> {
    s.next_render();
    s.take_outbound().into_iter().find_map(|m| match m {
        ServerMessage::Geometry {
            camera_frame, seq, ..
        } => {
            s.handle(ClientMessage::FrameAck { seq });
            Some(camera_frame)
        }
        _ => None,
    })?
}

fn echoes(messages: &[ServerMessage]) -> Vec<String> {
    messages
        .iter()
        .filter_map(|m| match m {
            ServerMessage::ConsoleLine {
                kind: ConsoleLineKind::Echo,
                text,
                ..
            } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn select(s: &mut Session, id: &str) {
    s.handle(ClientMessage::Select { ids: vec![eid(id)] });
}

fn group(s: &Session) -> (f64, Option<(f64, f64)>) {
    let scene = s.document().scene(s.current_scene()).unwrap();
    match scene.element(&eid("group1")).unwrap().kind() {
        ElementKind::Group(g) => (
            g.zoom().to_f64(),
            g.focus().map(|(x, y)| (x.to_f64(), y.to_f64())),
        ),
        _ => unreachable!(),
    }
}

#[test]
fn only_the_canvas_evaluation_is_flat() {
    let (_dir, mut s) = setup();
    let id = eid("group1");
    assert!(s.resolved_for_tests().get(&id).unwrap().content.is_some());
    flat(&mut s, true);
    let flat_scene = s.resolved_for_tests();
    assert!(flat_scene.get(&id).unwrap().content.is_none());
    // The camera is still known, for the frame.
    assert!(flat_scene.get(&id).unwrap().played_camera.is_some());
    flat(&mut s, false);
    assert!(s.resolved_for_tests().get(&id).unwrap().content.is_some());
}

#[test]
fn the_frame_shows_only_in_the_flat_view_for_a_zoom_group_or_the_slide() {
    let (_dir, mut s) = setup();
    select(&mut s, "group1");
    assert!(frame(&mut s).is_none(), "as played");
    flat(&mut s, true);
    let shown = frame(&mut s).expect("a frame");
    assert_eq!(shown.corners[0], [200.0, 150.0]);
    assert_eq!(shown.corners[2], [400.0, 250.0]);
    assert_eq!(shown.label, "2×");

    s.handle(ClientMessage::Select { ids: Vec::new() });
    assert!(frame(&mut s).is_none(), "nothing selected");
    s.handle(ClientMessage::SelectSlide);
    let slide = frame(&mut s).expect("the slide's frame");
    assert_eq!(slide.corners[0], [0.0, 0.0]);
    assert_eq!(slide.label, "1×");
}

#[test]
fn a_child_drag_in_the_flat_view_moves_by_the_unzoomed_delta() {
    let (_dir, mut s) = setup();
    flat(&mut s, true);
    select(&mut s, "rect1");
    // Flat, the child is at (200, 150)–(240, 190). 30 right and 10 down is 30 and 10 inside.
    drag(&mut s, (220.0, 170.0), (250.0, 180.0), Tool::Select);
    assert_eq!(rect_position_in_group(&s), (130.0, 60.0));
}

fn rect_position_in_group(s: &Session) -> (f64, f64) {
    let scene = s.document().scene(s.current_scene()).unwrap();
    match scene.element(&eid("rect1")).unwrap().placement() {
        Placement::Absolute { x, y } => (x.to_f64(), y.to_f64()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_border_drag_sets_the_focus_without_rec_and_keys_it_with_rec() {
    let (_dir, mut s) = setup();
    flat(&mut s, true);
    select(&mut s, "group1");
    s.take_outbound();
    // The top border, 40 right and 20 down: the focus follows from the centre (200, 100).
    drag(&mut s, (300.0, 150.0), (340.0, 170.0), Tool::Select);
    assert_eq!(echoes(&s.take_outbound()), ["group1.focus = (240, 120)"]);
    assert_eq!(group(&s).1, Some((240.0, 120.0)));

    s.handle(ClientMessage::Undo);
    assert_eq!(group(&s).1, None, "one undo step");

    s.handle(ClientMessage::SetRecord { on: true });
    s.take_outbound();
    drag(&mut s, (300.0, 150.0), (340.0, 170.0), Tool::Select);
    assert_eq!(echoes(&s.take_outbound()), ["group1.key(focus=(240, 120))"]);
    let scene = s.document().scene(s.current_scene()).unwrap();
    assert!(
        scene
            .element(&eid("group1"))
            .unwrap()
            .track(Property::Focus)
            .is_some()
    );
}

#[test]
fn a_handle_drag_writes_both_keeps_the_proportions_and_is_one_undo_step() {
    let (_dir, mut s) = setup();
    flat(&mut s, true);
    select(&mut s, "group1");
    let shown = frame(&mut s).unwrap();
    let (hx, hy) = (shown.handle[0], shown.handle[1]);
    // The frame is 200×100: 200 right and 100 down makes it the whole 400×200 box, zoom 1,
    // with its top left corner still at content (100, 50).
    drag(&mut s, (hx, hy), (hx + 200.0, hy + 100.0), Tool::Select);
    assert_eq!(
        echoes(&s.take_outbound()),
        ["group1.zoom = 1; group1.focus = (300, 150)"]
    );
    assert_eq!(group(&s), (1.0, Some((300.0, 150.0))));
    s.handle(ClientMessage::Undo);
    assert_eq!(group(&s), (2.0, None));
}

#[test]
fn with_nothing_selected_a_drag_in_the_flat_view_is_a_marquee() {
    let (_dir, mut s) = setup();
    flat(&mut s, true);
    s.handle(ClientMessage::Select { ids: Vec::new() });
    drag(&mut s, (50.0, 50.0), (600.0, 400.0), Tool::Select);
    assert_eq!(s.selection(), [eid("group1")]);
}
