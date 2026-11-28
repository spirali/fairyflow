//! One trust question per project folder (feature 029, research R-03).

mod support;

use fairyflow_server::console::{CodeLoaded, ConsoleReply, TrustStatus};
use fairyflow_server::protocol::{
    ClientMessage, CodeStateName, ConsoleLineKind, FileChange, FileChangeKind, NoticeAction,
    ProjectFile, ServerMessage,
};
use fairyflow_server::session::Session;
use support::code::*;

fn changes() -> Vec<FileChange> {
    [
        ("parts/new.py", FileChangeKind::Added),
        ("prologue.py", FileChangeKind::Changed),
        ("old.py", FileChangeKind::Removed),
    ]
    .map(|(file, change)| FileChange {
        file: file.to_string(),
        change,
    })
    .to_vec()
}

/// The check answered with "ask".
fn ask(session: &mut Session, changes: Vec<FileChange>) -> Vec<ServerMessage> {
    jobs(session);
    session.take_outbound();
    session.console_reply(ConsoleReply::Trust(TrustStatus::Ask {
        files: vec!["parts/new.py".to_string(), "prologue.py".to_string()],
        changes,
    }));
    session.take_outbound()
}

fn questions(messages: &[ServerMessage]) -> Vec<&ServerMessage> {
    messages
        .iter()
        .filter(|m| matches!(m, ServerMessage::TrustQuestion { .. }))
        .collect()
}

fn offers_trust(messages: &[ServerMessage]) -> bool {
    messages.iter().any(|m| {
        matches!(
            m,
            ServerMessage::Notice {
                action: Some(NoticeAction::TrustProject),
                ..
            }
        )
    })
}

#[test]
fn nothing_loads_before_the_answer() {
    let (_dir, root, mut session) = project();
    let sent = ask(&mut session, changes());
    let folder = root.canonicalize().unwrap().display().to_string();
    assert_eq!(
        questions(&sent),
        [&ServerMessage::TrustQuestion {
            folder,
            files: vec!["parts/new.py".to_string(), "prologue.py".to_string()],
            changes: changes(),
        }]
    );
    assert_eq!(jobs(&mut session), [""; 0]);
    // Anything else the editor does loads nothing either.
    session.handle(ClientMessage::Ping);
    session.handle(ClientMessage::Play);
    session.handle(ClientMessage::Play);
    assert_eq!(jobs(&mut session), [""; 0]);
    // A new window is asked again.
    session.client_connected();
    assert_eq!(questions(&session.take_outbound()).len(), 1);
    assert_eq!(jobs(&mut session), [""; 0]);
    session.handle(ClientMessage::TrustAnswer { trust: true });
    assert_eq!(jobs(&mut session), ["trust+load"]);
}

#[test]
fn a_declined_project_can_be_trusted_later() {
    let (_dir, _root, mut session) = project();
    ask(&mut session, Vec::new());
    session.handle(ClientMessage::TrustAnswer { trust: false });
    let sent = session.take_outbound();
    assert!(offers_trust(&sent), "{sent:?}");
    assert_eq!(jobs(&mut session), [""; 0]);
    session.client_connected();
    let sent = session.take_outbound();
    assert!(questions(&sent).is_empty());
    assert_eq!(statuses(&sent)[0].0, CodeStateName::Untrusted);
    session.handle(ClientMessage::TrustProject);
    assert_eq!(jobs(&mut session), ["trust+load"]);
}

#[test]
fn an_answer_given_while_a_command_runs_is_kept() {
    let (_dir, _root, mut session) = project();
    ask(&mut session, Vec::new());
    session.handle(ClientMessage::ConsoleRun {
        text: "1".to_string(),
    });
    jobs(&mut session);
    session.handle(ClientMessage::TrustAnswer { trust: true });
    assert_eq!(jobs(&mut session), [""; 0]);
    session.console_reply(ConsoleReply::Result(Box::new(command_result(
        fairyflow_server::console::CommandStatus::Ok,
    ))));
    assert_eq!(jobs(&mut session), ["trust+load"]);
}

#[test]
fn withdrawing_trust_stops_reloading() {
    let (_dir, root, mut session) = loaded();
    session.handle(ClientMessage::WithdrawTrust);
    assert_eq!(jobs(&mut session), ["withdraw"]);
    assert_eq!(
        statuses(&session.take_outbound()),
        [(CodeStateName::Untrusted, None, None)]
    );
    save(&mut session, &root, "prologue.py");
    assert_eq!(jobs(&mut session), [""; 0]);
}

#[test]
fn a_load_in_flight_when_trust_is_withdrawn_leaves_the_project_untrusted() {
    let (_dir, root, mut session) = loaded();
    save(&mut session, &root, "prologue.py");
    jobs(&mut session);
    session.handle(ClientMessage::WithdrawTrust);
    session.take_outbound();
    succeed(&mut session);
    assert!(statuses(&session.take_outbound()).is_empty());
    assert_eq!(jobs(&mut session), ["withdraw"]);
}

#[test]
fn changes_in_a_trusted_project_are_recorded_whether_or_not_they_load() {
    let (_dir, root, mut session) = loaded();
    save(&mut session, &root, "prologue.py");
    assert_eq!(jobs(&mut session), ["record", "load"]);
    // During the load, and after it failed.
    save(&mut session, &root, "a.py");
    succeed(&mut session);
    assert_eq!(jobs(&mut session), ["record", "load"]);
    reply(&mut session, failure());
    save(&mut session, &root, "a.py");
    assert_eq!(jobs(&mut session), ["record", "load"]);
}

#[test]
fn ten_saves_make_ten_loads_and_no_question() {
    let (_dir, root, mut session) = loaded();
    for round in 0..10 {
        save(&mut session, &root, "prologue.py");
        assert_eq!(jobs(&mut session), ["record", "load"], "round {round}");
        let result = if round % 3 == 0 {
            failure()
        } else {
            CodeLoaded::default()
        };
        reply(&mut session, result);
        assert!(questions(&session.take_outbound()).is_empty());
    }
}

fn save_in_editor(session: &mut Session, text: &str) -> Vec<ServerMessage> {
    session.handle(ClientMessage::OpenProjectFile {
        file: ProjectFile::Prologue,
    });
    let base = session
        .take_outbound()
        .into_iter()
        .find_map(|m| match m {
            ServerMessage::ProjectFile { digest, .. } => Some(digest),
            _ => None,
        })
        .unwrap();
    session.handle(ClientMessage::SaveProjectFile {
        file: ProjectFile::Prologue,
        text: text.to_string(),
        base_digest: base,
    });
    session.take_outbound()
}

#[test]
fn a_save_in_the_editor_of_an_untrusted_project_runs_nothing() {
    let (_dir, root, mut session) = project();
    ask(&mut session, Vec::new());
    session.handle(ClientMessage::TrustAnswer { trust: false });
    session.take_outbound();
    let sent = save_in_editor(&mut session, "y = 2\n");
    assert_eq!(
        std::fs::read_to_string(root.join("prologue.py")).unwrap(),
        "y = 2\n"
    );
    assert!(offers_trust(&sent), "{sent:?}");
    assert!(lines(&sent, ConsoleLineKind::Error).is_empty());
    assert_eq!(jobs(&mut session), [""; 0]);
}

#[test]
fn a_save_in_the_editor_of_a_trusted_project_waits_for_the_watcher() {
    let (_dir, root, mut session) = loaded();
    let sent = save_in_editor(&mut session, "y = 2\n");
    assert!(!offers_trust(&sent));
    assert_eq!(jobs(&mut session), [""; 0]);
    session.files_changed(&[root.join("prologue.py")]);
    assert_eq!(jobs(&mut session), ["record", "load"]);
}

/// A project that has no prologue.py when it opens.
fn without_code(known: bool) -> (tempfile::TempDir, std::path::PathBuf, Session) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let mut session = support::session_at(&root);
    assert_eq!(jobs(&mut session), ["check"]);
    session.console_reply(ConsoleReply::Trust(TrustStatus::NoCode { known }));
    session.take_outbound();
    (dir, root, session)
}

#[test]
fn a_new_prologue_is_checked() {
    let (_dir, root, mut session) = without_code(false);
    save(&mut session, &root, "helpers.py");
    assert_eq!(jobs(&mut session), [""; 0]);
    save(&mut session, &root, "prologue.py");
    assert_eq!(jobs(&mut session), ["check"]);
}

#[test]
fn in_a_trusted_folder_a_new_prologue_is_recorded_before_the_check() {
    let (_dir, root, mut session) = without_code(true);
    save(&mut session, &root, "prologue.py");
    assert_eq!(jobs(&mut session), ["record", "check"]);
}
