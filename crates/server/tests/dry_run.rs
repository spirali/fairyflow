//! Popover previews as dry runs of the same command (research R-12), without Python.

mod support;

use fairyflow_core::{Coord, ElementId, Op, Placement};
use fairyflow_server::console::{ConsoleJob, ConsoleReply};
use fairyflow_server::protocol::{ClientMessage, LayoutAction, ServerMessage};
use fairyflow_server::session::Session;
use support::eid;
use support::*;

fn setup() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    session.take_console_jobs();
    session.console_reply(ConsoleReply::Trust(
        fairyflow_server::console::TrustStatus::NoCode { known: false },
    ));
    draw(&mut session, 100.0, 100.0);
    draw(&mut session, 400.0, 300.0);
    session.take_outbound();
    (dir, session)
}

fn grid() -> LayoutAction {
    LayoutAction::Grid {
        targets: vec![eid("rect1"), eid("rect2")],
        source: "selection".into(),
        cols: 2,
        rows: 1,
        gap: [30.0, 30.0],
        cell: None,
        at: [0.0, 0.0],
        order: "rows".into(),
        by: "position".into(),
        group: false,
    }
}

/// Starts a dry run and returns its seq and text.
fn start(session: &mut Session, seq: u32) -> (u64, String) {
    session.handle(ClientMessage::DryRun {
        seq,
        action: grid(),
    });
    let jobs = session.take_console_jobs();
    match jobs.as_slice() {
        [ConsoleJob::DryRun { seq, text, .. }] => (*seq, text.clone()),
        _ => panic!("expected one dry run, got {}", jobs.len()),
    }
}

fn move_op(session: &Session, id: &str, x: i32, y: i32) -> Op {
    Op::SetPlacement {
        scene: session.current_scene().clone(),
        id: ElementId::parse(id).unwrap(),
        placement: Placement::at(Coord::from_pixels(x), Coord::from_pixels(y)),
    }
}

fn result(session: &mut Session) -> Option<(u32, Option<String>, usize)> {
    session.take_outbound().into_iter().find_map(|m| match m {
        ServerMessage::DryRunResult {
            seq, error, cells, ..
        } => Some((seq, error, cells.len())),
        _ => None,
    })
}

#[test]
fn a_dry_run_changes_neither_the_document_nor_the_undo_history() {
    let (_dir, mut s) = setup();
    let before = s.document().clone();
    let undo = s.can_undo();
    let (seq, text) = start(&mut s, 1);
    assert_eq!(
        text,
        "grid(scene.pick(\"rect1\", \"rect2\"), 2, 1, gap=30, at=(0, 0))"
    );
    let ops = vec![move_op(&s, "rect1", 0, 0), move_op(&s, "rect2", 130, 0)];
    s.console_reply(ConsoleReply::DryRun {
        seq,
        result: Ok(ops),
    });
    assert_eq!(result(&mut s), Some((1, None, 2)));
    assert_eq!(s.document(), &before);
    assert_eq!(s.can_undo(), undo);
}

#[test]
fn only_the_latest_dry_run_is_answered() {
    let (_dir, mut s) = setup();
    let (first, _) = start(&mut s, 1);
    // A second request while the first is in flight waits behind it.
    s.handle(ClientMessage::DryRun {
        seq: 2,
        action: grid(),
    });
    assert!(s.take_console_jobs().is_empty());
    s.console_reply(ConsoleReply::DryRun {
        seq: first,
        result: Ok(Vec::new()),
    });
    assert_eq!(result(&mut s), None, "the out-of-date answer is dropped");
    let jobs = s.take_console_jobs();
    let [ConsoleJob::DryRun { seq, .. }] = jobs.as_slice() else {
        panic!("the latest request runs next");
    };
    assert_eq!(*seq, 2);
    s.console_reply(ConsoleReply::DryRun {
        seq: 2,
        result: Ok(Vec::new()),
    });
    assert_eq!(result(&mut s).map(|r| r.0), Some(2));
}

#[test]
fn an_error_comes_back_as_text() {
    let (_dir, mut s) = setup();
    let (seq, _) = start(&mut s, 4);
    s.console_reply(ConsoleReply::DryRun {
        seq,
        result: Err("Traceback\nValueError: 2 more segments are needed".into()),
    });
    assert_eq!(
        result(&mut s),
        Some((4, Some("ValueError: 2 more segments are needed".into()), 0))
    );
}

#[test]
fn the_preview_is_dropped_on_clear_and_on_undo() {
    let (_dir, mut s) = setup();
    for clear in [true, false] {
        let (seq, _) = start(&mut s, if clear { 5 } else { 6 });
        let ops = vec![move_op(&s, "rect1", 0, 0)];
        s.console_reply(ConsoleReply::DryRun {
            seq,
            result: Ok(ops),
        });
        s.take_outbound();
        assert_eq!(rendered_rect_x(&mut s), 0.0, "the frame shows the preview");
        if clear {
            s.handle(ClientMessage::DryRunClear);
        } else {
            s.handle(ClientMessage::Undo);
            s.handle(ClientMessage::Redo);
        }
        assert_eq!(
            rendered_rect_x(&mut s),
            100.0,
            "the frame shows the document"
        );
    }
}

/// Where the next frame shows rect1, from its geometry.
fn rendered_rect_x(session: &mut Session) -> f64 {
    session.handle(ClientMessage::Select {
        ids: vec![eid("rect1")],
    });
    session.next_render();
    let x = session.take_outbound().into_iter().find_map(|m| match m {
        ServerMessage::Geometry { bounds, seq, .. } => {
            session.handle(ClientMessage::FrameAck { seq });
            bounds.first().map(|b| b.x)
        }
        _ => None,
    });
    x.expect("a frame")
}

#[test]
fn a_grid_dry_run_reports_cells_and_extra_rows() {
    let (_dir, mut s) = setup();
    draw(&mut s, 700.0, 100.0);
    s.take_outbound();
    let action = LayoutAction::Grid {
        targets: vec![eid("rect1"), eid("rect2"), eid("rect3")],
        source: "selection".into(),
        cols: 2,
        rows: 1,
        gap: [0.0, 0.0],
        cell: None,
        at: [0.0, 0.0],
        order: "rows".into(),
        by: "position".into(),
        group: false,
    };
    s.handle(ClientMessage::DryRun { seq: 9, action });
    let jobs = s.take_console_jobs();
    let [ConsoleJob::DryRun { seq, .. }] = jobs.as_slice() else {
        panic!("a dry run");
    };
    let ops = vec![
        move_op(&s, "rect1", 0, 0),
        move_op(&s, "rect2", 100, 0),
        move_op(&s, "rect3", 0, 100),
    ];
    s.console_reply(ConsoleReply::DryRun {
        seq: *seq,
        result: Ok(ops),
    });
    let (cells, extra) = s
        .take_outbound()
        .into_iter()
        .find_map(|m| match m {
            ServerMessage::DryRunResult {
                cells, extra_rows, ..
            } => Some((cells, extra_rows)),
            _ => None,
        })
        .unwrap();
    assert_eq!(extra, 1, "three elements in two columns need a second row");
    let positions: Vec<(f64, f64)> = cells.iter().map(|c| (c.x, c.y)).collect();
    assert_eq!(positions, [(0.0, 0.0), (100.0, 0.0), (0.0, 100.0)]);
}

#[test]
fn stagger_births_come_back_as_badges() {
    let (_dir, mut s) = setup();
    s.handle(ClientMessage::DryRun {
        seq: 3,
        action: LayoutAction::Stagger {
            ids: vec![eid("rect1"), eid("rect2")],
            start: 1,
            order: "top".into(),
            fade: true,
            cues: true,
        },
    });
    let jobs = s.take_console_jobs();
    let [ConsoleJob::DryRun { seq, text, .. }] = jobs.as_slice() else {
        panic!("a dry run");
    };
    assert_eq!(
        text,
        "scene.pick(\"rect1\", \"rect2\").stagger_births(start=1, order=\"top\", fade=0.3, cues=True)"
    );
    let scene = s.current_scene().clone();
    let first = s.document().scene(&scene).unwrap().segments()[0]
        .id()
        .clone();
    let ops = vec![fairyflow_core::Op::SetLifetime {
        scene,
        id: fairyflow_core::ElementId::parse("rect2").unwrap(),
        lifetime: fairyflow_core::Lifetime {
            from: Some(first),
            to: None,
        },
    }];
    s.console_reply(ConsoleReply::DryRun {
        seq: *seq,
        result: Ok(ops),
    });
    let births = s
        .take_outbound()
        .into_iter()
        .find_map(|m| match m {
            ServerMessage::DryRunResult { births, .. } => Some(births),
            _ => None,
        })
        .unwrap();
    assert_eq!(births.len(), 1);
    assert_eq!((births[0].id.as_str(), births[0].segment), ("rect2", 1));
}
