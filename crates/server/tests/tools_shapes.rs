//! Ellipse, line and rectangle drawing, Shift constraints and click defaults (FR-003, FR-004).

mod support;

use fairyflow_core::ElementKind;
use fairyflow_server::protocol::{ClientMessage, ServerMessage, Tool};
use fairyflow_server::session::Session;
use support::*;

fn project() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let session = session_at(&dir.path().join("talk"));
    (dir, session)
}

fn drag_with(s: &mut Session, tool: Tool, from: (f64, f64), to: (f64, f64), constrain: bool) {
    down(s, from.0, from.1, tool, false);
    let mid = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
    for (x, y) in [mid, to] {
        s.handle(ClientMessage::PointerMove {
            x,
            y,
            snap: false,
            constrain,
            alt: false,
        });
    }
    s.handle(ClientMessage::PointerUp {
        x: to.0,
        y: to.1,
        snap: false,
        constrain,
        alt: false,
    });
}

fn first(s: &Session) -> fairyflow_core::Element {
    s.document().scene(s.current_scene()).unwrap().elements()[0].clone()
}

fn last_echo(out: &[ServerMessage]) -> String {
    out.iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::ConsoleLine { text, .. } => Some(text.clone()),
            _ => None,
        })
        .expect("an echo")
}

fn size(kind: &ElementKind) -> (f64, f64) {
    let (w, h) = match kind {
        ElementKind::Ellipse(e) => (e.w(), e.h()),
        ElementKind::Rect(r) => (r.w(), r.h()),
        _ => panic!("no box"),
    };
    (w.to_f64(), h.to_f64())
}

#[test]
fn an_ellipse_fills_the_dragged_box_and_shift_makes_a_circle() {
    let (_dir, mut s) = project();
    s.take_outbound();
    drag_with(&mut s, Tool::Ellipse, (100.0, 100.0), (400.0, 250.0), false);
    let out = s.take_outbound();
    assert_eq!(size(first(&s).kind()), (300.0, 150.0));
    assert_eq!(last_echo(&out), "Ellipse(x=100, y=100, w=300, h=150)");
    assert!(out.iter().any(|m| matches!(m,
        ServerMessage::ToolFinished { id, tool: Tool::Ellipse, .. } if id == "ellipse1")));
    s.handle(ClientMessage::Undo);
    drag_with(&mut s, Tool::Ellipse, (400.0, 400.0), (250.0, 300.0), true);
    let e = first(&s);
    assert_eq!(size(e.kind()), (150.0, 150.0));
    assert_eq!(rect_position(&s, &e.id().to_string()), (250.0, 250.0));
}

/// The end of a line, a two-node path from its origin (feature 012).
fn line_end(kind: &ElementKind) -> (f64, f64) {
    let ElementKind::Path(path) = kind else {
        panic!("a line is a path");
    };
    let [first, last] = path.shape().nodes() else {
        panic!("a line has two nodes");
    };
    assert_eq!((first.x().to_f64(), first.y().to_f64()), (0.0, 0.0));
    (last.x().to_f64(), last.y().to_f64())
}

#[test]
fn a_click_makes_default_shapes() {
    let (_dir, mut s) = project();
    drag(&mut s, (500.0, 400.0), (503.0, 400.0), Tool::Ellipse);
    assert_eq!(size(first(&s).kind()), (200.0, 100.0));
    s.handle(ClientMessage::Undo);
    drag(&mut s, (500.0, 400.0), (503.0, 400.0), Tool::Line);
    let (dx, dy) = line_end(first(&s).kind());
    assert_eq!((dx, dy), (200.0, 0.0));
}

#[test]
fn a_line_runs_start_to_end_and_shift_snaps_to_45_degrees() {
    let (_dir, mut s) = project();
    s.take_outbound();
    drag_with(&mut s, Tool::Line, (100.0, 100.0), (400.0, 200.0), false);
    assert_eq!(
        last_echo(&s.take_outbound()),
        "Line(x=100, y=100, x2=400, y2=200)"
    );
    s.handle(ClientMessage::Undo);
    drag_with(&mut s, Tool::Line, (100.0, 100.0), (400.0, 380.0), true);
    let (dx, dy) = line_end(first(&s).kind());
    assert!((dx - dy).abs() < 0.02, "45°: {dx}, {dy}");
    assert!(
        (dx.hypot(dy) - 300f64.hypot(280.0)).abs() < 0.05,
        "length kept"
    );
}

#[test]
fn shift_makes_a_square_rectangle() {
    let (_dir, mut s) = project();
    drag_with(&mut s, Tool::Rect, (100.0, 100.0), (300.0, 160.0), true);
    assert_eq!(size(first(&s).kind()), (200.0, 200.0));
}

#[test]
fn drawn_shapes_follow_the_shape_style() {
    let (_dir, mut s) = project();
    drag_with(&mut s, Tool::Ellipse, (100.0, 100.0), (200.0, 200.0), false);
    let shape = s.document().settings().style("shape").unwrap().clone();
    assert!(first(&s).own().is_empty() && first(&s).style().is_none());
    let ElementKind::Ellipse(e) = first(&s).kind().clone() else {
        panic!("an ellipse");
    };
    assert_eq!(
        e.fill().and_then(fairyflow_core::Paint::color),
        shape.props.fill.as_ref().and_then(|f| f.color())
    );
}

#[test]
fn escape_during_a_drag_creates_nothing() {
    let (_dir, mut s) = project();
    down(&mut s, 100.0, 100.0, Tool::Line, false);
    s.handle(ClientMessage::PointerMove {
        x: 300.0,
        y: 300.0,
        snap: false,
        constrain: false,
        alt: false,
    });
    s.handle(ClientMessage::CancelGesture);
    s.handle(ClientMessage::PointerUp {
        x: 300.0,
        y: 300.0,
        snap: false,
        constrain: false,
        alt: false,
    });
    assert!(element_ids(&s).is_empty());
}

#[test]
fn a_zoomed_canvas_still_maps_to_slide_units() {
    let (_dir, mut s) = project();
    s.handle(ClientMessage::Viewport {
        width: 480.0,
        height: 270.0,
        dpr: 2.0,
    });
    drag_with(&mut s, Tool::Ellipse, (100.0, 100.0), (400.0, 250.0), false);
    assert_eq!(size(first(&s).kind()), (300.0, 150.0));
}

fn click(session: &mut Session, at: (f64, f64), tool: Tool) {
    drag_with(session, tool, at, at, false);
}

fn echoes(out: &[ServerMessage]) -> Vec<String> {
    out.iter()
        .filter_map(|m| match m {
            ServerMessage::ConsoleLine {
                kind: fairyflow_server::protocol::ConsoleLineKind::Echo,
                text,
                ..
            } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn undo_steps(s: &mut Session) -> usize {
    let mut steps = 0;
    while s.can_undo() {
        s.handle(ClientMessage::Undo);
        steps += 1;
    }
    steps
}

/// Feature 024, FR-014: completing a draw commits exactly one undo step and sends exactly one
/// echo, whatever the tool: a draw is never dropped for lack of an echo (Principle II).
#[test]
fn every_draw_tool_commits_one_undo_step_and_sends_one_echo() {
    for tool in [Tool::Rect, Tool::Ellipse, Tool::Line, Tool::Arrow] {
        // An arrow needs two ends, so a click alone draws none.
        for by_click in [false, true] {
            if by_click && tool == Tool::Arrow {
                continue;
            }
            let (_dir, mut s) = project();
            s.take_outbound();
            if by_click {
                click(&mut s, (200.0, 200.0), tool);
            } else {
                drag_with(&mut s, tool, (100.0, 100.0), (400.0, 300.0), false);
            }
            let out = s.take_outbound();
            assert_eq!(element_ids(&s).len(), 1, "{tool:?} click={by_click}");
            assert_eq!(echoes(&out).len(), 1, "{tool:?} click={by_click}: {out:?}");
            assert_eq!(undo_steps(&mut s), 1, "{tool:?} click={by_click}");
        }
    }
    // The pen draws a path from several clicks and a finish.
    let (_dir, mut s) = project();
    s.take_outbound();
    click(&mut s, (100.0, 100.0), Tool::Pen);
    click(&mut s, (300.0, 100.0), Tool::Pen);
    s.handle(ClientMessage::PenFinish { close: false });
    let out = s.take_outbound();
    assert_eq!(element_ids(&s).len(), 1);
    assert_eq!(echoes(&out).len(), 1, "{out:?}");
    assert_eq!(undo_steps(&mut s), 1);
}

#[test]
fn drawn_shapes_take_their_styles_dashes_and_line_ends() {
    let (_dir, mut s) = project();
    let mut settings = s.document().settings().clone();
    for (_, style) in &mut settings.styles {
        style.props.stroke_width = Some(fairyflow_core::NumberRef::Literal(
            fairyflow_core::Coord::from_pixels(2),
        ));
        style.props.dash = Some(fairyflow_core::DashRef::Literal(pixels(&[8, 4])));
        style.props.line_cap = Some(fairyflow_core::LineCap::Round);
    }
    s.commit_for_tests(vec![fairyflow_core::Op::SetProjectSettings { settings }])
        .unwrap();
    for (tool, y) in [
        (Tool::Rect, 100.0),
        (Tool::Line, 300.0),
        (Tool::Arrow, 400.0),
    ] {
        drag_with(&mut s, tool, (100.0, y), (300.0, y + 80.0), false);
    }
    let scene = s.document().scene(s.current_scene()).unwrap();
    assert_eq!(scene.elements().len(), 3);
    for element in scene.elements() {
        let stroke = element.kind().stroke().expect("an outline");
        assert_eq!(stroke.dash, pixels(&[8, 4]), "{}", element.id());
        assert_eq!(stroke.line_cap, fairyflow_core::LineCap::Round);
    }
}
