//! The arrow tool, dragging arrow ends, and anchor snapping (feature 008).

mod support;

use ff2_core::arrow::Arrow;
use ff2_core::{Anchor, ElementId, ElementKind, Placement, Property, Reference};
use ff2_server::protocol::{ClientMessage, ConsoleLineKind, ServerMessage, Tool};
use support::*;

fn project() -> (tempfile::TempDir, ff2_server::session::Session) {
    let dir = tempfile::tempdir().unwrap();
    let session = session_at(&dir.path().join("talk"));
    (dir, session)
}

fn press(
    session: &mut ff2_server::session::Session,
    at: (f64, f64),
    tool: Tool,
    alt: bool,
    snap: bool,
) {
    session.handle(ClientMessage::PointerDown {
        x: at.0,
        y: at.1,
        tool,
        extend: false,
        keep_relation: alt,
        snap,
        image: None,
        tool_session: 0,
    });
}

fn drag_with(
    session: &mut ff2_server::session::Session,
    from: (f64, f64),
    to: (f64, f64),
    tool: Tool,
    alt: bool,
    snap: bool,
) {
    press(session, from, tool, alt, snap);
    session.handle(ClientMessage::PointerMove {
        x: to.0,
        y: to.1,
        snap,
        constrain: false,
    });
    session.handle(ClientMessage::PointerUp {
        x: to.0,
        y: to.1,
        snap,
        constrain: false,
    });
}

fn arrow(session: &ff2_server::session::Session, id: &str) -> (Placement, Arrow) {
    let scene = session.document().scene(session.current_scene()).unwrap();
    let element = scene.element(&ElementId::parse(id).unwrap()).unwrap();
    let ElementKind::Arrow(arrow) = element.kind() else {
        panic!("{id} is not an arrow");
    };
    (element.placement().clone(), arrow.clone())
}

fn echoes(session: &mut ff2_server::session::Session) -> Vec<String> {
    session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::ConsoleLine {
                kind: ConsoleLineKind::Echo,
                text,
            } => Some(text),
            _ => None,
        })
        .collect()
}

fn attached_to(placement: &Placement) -> Option<(String, Anchor)> {
    match placement {
        Placement::Relative(r) => match &r.reference {
            Reference::Element { id, .. } => Some((id.to_string(), r.anchor)),
            Reference::Slide => None,
        },
        Placement::Absolute { .. } | Placement::Auto { .. } => None,
    }
}

#[test]
fn dragging_with_the_arrow_tool_draws_a_selected_arrow() {
    let (_dir, mut session) = project();
    session.take_outbound();
    drag_with(
        &mut session,
        (100.0, 100.0),
        (600.0, 400.0),
        Tool::Arrow,
        false,
        false,
    );
    assert_eq!(element_ids(&session), ["arrow1"]);
    assert_eq!(session.selection()[0].as_str(), "arrow1");
    let (start, arrow) = arrow(&session, "arrow1");
    assert_eq!(
        start,
        Placement::at(
            ff2_core::Coord::from_pixels(100),
            ff2_core::Coord::from_pixels(100)
        )
    );
    assert_eq!(
        arrow.end().placement,
        Placement::at(
            ff2_core::Coord::from_pixels(600),
            ff2_core::Coord::from_pixels(400)
        )
    );
    assert_eq!(echoes(&mut session), ["Arrow((100, 100), (600, 400))"]);
}

#[test]
fn a_click_with_the_arrow_tool_draws_nothing() {
    let (_dir, mut session) = project();
    drag_with(
        &mut session,
        (100.0, 100.0),
        (102.0, 100.0),
        Tool::Arrow,
        false,
        false,
    );
    assert!(element_ids(&session).is_empty());
}

#[test]
fn with_ctrl_both_ends_attach_to_anchors() {
    let (_dir, mut session) = project();
    draw(&mut session, 100.0, 100.0); // rect1: 100..200
    draw(&mut session, 600.0, 100.0); // rect2: 600..700
    session.take_outbound();
    // From near rect1's right edge to near rect2's left edge.
    drag_with(
        &mut session,
        (203.0, 151.0),
        (598.0, 149.0),
        Tool::Arrow,
        false,
        true,
    );
    let (start, arrow) = arrow(&session, "arrow1");
    assert_eq!(
        attached_to(&start),
        Some(("rect1".to_string(), Anchor::Right))
    );
    assert_eq!(
        attached_to(&arrow.end().placement),
        Some(("rect2".to_string(), Anchor::Left))
    );
    assert_eq!(echoes(&mut session), ["Arrow(rect1.right, rect2.left)"]);
}

#[test]
fn without_ctrl_ends_near_anchors_stay_points() {
    let (_dir, mut session) = project();
    draw(&mut session, 100.0, 100.0);
    drag_with(
        &mut session,
        (203.0, 151.0),
        (500.0, 151.0),
        Tool::Arrow,
        false,
        false,
    );
    let (start, _) = arrow(&session, "arrow1");
    assert!(attached_to(&start).is_none());
}

/// An arrow from (100, 400) to rect1's left, selected.
fn attached_arrow(session: &mut ff2_server::session::Session) {
    draw(session, 600.0, 350.0); // rect1: 600..700, 350..450
    drag_with(
        session,
        (100.0, 400.0),
        (598.0, 400.0),
        Tool::Arrow,
        false,
        true,
    );
    session.take_outbound();
}

#[test]
fn a_plain_drag_detaches_an_end() {
    let (_dir, mut session) = project();
    attached_arrow(&mut session);
    drag_with(
        &mut session,
        (600.0, 400.0),
        (650.0, 500.0),
        Tool::Select,
        false,
        false,
    );
    let (_, arrow) = arrow(&session, "arrow1");
    assert_eq!(
        arrow.end().placement,
        Placement::at(
            ff2_core::Coord::from_pixels(650),
            ff2_core::Coord::from_pixels(500)
        )
    );
    assert_eq!(echoes(&mut session), ["arrow1.end = (650, 500)"]);
}

#[test]
fn an_alt_drag_keeps_the_relation_and_changes_its_offset() {
    let (_dir, mut session) = project();
    attached_arrow(&mut session);
    drag_with(
        &mut session,
        (600.0, 400.0),
        (590.0, 410.0),
        Tool::Select,
        true,
        false,
    );
    let (_, arrow) = arrow(&session, "arrow1");
    let Placement::Relative(r) = &arrow.end().placement else {
        panic!("detached");
    };
    assert_eq!((r.dx.to_f64(), r.dy.to_f64()), (-10.0, 10.0));
    assert_eq!(
        echoes(&mut session),
        ["arrow1.end = rect1.left + (-10, 10)"]
    );
}

#[test]
fn a_ctrl_drag_reattaches_an_end() {
    let (_dir, mut session) = project();
    attached_arrow(&mut session);
    drag_with(
        &mut session,
        (600.0, 400.0),
        (649.0, 452.0),
        Tool::Select,
        false,
        true,
    );
    let (_, arrow) = arrow(&session, "arrow1");
    assert_eq!(
        attached_to(&arrow.end().placement),
        Some(("rect1".to_string(), Anchor::Bottom))
    );
    assert_eq!(echoes(&mut session), ["arrow1.end = rect1.bottom"]);
}

#[test]
fn an_end_drag_is_one_undo_step() {
    let (_dir, mut session) = project();
    attached_arrow(&mut session);
    drag_with(
        &mut session,
        (600.0, 400.0),
        (650.0, 500.0),
        Tool::Select,
        false,
        false,
    );
    session.handle(ClientMessage::Undo);
    let (_, arrow) = arrow(&session, "arrow1");
    assert_eq!(
        attached_to(&arrow.end().placement),
        Some(("rect1".to_string(), Anchor::Left))
    );
}

#[test]
fn with_record_on_an_alt_drag_keys_the_end_offset() {
    let (_dir, mut session) = project();
    attached_arrow(&mut session);
    session.handle(ClientMessage::SetRecord { on: true });
    drag_with(
        &mut session,
        (600.0, 400.0),
        (590.0, 410.0),
        Tool::Select,
        true,
        false,
    );
    let scene = session.document().scene(session.current_scene()).unwrap();
    let element = scene.element(&ElementId::parse("arrow1").unwrap()).unwrap();
    assert!(element.track(Property::EndX).is_some(), "no end_x keyframe");
    assert!(element.track(Property::EndY).is_some(), "no end_y keyframe");
}

#[test]
fn a_selected_arrow_sends_its_overlay() {
    let (_dir, mut session) = project();
    attached_arrow(&mut session);
    while let Some(job) = session.next_render() {
        session.handle(ClientMessage::FrameAck { seq: job.seq });
    }
    let overlay = session
        .take_outbound()
        .into_iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::Geometry { overlay, .. } => overlay,
            _ => None,
        })
        .and_then(|o| o.arrow)
        .expect("an arrow overlay");
    assert_eq!(overlay.labels.len(), 1);
    assert_eq!(overlay.labels[0].text, "→ rect1.left");
    assert_eq!(overlay.targets.len(), 1);
}

#[test]
fn dragging_the_middle_handle_bends_the_body() {
    let (_dir, mut session) = project();
    drag_with(
        &mut session,
        (100.0, 400.0),
        (900.0, 400.0),
        Tool::Arrow,
        false,
        false,
    );
    session.take_outbound();
    drag_with(
        &mut session,
        (500.0, 400.0),
        (500.0, 300.0),
        Tool::Select,
        false,
        false,
    );
    let (start, arrow) = arrow(&session, "arrow1");
    // The arrow did not move; its body bent so its middle rose 100 units.
    assert_eq!(
        start,
        Placement::at(
            ff2_core::Coord::from_pixels(100),
            ff2_core::Coord::from_pixels(400)
        )
    );
    let segment = arrow.body().segments()[0];
    let mid = kurbo::ParamCurve::eval(&segment, 0.5);
    // In the chord frame 800 slide units are 1000, so 100 up is 125 there.
    assert!((mid.y + 125.0).abs() < 0.1, "{mid:?}");
    let lines = echoes(&mut session);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].starts_with("arrow1.nodes[0].out = ("), "{lines:?}");
    assert!(lines[0].contains("\narrow1.nodes[-1].in_ = ("), "{lines:?}");
}

#[test]
fn dragging_elsewhere_on_the_body_moves_the_arrow() {
    let (_dir, mut session) = project();
    drag_with(
        &mut session,
        (100.0, 400.0),
        (900.0, 400.0),
        Tool::Arrow,
        false,
        false,
    );
    drag_with(
        &mut session,
        (300.0, 400.0),
        (300.0, 450.0),
        Tool::Select,
        false,
        false,
    );
    let (start, arrow) = arrow(&session, "arrow1");
    assert_eq!(
        start,
        Placement::at(
            ff2_core::Coord::from_pixels(100),
            ff2_core::Coord::from_pixels(450)
        )
    );
    // A fixed end moves with the start.
    assert_eq!(
        arrow.end().placement,
        Placement::at(
            ff2_core::Coord::from_pixels(900),
            ff2_core::Coord::from_pixels(450)
        )
    );
    assert_eq!(arrow.body().nodes()[0].out_handle(), None);
}

// ---- User Story 3: the pen and node editing -------------------------------

fn path_shape(session: &ff2_server::session::Session, id: &str) -> (Placement, ff2_core::Shape) {
    let scene = session.document().scene(session.current_scene()).unwrap();
    let element = scene.element(&ElementId::parse(id).unwrap()).unwrap();
    let ElementKind::Path(path) = element.kind() else {
        panic!("{id} is not a path");
    };
    (element.placement().clone(), path.shape().clone())
}

fn click(session: &mut ff2_server::session::Session, at: (f64, f64), tool: Tool) {
    drag_with(session, at, at, tool, false, false);
}

fn px(v: i32) -> ff2_core::Coord {
    ff2_core::Coord::from_pixels(v)
}

/// A closed triangle drawn with the pen: corners at (100, 100), (300, 100), (200, 300).
fn pen_triangle(session: &mut ff2_server::session::Session) {
    click(session, (100.0, 100.0), Tool::Pen);
    click(session, (300.0, 100.0), Tool::Pen);
    click(session, (200.0, 300.0), Tool::Pen);
    click(session, (101.0, 101.0), Tool::Pen);
}

#[test]
fn the_pen_places_corners_and_closes_on_the_first_node() {
    let (_dir, mut session) = project();
    session.take_outbound();
    pen_triangle(&mut session);
    assert_eq!(element_ids(&session), ["path1"]);
    let (origin, shape) = path_shape(&session, "path1");
    assert_eq!(origin, Placement::at(px(100), px(100)));
    assert!(shape.is_closed());
    assert_eq!(shape.nodes().len(), 3);
    assert_eq!(
        (shape.nodes()[2].x(), shape.nodes()[2].y()),
        (px(100), px(200))
    );
    assert_eq!(
        echoes(&mut session),
        ["Path([(0, 0), (200, 0), (100, 200)], closed=True, x=100, y=100)"]
    );
}

#[test]
fn a_pen_drag_places_a_smooth_node() {
    let (_dir, mut session) = project();
    click(&mut session, (100.0, 100.0), Tool::Pen);
    drag_with(
        &mut session,
        (300.0, 100.0),
        (360.0, 100.0),
        Tool::Pen,
        false,
        false,
    );
    session.handle(ClientMessage::PenFinish { close: false });
    let (_, shape) = path_shape(&session, "path1");
    assert!(!shape.is_closed());
    let smooth = &shape.nodes()[1];
    assert!(smooth.is_smooth());
    assert_eq!(smooth.out_handle(), Some((px(60), px(0))));
    assert_eq!(smooth.in_handle(), Some((px(-60), px(0))));
}

#[test]
fn finishing_with_fewer_than_two_nodes_draws_nothing() {
    let (_dir, mut session) = project();
    click(&mut session, (100.0, 100.0), Tool::Pen);
    session.handle(ClientMessage::PenFinish { close: false });
    assert!(element_ids(&session).is_empty());
}

fn enter_node_edit(session: &mut ff2_server::session::Session, id: &str) {
    session.handle(ClientMessage::NodeEdit {
        id: Some(id.to_string()),
    });
    session.take_outbound();
}

#[test]
fn dragging_a_node_moves_it_and_echoes_the_move() {
    let (_dir, mut session) = project();
    pen_triangle(&mut session);
    enter_node_edit(&mut session, "path1");
    drag_with(
        &mut session,
        (300.0, 100.0),
        (320.0, 80.0),
        Tool::Select,
        false,
        false,
    );
    let (_, shape) = path_shape(&session, "path1");
    assert_eq!(
        (shape.nodes()[1].x(), shape.nodes()[1].y()),
        (px(220), px(-20))
    );
    assert_eq!(echoes(&mut session), ["path1.nodes[1].move(20, -20)"]);
    session.handle(ClientMessage::Undo);
    let (_, shape) = path_shape(&session, "path1");
    assert_eq!(shape.nodes()[1].x(), px(200));
}

#[test]
fn a_smooth_nodes_other_handle_stays_opposite() {
    let (_dir, mut session) = project();
    click(&mut session, (100.0, 100.0), Tool::Pen);
    drag_with(
        &mut session,
        (300.0, 100.0),
        (360.0, 100.0),
        Tool::Pen,
        false,
        false,
    );
    click(&mut session, (500.0, 100.0), Tool::Pen);
    session.handle(ClientMessage::PenFinish { close: false });
    enter_node_edit(&mut session, "path1");
    // Select the smooth node, then drag its outgoing handle up.
    click(&mut session, (300.0, 100.0), Tool::Select);
    drag_with(
        &mut session,
        (360.0, 100.0),
        (360.0, 40.0),
        Tool::Select,
        false,
        false,
    );
    let (_, shape) = path_shape(&session, "path1");
    let node = &shape.nodes()[1];
    assert_eq!(node.out_handle(), Some((px(60), px(-60))));
    let (ix, iy) = node.in_handle().unwrap();
    // Opposite direction, the incoming length kept (60).
    assert!(
        (ix.to_f64() + 42.43).abs() < 0.02 && (iy.to_f64() - 42.43).abs() < 0.02,
        "{ix} {iy}"
    );
    assert_eq!(echoes(&mut session), ["path1.nodes[1].out = (60, -60)"]);
}

#[test]
fn node_commands_delete_and_toggle_selected_nodes() {
    let (_dir, mut session) = project();
    pen_triangle(&mut session);
    enter_node_edit(&mut session, "path1");
    click(&mut session, (200.0, 300.0), Tool::Select);
    session.handle(ClientMessage::NodeCommand {
        command: "toggle_smooth".to_string(),
    });
    let (_, shape) = path_shape(&session, "path1");
    assert!(shape.nodes()[2].is_smooth());
    session.handle(ClientMessage::NodeCommand {
        command: "delete".to_string(),
    });
    let (_, shape) = path_shape(&session, "path1");
    assert_eq!(shape.nodes().len(), 2);
    let lines = echoes(&mut session);
    assert_eq!(
        lines,
        ["path1.nodes[2].smooth = True", "path1.delete_node(2)"]
    );
}

#[test]
fn a_marquee_selects_nodes_and_a_click_away_leaves_node_editing() {
    let (_dir, mut session) = project();
    pen_triangle(&mut session);
    enter_node_edit(&mut session, "path1");
    drag_with(
        &mut session,
        (50.0, 50.0),
        (350.0, 150.0),
        Tool::Select,
        false,
        false,
    );
    session.handle(ClientMessage::NodeCommand {
        command: "delete".to_string(),
    });
    // Deleting both top nodes would leave one, so it is refused.
    assert!(!refusals(&mut session).is_empty());
    click(&mut session, (900.0, 900.0), Tool::Select);
    let state = session
        .take_outbound()
        .into_iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::State { node_edit, .. } => Some(node_edit),
            _ => None,
        })
        .expect("a state");
    assert_eq!(state, None);
}

#[test]
fn a_double_click_enters_node_editing_and_another_adds_a_node() {
    let (_dir, mut session) = project();
    pen_triangle(&mut session);
    session.handle(ClientMessage::OpenEditorAt { x: 200.0, y: 100.0 });
    session.take_outbound();
    session.handle(ClientMessage::OpenEditorAt { x: 200.0, y: 100.0 });
    let (_, shape) = path_shape(&session, "path1");
    assert_eq!(shape.nodes().len(), 4);
    assert_eq!(
        (shape.nodes()[1].x(), shape.nodes()[1].y()),
        (px(100), px(0))
    );
    assert_eq!(echoes(&mut session), ["path1.insert_node(0, t=0.5)"]);
}

#[test]
fn with_record_on_a_node_drag_keys_the_whole_shape() {
    let (_dir, mut session) = project();
    pen_triangle(&mut session);
    enter_node_edit(&mut session, "path1");
    session.handle(ClientMessage::SetRecord { on: true });
    drag_with(
        &mut session,
        (300.0, 100.0),
        (320.0, 80.0),
        Tool::Select,
        false,
        false,
    );
    let scene = session.document().scene(session.current_scene()).unwrap();
    let element = scene.element(&ElementId::parse("path1").unwrap()).unwrap();
    assert!(
        element.track(Property::Shape).is_some(),
        "no shape keyframe"
    );
}
