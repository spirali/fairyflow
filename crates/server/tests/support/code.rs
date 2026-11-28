//! Drives the session's side of loading project code, with console replies written here.

use fairyflow_server::console::{
    CodeLoaded, CommandResult, CommandStatus, ConsoleJob, ConsoleReply, TrustStatus,
};
use fairyflow_server::protocol::{CodeLocation, CodeStateName, ConsoleLineKind, ServerMessage};
use fairyflow_server::session::Session;
use std::fs;
use std::path::{Path, PathBuf};

/// A project with a `prologue.py`, its session connected and the trust check asked.
pub fn project() -> (tempfile::TempDir, PathBuf, Session) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("prologue.py"), "x = 1\n").unwrap();
    let session = super::session_at(&root);
    (dir, root, session)
}

/// A project whose code is trusted and loaded, with nothing waiting.
pub fn loaded() -> (tempfile::TempDir, PathBuf, Session) {
    let (dir, root, mut session) = project();
    trusted(&mut session);
    (dir, root, session)
}

/// Answers the trust check with "trusted" and the load that follows with success.
pub fn trusted(session: &mut Session) {
    assert_eq!(jobs(session), ["check"]);
    session.console_reply(ConsoleReply::Trust(TrustStatus::Trusted));
    assert_eq!(jobs(session), ["load"]);
    succeed(session);
    jobs(session);
    session.take_outbound();
}

/// The jobs asked of the console since the last call, by kind. A load that records trust is
/// `trust+load`.
pub fn jobs(session: &mut Session) -> Vec<&'static str> {
    session
        .take_console_jobs()
        .iter()
        .map(|job| match job {
            ConsoleJob::Run { .. } => "run",
            ConsoleJob::CheckTrust => "check",
            ConsoleJob::LoadCode { trust: true, .. } => "trust+load",
            ConsoleJob::LoadCode { trust: false, .. } => "load",
            ConsoleJob::WithdrawTrust => "withdraw",
            ConsoleJob::RecordFingerprints => "record",
            _ => "other",
        })
        .collect()
}

pub fn reply(session: &mut Session, loaded: CodeLoaded) {
    session.console_reply(ConsoleReply::CodeLoaded(loaded));
}

pub fn succeed(session: &mut Session) {
    reply(session, CodeLoaded::default());
}

pub fn location(file: &str, line: u32) -> CodeLocation {
    CodeLocation {
        file: file.to_string(),
        line,
    }
}

pub fn failure() -> CodeLoaded {
    CodeLoaded {
        error: Some(
            "Traceback (most recent call last):\n  File \"prologue.py\", line 3\nSyntaxError: invalid syntax"
                .to_string(),
        ),
        locations: vec![location("prologue.py", 1), location("parts/a.py", 3)],
        ..CodeLoaded::default()
    }
}

/// Writes a project file and reports it, as the watcher would.
pub fn save(session: &mut Session, root: &Path, file: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "x = 2\n").unwrap();
    session.files_changed(&[path]);
}

pub type Status = (CodeStateName, Option<String>, Option<CodeLocation>);

/// The code states published since the last call, and the rest of what was sent.
pub fn statuses(messages: &[ServerMessage]) -> Vec<Status> {
    messages
        .iter()
        .filter_map(|message| match message {
            ServerMessage::CodeStatus {
                state,
                error,
                location,
            } => Some((*state, error.clone(), location.clone())),
            _ => None,
        })
        .collect()
}

pub fn lines(messages: &[ServerMessage], kind: ConsoleLineKind) -> Vec<String> {
    messages
        .iter()
        .filter_map(|message| match message {
            ServerMessage::ConsoleLine { kind: k, text, .. } if *k == kind => Some(text.clone()),
            _ => None,
        })
        .collect()
}

pub fn command_result(status: CommandStatus) -> CommandResult {
    CommandResult {
        status,
        output: String::new(),
        error: None,
        ops: Vec::new(),
        allocator: fairyflow_core::IdAllocator::default(),
        request: Default::default(),
        summary: None,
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
