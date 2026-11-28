//! What the session reports to the process that started it (feature 030, data-model.md).

mod support;

use fairyflow_server::console::{CodeLoaded, CommandStatus, ConsoleReply};
use fairyflow_server::events::EditorEvent;
use fairyflow_server::protocol::ClientMessage;
use fairyflow_server::session::Session;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, Mutex};
use support::code::*;
use support::*;

type Events = Arc<Mutex<Vec<EditorEvent>>>;

fn listen(session: &mut Session) -> Events {
    let events = Events::default();
    let sink = events.clone();
    session.set_events(Arc::new(move |event| sink.lock().unwrap().push(event)));
    events
}

fn taken(events: &Events) -> Vec<EditorEvent> {
    std::mem::take(&mut events.lock().unwrap())
}

fn problems(events: &Events) -> Vec<String> {
    taken(events)
        .into_iter()
        .map(|event| match event {
            EditorEvent::Problem { text, .. } => text,
            other => panic!("not a problem: {other:?}"),
        })
        .collect()
}

#[test]
fn a_save_is_reported_once_and_only_when_something_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    let events = listen(&mut session);
    session.flush().unwrap();
    assert_eq!(taken(&events), []);
    draw(&mut session, 100.0, 100.0);
    session.flush().unwrap();
    let saved = taken(&events);
    assert!(
        matches!(saved[..], [EditorEvent::Saved { files: 1.., .. }]),
        "{saved:?}"
    );
    session.flush().unwrap();
    assert_eq!(taken(&events), []);
}

#[test]
fn a_warning_notice_is_a_problem() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let mut session = session_at(&root);
    draw(&mut session, 100.0, 100.0);
    let events = listen(&mut session);
    let scenes = root.join("scenes");
    fs::set_permissions(&scenes, fs::Permissions::from_mode(0o500)).unwrap();
    let result = session.flush();
    fs::set_permissions(&scenes, fs::Permissions::from_mode(0o700)).unwrap();
    let error = result.unwrap_err();
    assert_eq!(problems(&events), [format!("Could not save: {error}")]);
}

#[test]
fn an_information_notice_is_no_event() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    session.handle(ClientMessage::AddScene);
    let events = listen(&mut session);
    let id = session.current_scene().to_string();
    session.handle(ClientMessage::DeleteScene { id });
    assert_eq!(session.document().scenes().len(), 1, "the scene is deleted");
    assert_eq!(taken(&events), []);
}

#[test]
fn project_code_that_fails_to_load_is_one_problem() {
    let (_dir, root, mut session) = loaded();
    let events = listen(&mut session);
    save(&mut session, &root, "prologue.py");
    jobs(&mut session);
    reply(
        &mut session,
        CodeLoaded {
            error: Some(
                "Traceback (most recent call last):\n  File \"prologue.py\", line 4, in <module>\nNameError: x\n"
                    .to_string(),
            ),
            locations: vec![location("prologue.py", 4)],
            ..CodeLoaded::default()
        },
    );
    assert_eq!(problems(&events), ["prologue.py line 4: NameError: x"]);
}

#[test]
fn a_failing_console_command_is_no_event() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    let events = listen(&mut session);
    session.handle(ClientMessage::ConsoleRun {
        text: "1 / 0".to_string(),
    });
    let mut result = command_result(CommandStatus::Error);
    result.error = Some("ZeroDivisionError: division by zero".to_string());
    session.console_reply(ConsoleReply::Result(Box::new(result)));
    assert_eq!(taken(&events), []);
}
