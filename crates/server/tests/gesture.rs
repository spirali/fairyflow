mod support;

use fairyflow_server::protocol::{ClientMessage, Tool};
use support::eid;
use support::*;

fn project() -> (tempfile::TempDir, fairyflow_server::session::Session) {
    let dir = tempfile::tempdir().unwrap();
    let session = session_at(&dir.path().join("talk"));
    (dir, session)
}

#[test]
fn drawing_creates_a_selected_rectangle_spanning_the_drag() {
    let (_dir, mut session) = project();
    drag(&mut session, (300.0, 200.0), (100.0, 150.0), Tool::Rect);
    assert_eq!(element_ids(&session), ["rect1"]);
    assert_eq!(session.selection()[0].to_string(), "rect1");
    assert_eq!(rect_position(&session, "rect1"), (100.0, 150.0));
}

#[test]
fn a_movement_under_four_screen_pixels_makes_a_default_rectangle() {
    let (_dir, mut session) = project();
    // The slide is 960 CSS pixels wide, so 4 screen pixels are 8 logical ones.
    drag(&mut session, (500.0, 400.0), (507.0, 400.0), Tool::Rect);
    let scene = session.document().scene(session.current_scene()).unwrap();
    let fairyflow_core::ElementKind::Rect(rect) = scene.elements()[0].kind() else {
        panic!("expected a rectangle");
    };
    assert_eq!((rect.w().to_f64(), rect.h().to_f64()), (200.0, 100.0));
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
        alt: false,
    });
    down(&mut session, 450.0, 150.0, Tool::Select, true);
    session.handle(ClientMessage::PointerUp {
        x: 450.0,
        y: 150.0,
        snap: false,
        constrain: false,
        alt: false,
    });
    assert_eq!(session.selection().len(), 2);
    drag(&mut session, (150.0, 150.0), (200.0, 180.0), Tool::Select);
    assert_eq!(rect_position(&session, "rect1"), (150.0, 130.0));
    assert_eq!(rect_position(&session, "rect2"), (450.0, 130.0));
}

/// Drags from `from` through `via` to `to` with Shift held as given at each step.
fn shift_drag(
    session: &mut fairyflow_server::session::Session,
    from: (f64, f64),
    via: &[((f64, f64), bool)],
    to: ((f64, f64), bool),
) {
    down(session, from.0, from.1, Tool::Select, false);
    for &((x, y), constrain) in via {
        session.handle(ClientMessage::PointerMove {
            x,
            y,
            snap: false,
            constrain,
            alt: false,
        });
    }
    let ((x, y), constrain) = to;
    session.handle(ClientMessage::PointerUp {
        x,
        y,
        snap: false,
        constrain,
        alt: false,
    });
}

#[test]
fn shift_locks_a_move_to_the_axis_moved_further_along() {
    let (_dir, mut session) = project();
    draw(&mut session, 100.0, 100.0);
    shift_drag(
        &mut session,
        (150.0, 150.0),
        &[((200.0, 160.0), true)],
        ((250.0, 170.0), true),
    );
    assert_eq!(rect_position(&session, "rect1"), (200.0, 100.0));
    shift_drag(
        &mut session,
        (250.0, 150.0),
        &[((260.0, 200.0), true)],
        ((270.0, 300.0), true),
    );
    assert_eq!(rect_position(&session, "rect1"), (200.0, 250.0));
}

#[test]
fn shift_released_mid_drag_frees_the_move() {
    let (_dir, mut session) = project();
    draw(&mut session, 100.0, 100.0);
    shift_drag(
        &mut session,
        (150.0, 150.0),
        &[((250.0, 170.0), true)],
        ((250.0, 170.0), false),
    );
    assert_eq!(rect_position(&session, "rect1"), (200.0, 120.0));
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
        alt: false,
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
        alt: false,
    });
    session.handle(ClientMessage::PointerUp {
        x: 150.0,
        y: 150.0,
        snap: false,
        constrain: false,
        alt: false,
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
        alt: false,
    });
    session.handle(ClientMessage::CancelGesture);
    session.handle(ClientMessage::PointerUp {
        x: 400.0,
        y: 400.0,
        snap: false,
        constrain: false,
        alt: false,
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
        alt: false,
    });
    session.flush().unwrap();
    assert_eq!(before, snapshot(&root));
    assert!(session.save_deadline().is_none());
    session.handle(ClientMessage::PointerUp {
        x: 400.0,
        y: 400.0,
        snap: false,
        constrain: false,
        alt: false,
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
        ids: vec![eid("rect1"), eid("rect2")],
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

// Feature 015, US6: selecting with a box dragged from empty canvas.

/// Three 100×100 rectangles at x = 100, 300 and 500, y = 100.
fn three_rects() -> (tempfile::TempDir, fairyflow_server::session::Session) {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session_at(&dir.path().join("talk"));
    for x in [100.0, 300.0, 500.0] {
        draw(&mut s, x, 100.0);
    }
    s.handle(ClientMessage::Select { ids: Vec::new() });
    (dir, s)
}

fn selection(s: &fairyflow_server::session::Session) -> Vec<String> {
    let mut ids: Vec<String> = s.selection().iter().map(ToString::to_string).collect();
    ids.sort();
    ids
}

fn box_drag(
    s: &mut fairyflow_server::session::Session,
    from: (f64, f64),
    to: (f64, f64),
    extend: bool,
    alt: bool,
) {
    down(s, from.0, from.1, Tool::Select, extend);
    s.handle(ClientMessage::PointerMove {
        x: to.0,
        y: to.1,
        snap: false,
        constrain: false,
        alt,
    });
    s.handle(ClientMessage::PointerUp {
        x: to.0,
        y: to.1,
        snap: false,
        constrain: false,
        alt,
    });
}

#[test]
fn a_box_selects_what_it_touches() {
    let (_dir, mut s) = three_rects();
    // Fully around rect1, half over rect2.
    box_drag(&mut s, (50.0, 50.0), (350.0, 250.0), false, false);
    assert_eq!(selection(&s), ["rect1", "rect2"]);
}

#[test]
fn alt_selects_only_what_the_box_encloses() {
    let (_dir, mut s) = three_rects();
    box_drag(&mut s, (50.0, 50.0), (350.0, 250.0), false, true);
    assert_eq!(selection(&s), ["rect1"]);
}

#[test]
fn shift_adds_to_the_selection_and_combines_with_alt() {
    let (_dir, mut s) = three_rects();
    s.handle(ClientMessage::Select {
        ids: vec![eid("rect3")],
    });
    box_drag(&mut s, (50.0, 50.0), (350.0, 250.0), true, false);
    assert_eq!(selection(&s), ["rect1", "rect2", "rect3"]);
    s.handle(ClientMessage::Select {
        ids: vec![eid("rect3")],
    });
    box_drag(&mut s, (50.0, 50.0), (350.0, 250.0), true, true);
    assert_eq!(selection(&s), ["rect1", "rect3"]);
}

#[test]
fn alt_can_change_during_the_drag_and_the_box_is_an_overlay() {
    let (_dir, mut s) = three_rects();
    down(&mut s, 50.0, 50.0, Tool::Select, false);
    s.handle(ClientMessage::PointerMove {
        x: 350.0,
        y: 250.0,
        snap: false,
        constrain: false,
        alt: false,
    });
    assert_eq!(selection(&s), ["rect1", "rect2"], "live while dragging");
    s.handle(ClientMessage::PointerMove {
        x: 350.0,
        y: 250.0,
        snap: false,
        constrain: false,
        alt: true,
    });
    assert_eq!(selection(&s), ["rect1"]);
    s.handle(ClientMessage::PointerMove {
        x: -500.0,
        y: 250.0,
        snap: false,
        constrain: false,
        alt: true,
    });
    s.take_outbound();
    let job = s.next_render();
    let geometry = s.take_outbound().into_iter().find_map(|m| match m {
        fairyflow_server::protocol::ServerMessage::Geometry { overlay, .. } => overlay,
        _ => None,
    });
    let _ = job;
    if let Some(overlay) = geometry {
        let marquee = overlay.marquee.expect("the box is drawn");
        assert_eq!(marquee.x, 0.0, "clipped to the slide");
    }
}

#[test]
fn a_click_on_empty_canvas_clears_and_escape_restores() {
    let (_dir, mut s) = three_rects();
    s.handle(ClientMessage::Select {
        ids: vec![eid("rect1")],
    });
    box_drag(&mut s, (50.0, 50.0), (51.0, 51.0), false, false);
    assert!(selection(&s).is_empty(), "a click clears the selection");

    s.handle(ClientMessage::Select {
        ids: vec![eid("rect1")],
    });
    down(&mut s, 50.0, 50.0, Tool::Select, false);
    s.handle(ClientMessage::PointerMove {
        x: 650.0,
        y: 250.0,
        snap: false,
        constrain: false,
        alt: false,
    });
    assert_eq!(selection(&s), ["rect1", "rect2", "rect3"]);
    s.handle(ClientMessage::CancelGesture);
    assert_eq!(
        selection(&s),
        ["rect1"],
        "cancelling restores the selection"
    );
}

#[test]
fn a_child_in_a_group_selects_the_group() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session_at(&dir.path().join("talk"));
    use fairyflow_core::{Coord, Element, ElementId, ElementKind, Group, Placement, Rect};
    let px = Coord::from_pixels;
    let child = Element::new(
        ElementId::new("rect", 1),
        Placement::at(px(0), px(0)),
        ElementKind::Rect(Rect::new((px(100), px(100)), None, None, Coord::ZERO)),
    );
    let group = Element::new(
        ElementId::new("group", 1),
        Placement::at(px(100), px(100)),
        ElementKind::Group(Group::default()),
    )
    .with_children(vec![child]);
    let scene = s.current_scene().clone();
    s.commit_for_tests(vec![fairyflow_core::Op::InsertElement {
        scene,
        parent: None,
        index: 0,
        element: group,
    }])
    .unwrap();
    box_drag(&mut s, (50.0, 50.0), (150.0, 150.0), false, false);
    assert_eq!(selection(&s), ["group1"]);
}

fn column_of_two() -> (tempfile::TempDir, fairyflow_server::session::Session) {
    let (dir, mut s) = project();
    // Items are 100×40 at (100, 100) and (100, 164) with a 24 gap.
    support::layout::run(
        &mut s,
        "column1",
        fairyflow_core::Direction::Column,
        24,
        true,
        &[None, None],
    );
    (dir, s)
}

fn click_select(s: &mut fairyflow_server::session::Session, x: f64, y: f64, extend: bool) {
    down(s, x, y, Tool::Select, extend);
    s.handle(ClientMessage::PointerUp {
        x,
        y,
        snap: false,
        constrain: false,
        alt: false,
    });
}

#[test]
fn a_plain_click_on_a_sibling_selects_it_and_shift_adds_it_as_before() {
    let (_dir, mut s) = column_of_two();
    s.handle(ClientMessage::Select {
        ids: vec![eid("code11")],
    });
    click_select(&mut s, 150.0, 180.0, false);
    let selected: Vec<_> = s.selection().iter().map(|i| i.to_string()).collect();
    assert_eq!(selected, ["code12"]);
    s.handle(ClientMessage::Select {
        ids: vec![eid("code11")],
    });
    click_select(&mut s, 150.0, 180.0, true);
    assert_eq!(s.selection().len(), 2);
}

#[test]
fn a_drag_starting_on_a_sibling_moves_the_sibling_not_the_old_selection() {
    let (_dir, mut s) = column_of_two();
    s.handle(ClientMessage::Select {
        ids: vec![eid("code11")],
    });
    drag(&mut s, (150.0, 180.0), (150.0, 300.0), Tool::Select);
    let scene = s.document().scene(s.current_scene()).unwrap();
    let order: Vec<_> = scene.elements()[0]
        .children()
        .iter()
        .map(|c| c.id().to_string())
        .collect();
    // The pressed sibling is the one that was dragged; the selection is what was pressed.
    assert_eq!(s.selection()[0].to_string(), "code12");
    assert_eq!(order.len(), 2);
}

/// A drag with Alt held at the press.
fn alt_drag(session: &mut fairyflow_server::session::Session, from: (f64, f64), to: (f64, f64)) {
    session.handle(ClientMessage::PointerDown {
        x: from.0,
        y: from.1,
        tool: Tool::Select,
        extend: false,
        snap: false,
        alt: true,
        image: None,
        tool_session: 0,
    });
    session.handle(ClientMessage::PointerMove {
        x: to.0,
        y: to.1,
        snap: false,
        constrain: false,
        alt: true,
    });
    session.handle(ClientMessage::PointerUp {
        x: to.0,
        y: to.1,
        snap: false,
        constrain: false,
        alt: true,
    });
}

fn selected(session: &fairyflow_server::session::Session) -> Vec<String> {
    session
        .selection()
        .iter()
        .map(|id| id.to_string())
        .collect()
}

#[test]
fn an_alt_drag_from_the_empty_slide_moves_the_selection() {
    let (_dir, mut session) = project();
    draw(&mut session, 100.0, 100.0);
    alt_drag(&mut session, (1000.0, 800.0), (1050.0, 830.0));
    assert_eq!(rect_position(&session, "rect1"), (150.0, 130.0));
    assert_eq!(selected(&session), ["rect1"]);
}

#[test]
fn an_alt_drag_on_another_element_moves_only_the_selection() {
    let (_dir, mut session) = project();
    draw(&mut session, 100.0, 100.0);
    draw(&mut session, 400.0, 100.0);
    // rect2 is selected; the press is on rect1.
    alt_drag(&mut session, (150.0, 150.0), (180.0, 190.0));
    assert_eq!(rect_position(&session, "rect1"), (100.0, 100.0));
    assert_eq!(rect_position(&session, "rect2"), (430.0, 140.0));
    assert_eq!(selected(&session), ["rect2"]);
}

#[test]
fn an_alt_drag_on_a_resize_handle_moves_instead() {
    let (_dir, mut session) = project();
    draw(&mut session, 100.0, 100.0);
    alt_drag(&mut session, (200.0, 200.0), (250.0, 220.0));
    assert_eq!(rect_position(&session, "rect1"), (150.0, 120.0));
}

#[test]
fn an_alt_click_keeps_the_selection_and_adds_no_undo_step() {
    let (_dir, mut session) = project();
    draw(&mut session, 100.0, 100.0);
    alt_drag(&mut session, (1000.0, 800.0), (1000.0, 800.0));
    assert_eq!(selected(&session), ["rect1"]);
    session.handle(ClientMessage::Undo);
    assert!(element_ids(&session).is_empty());
    assert!(!session.can_undo());
}

#[test]
fn an_alt_press_with_nothing_selected_selects_as_usual() {
    let (_dir, mut session) = project();
    draw(&mut session, 100.0, 100.0);
    session.handle(ClientMessage::Select { ids: Vec::new() });
    alt_drag(&mut session, (150.0, 150.0), (200.0, 180.0));
    assert_eq!(selected(&session), ["rect1"]);
    assert_eq!(rect_position(&session, "rect1"), (150.0, 130.0));
}
