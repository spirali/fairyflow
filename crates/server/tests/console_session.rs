//! The session's side of running commands, without Python.

mod support;

use fairyflow_core::{Coord, ElementId, IdAllocator, Op};
use fairyflow_server::console::{
    CommandRequest, CommandResult, CommandStatus, ConsoleJob, ConsoleReply,
};
use fairyflow_server::protocol::{
    ClientMessage, ConsoleLineKind, ConsoleStateName, ServerMessage, Tool,
};
use fairyflow_server::session::Session;
use std::fs;
use std::time::{Duration, Instant};
use support::*;

fn result(status: CommandStatus, ops: Vec<Op>) -> CommandResult {
    CommandResult {
        status,
        output: String::new(),
        error: (status == CommandStatus::Error).then(|| "boom".to_string()),
        ops,
        allocator: IdAllocator::default(),
        request: CommandRequest::None,
        summary: Some("done".to_string()),
        side_effects: Vec::new(),
        copy_history: Vec::new(),
        selection: None,
        playhead: None,
        open_files: Vec::new(),
        created_files: Vec::new(),
        clipboard: None,
        force: false,
        regenerate: Vec::new(),
        locations: Vec::new(),
        code_load: None,
    }
}

fn setup() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    session.take_console_jobs();
    session.console_reply(ConsoleReply::Trust(
        fairyflow_server::console::TrustStatus::NoCode { known: false },
    ));
    draw(&mut session, 100.0, 100.0);
    (dir, session)
}

/// Starts a command and takes it past the completeness check.
fn start(session: &mut Session, text: &str) {
    session.handle(ClientMessage::ConsoleRun {
        text: text.to_string(),
    });
    assert!(matches!(
        session.take_console_jobs().as_slice(),
        [ConsoleJob::Run { .. }]
    ));
}

fn move_op(session: &Session) -> Op {
    Op::SetPlacement {
        scene: session.current_scene().clone(),
        id: ElementId::parse("rect1").unwrap(),
        placement: fairyflow_core::Placement::at(Coord::from_pixels(500), Coord::from_pixels(500)),
    }
}

fn refused(session: &mut Session) -> bool {
    session
        .take_outbound()
        .iter()
        .any(|m| matches!(m, ServerMessage::Refused { reason, .. } if reason.contains("console")))
}

fn lines(session: &mut Session, kind: ConsoleLineKind) -> Vec<String> {
    session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::ConsoleLine { kind: k, text, .. } if k == kind => Some(text),
            _ => None,
        })
        .collect()
}

fn undo_steps(session: &mut Session) -> usize {
    let mut steps = 0;
    while session.can_undo() {
        session.handle(ClientMessage::Undo);
        steps += 1;
    }
    steps
}

#[test]
fn a_command_is_one_undo_step() {
    let (_dir, mut session) = setup();
    start(&mut session, "move");
    let op = move_op(&session);
    let mut allocator_result = result(CommandStatus::Ok, vec![op.clone(), op]);
    allocator_result.allocator = IdAllocator::default();
    session.console_reply(ConsoleReply::Result(Box::new(allocator_result)));
    assert_eq!(rect_position(&session, "rect1"), (500.0, 500.0));
    session.handle(ClientMessage::Undo);
    assert_eq!(rect_position(&session, "rect1"), (100.0, 100.0));
}

#[test]
fn a_command_with_no_ops_adds_no_undo_step() {
    let (_dir, mut session) = setup();
    start(&mut session, "rect1.x");
    session.console_reply(ConsoleReply::Result(Box::new(result(
        CommandStatus::Ok,
        Vec::new(),
    ))));
    assert_eq!(undo_steps(&mut session), 1, "only the drawn rectangle");
}

#[test]
fn a_failed_command_changes_nothing() {
    let (_dir, mut session) = setup();
    let document = session.document().clone();
    start(&mut session, "bad");
    let op = move_op(&session);
    session.console_reply(ConsoleReply::Result(Box::new(result(
        CommandStatus::Error,
        vec![op],
    ))));
    assert_eq!(session.document(), &document);
    assert_eq!(lines(&mut session, ConsoleLineKind::Error), ["boom"]);
}

#[test]
fn edits_are_refused_while_running() {
    let (_dir, mut session) = setup();
    start(&mut session, "loop");
    session.take_outbound();
    session.handle(ClientMessage::DeleteSelection);
    assert!(refused(&mut session));
    session.handle(ClientMessage::Undo);
    assert!(refused(&mut session));
    assert_eq!(element_ids(&session), ["rect1"]);
}

#[test]
fn pressing_only_selects_while_running() {
    let (_dir, mut session) = setup();
    session.handle(ClientMessage::Select { ids: Vec::new() });
    start(&mut session, "loop");
    drag(&mut session, (150.0, 150.0), (900.0, 900.0), Tool::Select);
    assert_eq!(session.selection().len(), 1);
    assert_eq!(rect_position(&session, "rect1"), (100.0, 100.0));
    drag(&mut session, (500.0, 500.0), (900.0, 900.0), Tool::Rect);
    assert_eq!(element_ids(&session), ["rect1"]);
}

#[test]
fn new_commands_are_refused_until_idle() {
    let (_dir, mut session) = setup();
    start(&mut session, "loop");
    session.take_outbound();
    session.handle(ClientMessage::ConsoleRun {
        text: "other".to_string(),
    });
    assert!(refused(&mut session));
    assert!(session.take_console_jobs().is_empty());
}

fn finished(session: &mut Session) -> Vec<bool> {
    session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::ConsoleFinished { ok } => Some(ok),
            _ => None,
        })
        .collect()
}

#[test]
fn the_window_is_told_whether_a_run_succeeded() {
    let (_dir, mut session) = setup();
    for (status, expected) in [
        (CommandStatus::Ok, true),
        (CommandStatus::Error, false),
        (CommandStatus::Interrupted, false),
    ] {
        start(&mut session, "x");
        session.take_outbound();
        session.console_reply(ConsoleReply::Result(Box::new(result(status, Vec::new()))));
        assert_eq!(finished(&mut session), [expected]);
    }
}

#[test]
fn an_abandoned_command_reports_no_outcome() {
    let (_dir, mut session) = setup();
    start(&mut session, "stuck");
    abandon(&mut session);
    session.take_outbound();
    session.console_reply(ConsoleReply::Result(Box::new(result(
        CommandStatus::Ok,
        Vec::new(),
    ))));
    assert!(finished(&mut session).is_empty());
}

#[test]
fn an_empty_cell_does_nothing() {
    let (_dir, mut session) = setup();
    session.handle(ClientMessage::ConsoleRun {
        text: "  \n ".to_string(),
    });
    assert!(session.take_console_jobs().is_empty());
    assert!(!session.console_busy());
}

fn scene_text(id: &str) -> String {
    format!("{{\n  \"schema_version\": 9,\n  \"id\": \"{id}\",\n  \"elements\": []\n}}\n")
}

#[test]
fn file_changes_wait_for_the_command() {
    let (_dir, mut session) = setup();
    session.flush().unwrap();
    let root = session.files().root().to_path_buf();
    let path = root.join("scenes/scene-1.json");
    start(&mut session, "loop");
    fs::write(&path, scene_text(session.current_scene().as_str())).unwrap();
    session.files_changed(std::slice::from_ref(&path));
    assert_eq!(element_ids(&session), ["rect1"], "not while running");
    session.console_reply(ConsoleReply::Result(Box::new(result(
        CommandStatus::Ok,
        Vec::new(),
    ))));
    assert!(element_ids(&session).is_empty(), "loaded afterwards");
}

fn abandon(session: &mut Session) {
    session.handle(ClientMessage::ConsoleInterrupt);
    assert!(session.take_console_interrupt());
    let at = session.console_deadline().expect("interrupted");
    assert!(at <= Instant::now() + Duration::from_secs(2));
    session.console_tick(at);
}

#[test]
fn abandoning_resumes_gui_edits_and_discards_the_late_result() {
    let (_dir, mut session) = setup();
    let document = session.document().clone();
    start(&mut session, "stuck");
    abandon(&mut session);
    assert!(!session.console_busy());
    assert!(session.console_stuck());
    let warnings = lines(&mut session, ConsoleLineKind::Warning);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("abandoned"));

    let op = move_op(&session);
    session.console_reply(ConsoleReply::Result(Box::new(result(
        CommandStatus::Ok,
        vec![op],
    ))));
    assert_eq!(session.document(), &document);
    assert!(!session.console_stuck());
}

#[test]
fn abandoning_is_not_early() {
    let (_dir, mut session) = setup();
    start(&mut session, "stuck");
    session.handle(ClientMessage::ConsoleInterrupt);
    session.console_tick(Instant::now());
    assert!(session.console_busy());
}

#[test]
fn deferred_files_load_when_abandoned() {
    let (_dir, mut session) = setup();
    session.flush().unwrap();
    let root = session.files().root().to_path_buf();
    let path = root.join("scenes/scene-1.json");
    start(&mut session, "stuck");
    fs::write(&path, scene_text(session.current_scene().as_str())).unwrap();
    session.files_changed(std::slice::from_ref(&path));
    abandon(&mut session);
    assert!(element_ids(&session).is_empty());
}

#[test]
fn new_commands_are_refused_while_abandoned() {
    let (_dir, mut session) = setup();
    start(&mut session, "stuck");
    abandon(&mut session);
    session.take_outbound();
    session.handle(ClientMessage::ConsoleRun {
        text: "x".to_string(),
    });
    assert!(refused(&mut session));
}

#[test]
fn completions_are_empty_unless_idle() {
    let (_dir, mut session) = setup();
    start(&mut session, "loop");
    session.take_outbound();
    session.handle(ClientMessage::ConsoleComplete {
        text: "re".to_string(),
        cursor: 2,
    });
    assert!(session.take_console_jobs().is_empty());
    assert!(
        session.take_outbound().iter().any(
            |m| matches!(m, ServerMessage::ConsoleCompletions { items, .. } if items.is_empty())
        )
    );
}

#[test]
fn undo_after_abandon_is_allowed() {
    let (_dir, mut session) = setup();
    start(&mut session, "stuck");
    abandon(&mut session);
    session.handle(ClientMessage::Undo);
    assert!(element_ids(&session).is_empty());
    let _ = ConsoleStateName::Idle;
}

fn undo_notices(session: &mut Session) -> usize {
    session
        .take_outbound()
        .iter()
        .filter(|m| {
            matches!(
                m,
                ServerMessage::Notice {
                    action: Some(fairyflow_server::protocol::NoticeAction::Undo),
                    ..
                }
            )
        })
        .count()
}

#[test]
fn the_undo_notice_is_shown_exactly_when_a_command_dropped_something_unnamed() {
    let (_dir, mut session) = setup();
    // A summary that says "removed" (a key, a variable, an element removed by name) is not a
    // reason by itself: only the structured side effects are (FR-017a).
    start(&mut session, "rect1.clear_key('x')");
    let mut removal = result(CommandStatus::Ok, vec![move_op(&session)]);
    removal.summary = Some("removed key 1 element".to_string());
    session.console_reply(ConsoleReply::Result(Box::new(removal)));
    assert_eq!(undo_notices(&mut session), 0);

    start(&mut session, "row.direction = 'row'");
    let mut dropped = result(CommandStatus::Ok, vec![move_op(&session)]);
    dropped.side_effects = vec![fairyflow_core::SideEffect::BindingDropped {
        element: ElementId::parse("rect1").unwrap(),
        member: "x".to_string(),
    }];
    session.console_reply(ConsoleReply::Result(Box::new(dropped)));
    assert_eq!(undo_notices(&mut session), 1);
}
