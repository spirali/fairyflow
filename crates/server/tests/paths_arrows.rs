//! The arrow tool, dragging arrow ends, and anchor snapping (feature 008).

mod support;

use ff2_core::{Anchor, ElementId, ElementKind, Path, Placement, Property, Reference};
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
        alt: false,
    });
    session.handle(ClientMessage::PointerUp {
        x: to.0,
        y: to.1,
        snap,
        constrain: false,
        alt: false,
    });
}

fn arrow(session: &ff2_server::session::Session, id: &str) -> (Placement, Path) {
    let scene = session.document().scene(session.current_scene()).unwrap();
    let element = scene.element(&ElementId::parse(id).unwrap()).unwrap();
    let ElementKind::Path(arrow) = element.kind() else {
        panic!("{id} is not a path");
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
    assert_eq!(element_ids(&session), ["path1"]);
    assert_eq!(session.selection()[0].as_str(), "path1");
    let (start, arrow) = arrow(&session, "path1");
    assert_eq!(
        start,
        Placement::at(
            ff2_core::Coord::from_pixels(100),
            ff2_core::Coord::from_pixels(100)
        )
    );
    assert_eq!(
        arrow.end().unwrap().placement,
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
    let (start, arrow) = arrow(&session, "path1");
    assert_eq!(
        attached_to(&start),
        Some(("rect1".to_string(), Anchor::Right))
    );
    assert_eq!(
        attached_to(&arrow.end().unwrap().placement),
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
    let (start, _) = arrow(&session, "path1");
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
    let (_, arrow) = arrow(&session, "path1");
    assert_eq!(
        arrow.end().unwrap().placement,
        Placement::at(
            ff2_core::Coord::from_pixels(650),
            ff2_core::Coord::from_pixels(500)
        )
    );
    assert_eq!(echoes(&mut session), ["path1.end = (650, 500)"]);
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
    let (_, arrow) = arrow(&session, "path1");
    let Placement::Relative(r) = &arrow.end().unwrap().placement else {
        panic!("detached");
    };
    assert_eq!((r.dx.to_f64(), r.dy.to_f64()), (-10.0, 10.0));
    assert_eq!(echoes(&mut session), ["path1.end = rect1.left + (-10, 10)"]);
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
    let (_, arrow) = arrow(&session, "path1");
    assert_eq!(
        attached_to(&arrow.end().unwrap().placement),
        Some(("rect1".to_string(), Anchor::Bottom))
    );
    assert_eq!(echoes(&mut session), ["path1.end = rect1.bottom"]);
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
    let (_, arrow) = arrow(&session, "path1");
    assert_eq!(
        attached_to(&arrow.end().unwrap().placement),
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
    let element = scene.element(&ElementId::parse("path1").unwrap()).unwrap();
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

/// A path's curve on the slide now, before trimming for heads: its stored nodes through the
/// path's frame (research R-02), in slide coordinates.
fn slide_segments(session: &ff2_server::session::Session, id: &str) -> Vec<kurbo::CubicBez> {
    let scene = session.document().scene(session.current_scene()).unwrap();
    let resolved = ff2_core::evaluate(
        scene,
        session.document().settings(),
        0,
        0.0,
        &ff2_core::NullMeasurer,
    );
    let id_value = ElementId::parse(id).unwrap();
    let element = resolved.get(&id_value).unwrap();
    let ff2_core::ResolvedKind::Path {
        ends: Some(ends), ..
    } = &element.kind
    else {
        panic!("{id} is not an open path");
    };
    let ElementKind::Path(path) = scene.element(&id_value).unwrap().kind() else {
        panic!("{id} is not a path");
    };
    let nodes = path.shape().nodes();
    let point = |n: &ff2_core::Node| kurbo::Point::new(n.x().to_f64(), n.y().to_f64());
    let frame = if ends.pinned {
        ff2_core::path_end::stored_frame(
            (point(&nodes[0]), point(&nodes[nodes.len() - 1])),
            (
                kurbo::Point::new(ends.chord.0.0, ends.chord.0.1),
                kurbo::Point::new(ends.chord.1.0, ends.chord.1.1),
            ),
        )
        .unwrap()
    } else {
        kurbo::Affine::IDENTITY
    };
    let t = element.transform;
    let world = kurbo::Affine::new([t.a, t.b, t.c, t.d, t.e, t.f]);
    path.shape().segments_mapped(|p| world * frame * p)
}

fn close_to(a: kurbo::Point, b: kurbo::Point, what: &str) {
    assert!((a - b).hypot() < 0.02, "{what}: {a:?} is not {b:?}");
}

fn shown_node_edit(session: &mut ff2_server::session::Session) -> Option<Option<String>> {
    session
        .take_outbound()
        .into_iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::State { node_edit, .. } => Some(node_edit),
            _ => None,
        })
}

#[test]
fn the_node_tool_bends_a_segment_dragged_by_its_middle() {
    // Feature 012, FR-007: bending is the node tool's; the select tool has no middle handle.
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
        Tool::Node,
        false,
        false,
    );
    let (start, _) = arrow(&session, "path1");
    assert_eq!(
        start,
        Placement::at(
            ff2_core::Coord::from_pixels(100),
            ff2_core::Coord::from_pixels(400)
        )
    );
    let segment = slide_segments(&session, "path1")[0];
    let mid = kurbo::ParamCurve::eval(&segment, 0.5);
    assert!((mid.y - 300.0).abs() < 0.1, "{mid:?}");
    let lines = echoes(&mut session);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].starts_with("path1.nodes[0].out = ("), "{lines:?}");
    assert!(lines[0].contains("\npath1.nodes[1].in_ = ("), "{lines:?}");
    session.handle(ClientMessage::Undo);
    let segment = slide_segments(&session, "path1")[0];
    assert!((kurbo::ParamCurve::eval(&segment, 0.5).y - 400.0).abs() < 0.1);
}

#[test]
fn the_select_tool_moves_an_arrow_dragged_by_its_middle() {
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
        (500.0, 400.0),
        (500.0, 300.0),
        Tool::Select,
        false,
        false,
    );
    let segment = slide_segments(&session, "path1")[0];
    close_to(
        segment.p0,
        kurbo::Point::new(100.0, 300.0),
        "the start moved",
    );
    close_to(
        segment.p3,
        kurbo::Point::new(900.0, 300.0),
        "the end moved with it",
    );
}

#[test]
fn a_click_with_the_node_tool_shows_a_paths_nodes_at_once() {
    let (_dir, mut session) = project();
    drag_with(
        &mut session,
        (100.0, 400.0),
        (900.0, 400.0),
        Tool::Line,
        false,
        false,
    );
    session.handle(ClientMessage::Select { ids: vec![] });
    session.take_outbound();
    click(&mut session, (500.0, 400.0), Tool::Node);
    assert_eq!(
        shown_node_edit(&mut session),
        Some(Some("path1".to_string()))
    );
    assert_eq!(session.selection()[0].as_str(), "path1");
}

#[test]
fn the_node_tool_moves_a_pinned_end_alone() {
    // Feature 012, FR-007a: dragging an arrow's end node moves only that end.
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
        (500.0, 400.0),
        (500.0, 300.0),
        Tool::Node,
        false,
        false,
    );
    let before = slide_segments(&session, "path1")[0];
    session.take_outbound();
    drag_with(
        &mut session,
        (900.0, 400.0),
        (900.0, 600.0),
        Tool::Node,
        false,
        false,
    );
    let after = slide_segments(&session, "path1")[0];
    close_to(after.p0, before.p0, "the start stays");
    close_to(after.p1, before.p1, "the start's handle stays");
    close_to(after.p3, kurbo::Point::new(900.0, 600.0), "the end moved");
    close_to(
        before.p3 + (after.p2 - after.p3),
        before.p2,
        "the end keeps its handle",
    );
    let (_, arrow) = arrow(&session, "path1");
    assert!(arrow.is_pinned(), "the end is still fixed");
    let lines = echoes(&mut session);
    assert_eq!(lines, ["path1.nodes[1].move(0, 200)"]);
    session.handle(ClientMessage::Undo);
    close_to(
        slide_segments(&session, "path1")[0].p3,
        before.p3,
        "one undo step",
    );
}

#[test]
fn the_select_tool_stretches_a_pinned_path_dragged_by_its_end() {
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
        (500.0, 400.0),
        (500.0, 300.0),
        Tool::Node,
        false,
        false,
    );
    session.handle(ClientMessage::NodeEdit { id: None });
    session.handle(ClientMessage::Select {
        ids: vec!["path1".to_string()],
    });
    let before = slide_segments(&session, "path1")[0];
    drag_with(
        &mut session,
        (900.0, 400.0),
        (900.0, 1200.0),
        Tool::Select,
        false,
        false,
    );
    let after = slide_segments(&session, "path1")[0];
    close_to(after.p3, kurbo::Point::new(900.0, 1200.0), "the end moved");
    assert!((after.p1 - before.p1).hypot() > 1.0, "the curve stretched");
}

#[test]
fn the_select_tool_moves_a_free_paths_end_node_alone() {
    let (_dir, mut session) = project();
    drag_with(
        &mut session,
        (100.0, 400.0),
        (500.0, 400.0),
        Tool::Line,
        false,
        false,
    );
    session.handle(ClientMessage::Select {
        ids: vec!["path1".to_string()],
    });
    session.take_outbound();
    drag_with(
        &mut session,
        (500.0, 400.0),
        (600.0, 500.0),
        Tool::Select,
        false,
        false,
    );
    let segment = slide_segments(&session, "path1")[0];
    close_to(
        segment.p0,
        kurbo::Point::new(100.0, 400.0),
        "the start stays",
    );
    close_to(segment.p3, kurbo::Point::new(600.0, 500.0), "the end moved");
    let (_, line) = arrow(&session, "path1");
    assert!(!line.is_pinned(), "a plain drag keeps the line free");
    assert_eq!(echoes(&mut session), ["path1.nodes[1].move(100, 100)"]);
}

#[test]
fn ctrl_attaching_a_free_paths_start_fixes_its_end() {
    let (_dir, mut session) = project();
    drag_with(
        &mut session,
        (1000.0, 300.0),
        (1200.0, 500.0),
        Tool::Rect,
        false,
        false,
    );
    drag_with(
        &mut session,
        (100.0, 400.0),
        (500.0, 400.0),
        Tool::Line,
        false,
        false,
    );
    session.take_outbound();
    drag_with(
        &mut session,
        (100.0, 400.0),
        (1000.0, 400.0),
        Tool::Select,
        false,
        true,
    );
    let (start, line) = arrow(&session, "path1");
    assert_eq!(
        attached_to(&start).map(|(id, _)| id),
        Some("rect1".to_string())
    );
    assert!(line.is_pinned());
    let segment = slide_segments(&session, "path1")[0];
    close_to(
        segment.p3,
        kurbo::Point::new(500.0, 400.0),
        "the end stayed",
    );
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
    let (start, arrow) = arrow(&session, "path1");
    assert_eq!(
        start,
        Placement::at(
            ff2_core::Coord::from_pixels(100),
            ff2_core::Coord::from_pixels(450)
        )
    );
    // A fixed end moves with the start.
    assert_eq!(
        arrow.end().unwrap().placement,
        Placement::at(
            ff2_core::Coord::from_pixels(900),
            ff2_core::Coord::from_pixels(450)
        )
    );
    assert_eq!(arrow.shape().nodes()[0].out_handle(), None);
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

#[test]
fn the_node_tool_selects_a_rectangle_without_handles() {
    let (_dir, mut session) = project();
    drag_with(
        &mut session,
        (100.0, 100.0),
        (300.0, 200.0),
        Tool::Rect,
        false,
        false,
    );
    drag_with(
        &mut session,
        (500.0, 400.0),
        (900.0, 400.0),
        Tool::Line,
        false,
        false,
    );
    click(&mut session, (500.0, 400.0), Tool::Node);
    session.take_outbound();
    click(&mut session, (200.0, 150.0), Tool::Node);
    assert_eq!(session.selection()[0].as_str(), "rect1");
    assert_eq!(shown_node_edit(&mut session), Some(None));
}
