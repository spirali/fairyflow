mod support;

use ff2_server::protocol::{ClientMessage, Tool};
use support::*;

fn project() -> (tempfile::TempDir, ff2_server::session::Session) {
    let dir = tempfile::tempdir().unwrap();
    let session = session_at(&dir.path().join("talk"));
    (dir, session)
}

#[test]
fn drawing_creates_a_selected_rectangle_spanning_the_drag() {
    let (_dir, mut session) = project();
    drag(&mut session, (300.0, 200.0), (100.0, 150.0), Tool::Rect);
    assert_eq!(element_ids(&session), ["rect1"]);
    assert_eq!(session.selection()[0].as_str(), "rect1");
    assert_eq!(rect_position(&session, "rect1"), (100.0, 150.0));
}

#[test]
fn a_movement_under_four_screen_pixels_makes_a_default_rectangle() {
    let (_dir, mut session) = project();
    // The slide is 960 CSS pixels wide, so 4 screen pixels are 8 logical ones.
    drag(&mut session, (500.0, 400.0), (507.0, 400.0), Tool::Rect);
    let scene = session.document().scene(session.current_scene()).unwrap();
    let ff2_core::ElementKind::Rect(rect) = scene.elements()[0].kind() else {
        panic!("expected a rectangle");
    };
    assert_eq!(
        (
            rect.w().px().unwrap().to_f64(),
            rect.h().px().unwrap().to_f64()
        ),
        (200.0, 100.0)
    );
    assert_eq!(rect_position(&session, "rect1").0, 507.0);
}

#[test]
fn dragging_moves_every_selected_element_by_the_same_distance() {
    let (_dir, mut session) = project();
    draw(&mut session, 100.0, 100.0);
    draw(&mut session, 400.0, 100.0);
    down(&mut session, 150.0, 150.0, Tool::Select, false);
    session.handle(ClientMessage::PointerUp {
        x: 150.0,
        y: 150.0,
        snap: false,
        constrain: false,
    });
    down(&mut session, 450.0, 150.0, Tool::Select, true);
    session.handle(ClientMessage::PointerUp {
        x: 450.0,
        y: 150.0,
        snap: false,
        constrain: false,
    });
    assert_eq!(session.selection().len(), 2);
    drag(&mut session, (150.0, 150.0), (200.0, 180.0), Tool::Select);
    assert_eq!(rect_position(&session, "rect1"), (150.0, 130.0));
    assert_eq!(rect_position(&session, "rect2"), (450.0, 130.0));
}

#[test]
fn clicking_empty_slide_clears_the_selection() {
    let (_dir, mut session) = project();
    draw(&mut session, 100.0, 100.0);
    assert_eq!(session.selection().len(), 1);
    down(&mut session, 1000.0, 900.0, Tool::Select, false);
    session.handle(ClientMessage::PointerUp {
        x: 1000.0,
        y: 900.0,
        snap: false,
        constrain: false,
    });
    assert!(session.selection().is_empty());
}

#[test]
fn a_zero_distance_drag_creates_no_undo_step() {
    let (_dir, mut session) = project();
    draw(&mut session, 100.0, 100.0);
    let scene_before = session.document().clone();
    session.handle(ClientMessage::Undo);
    session.handle(ClientMessage::Redo);
    assert_eq!(session.document(), &scene_before);
    drag(&mut session, (150.0, 150.0), (150.0, 150.0), Tool::Select);
    // One undo removes the rectangle, so the drag added no step.
    session.handle(ClientMessage::Undo);
    assert!(element_ids(&session).is_empty());
    assert!(!session.can_undo());
}

#[test]
fn a_drag_out_and_back_creates_no_undo_step() {
    let (_dir, mut session) = project();
    draw(&mut session, 100.0, 100.0);
    down(&mut session, 150.0, 150.0, Tool::Select, false);
    session.handle(ClientMessage::PointerMove {
        x: 400.0,
        y: 400.0,
        snap: false,
        constrain: false,
    });
    session.handle(ClientMessage::PointerUp {
        x: 150.0,
        y: 150.0,
        snap: false,
        constrain: false,
    });
    assert_eq!(rect_position(&session, "rect1"), (100.0, 100.0));
    session.handle(ClientMessage::Undo);
    assert!(!session.can_undo());
}

#[test]
fn escape_cancels_a_drag_without_an_undo_step() {
    let (_dir, mut session) = project();
    draw(&mut session, 100.0, 100.0);
    down(&mut session, 150.0, 150.0, Tool::Select, false);
    session.handle(ClientMessage::PointerMove {
        x: 400.0,
        y: 400.0,
        snap: false,
        constrain: false,
    });
    session.handle(ClientMessage::CancelGesture);
    session.handle(ClientMessage::PointerUp {
        x: 400.0,
        y: 400.0,
        snap: false,
        constrain: false,
    });
    assert_eq!(rect_position(&session, "rect1"), (100.0, 100.0));
    session.handle(ClientMessage::Undo);
    assert!(element_ids(&session).is_empty());
}

#[test]
fn nothing_changes_on_disk_until_a_drag_is_committed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let mut session = session_at(&root);
    draw(&mut session, 100.0, 100.0);
    session.flush().unwrap();
    let before = snapshot(&root);
    down(&mut session, 150.0, 150.0, Tool::Select, false);
    session.handle(ClientMessage::PointerMove {
        x: 400.0,
        y: 400.0,
        snap: false,
        constrain: false,
    });
    session.flush().unwrap();
    assert_eq!(before, snapshot(&root));
    assert!(session.save_deadline().is_none());
    session.handle(ClientMessage::PointerUp {
        x: 400.0,
        y: 400.0,
        snap: false,
        constrain: false,
    });
    assert!(session.save_deadline().is_some());
    session.flush().unwrap();
    assert_ne!(before, snapshot(&root));
}

#[test]
fn new_ids_never_match_one_undo_could_restore() {
    let (_dir, mut session) = project();
    draw(&mut session, 100.0, 100.0);
    draw(&mut session, 300.0, 100.0);
    session.handle(ClientMessage::Undo);
    assert_eq!(element_ids(&session), ["rect1"]);
    draw(&mut session, 500.0, 100.0);
    assert_eq!(element_ids(&session), ["rect1", "rect3"]);
}

#[test]
fn delete_selection_is_one_undo_step() {
    let (_dir, mut session) = project();
    draw(&mut session, 100.0, 100.0);
    draw(&mut session, 300.0, 100.0);
    session.handle(ClientMessage::Select {
        ids: vec!["rect1".into(), "rect2".into()],
    });
    session.handle(ClientMessage::DeleteSelection);
    assert!(element_ids(&session).is_empty());
    assert!(session.selection().is_empty());
    session.handle(ClientMessage::Undo);
    assert_eq!(element_ids(&session), ["rect1", "rect2"]);
}

#[test]
fn frames_after_the_first_cover_only_the_changed_region() {
    let (_dir, mut session) = project();
    let first = session.next_render().unwrap();
    assert!(first.regions.is_none());
    session.handle(ClientMessage::FrameAck { seq: first.seq });
    draw(&mut session, 100.0, 100.0);
    let second = session.next_render().unwrap();
    let regions = second.regions.unwrap();
    assert_eq!(regions.len(), 1);
    let region = regions[0];
    assert!(region.width < 200 && region.height < 200, "{region:?}");
    assert!(session.next_render().is_none(), "one frame in flight");
}
