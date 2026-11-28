//! Editing project.toml and prologue.py inside the editor (feature 012, User Story 4).

mod support;

use fairyflow_server::protocol::{ClientMessage, ProjectFile, ServerMessage};
use std::fs;
use support::*;

fn project() -> (
    tempfile::TempDir,
    std::path::PathBuf,
    fairyflow_server::session::Session,
) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let session = session_at(&root);
    (dir, root, session)
}

/// Opens a file in the editor and returns its text and digest.
fn open(session: &mut fairyflow_server::session::Session, file: ProjectFile) -> (String, String) {
    session.take_outbound();
    session.handle(ClientMessage::OpenProjectFile { file });
    session
        .take_outbound()
        .into_iter()
        .find_map(|m| match m {
            ServerMessage::ProjectFile { text, digest, .. } => Some((text, digest)),
            _ => None,
        })
        .expect("the file is sent")
}

fn save(
    session: &mut fairyflow_server::session::Session,
    file: ProjectFile,
    text: &str,
    digest: &str,
) -> Vec<ServerMessage> {
    session.handle(ClientMessage::SaveProjectFile {
        file,
        text: text.to_string(),
        base_digest: digest.to_string(),
    });
    session.take_outbound()
}

fn resolution(session: &fairyflow_server::session::Session) -> (u32, u32) {
    session.document().settings().resolution
}

#[test]
fn valid_settings_are_written_verbatim_applied_and_undone_in_one_step() {
    let (_dir, root, mut session) = project();
    let (text, digest) = open(&mut session, ProjectFile::Settings);
    assert!(text.contains("resolution = [1920, 1080]"));
    let edited = text.replace(
        "resolution = [1920, 1080]",
        "resolution = [1280, 720] # smaller",
    );
    let messages = save(&mut session, ProjectFile::Settings, &edited, &digest);
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, ServerMessage::ProjectFileSaved { .. }))
    );
    assert_eq!(
        fs::read_to_string(root.join("project.toml")).unwrap(),
        edited
    );
    assert_eq!(resolution(&session), (1280, 720));
    session.handle(ClientMessage::Undo);
    assert_eq!(resolution(&session), (1920, 1080));
}

#[test]
fn settings_that_are_not_valid_are_refused_with_their_line() {
    let (_dir, root, mut session) = project();
    let before = fs::read_to_string(root.join("project.toml")).unwrap();
    let (text, digest) = open(&mut session, ProjectFile::Settings);
    let broken = text.replace("resolution = [1920, 1080]", "resolution = ");
    let messages = save(&mut session, ProjectFile::Settings, &broken, &digest);
    let error = messages.iter().find_map(|m| match m {
        ServerMessage::ProjectFileError { line, .. } => Some(*line),
        _ => None,
    });
    assert!(matches!(error, Some(Some(_))), "{messages:?}");
    assert_eq!(
        fs::read_to_string(root.join("project.toml")).unwrap(),
        before
    );
    assert_eq!(resolution(&session), (1920, 1080));
}

#[test]
fn a_file_changed_on_disk_since_it_was_opened_is_not_overwritten() {
    let (_dir, root, mut session) = project();
    let (text, digest) = open(&mut session, ProjectFile::Settings);
    let outside = format!("# edited elsewhere\n{text}");
    fs::write(root.join("project.toml"), &outside).unwrap();
    let messages = save(&mut session, ProjectFile::Settings, &text, &digest);
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, ServerMessage::ProjectFileConflict { .. })),
        "{messages:?}"
    );
    assert_eq!(
        fs::read_to_string(root.join("project.toml")).unwrap(),
        outside
    );
}

#[test]
fn a_missing_prologue_opens_empty_and_saving_creates_it() {
    let (_dir, root, mut session) = project();
    let (text, digest) = open(&mut session, ProjectFile::Prologue);
    assert_eq!(text, "");
    let messages = save(
        &mut session,
        ProjectFile::Prologue,
        "def hi():\n    return 1\n",
        &digest,
    );
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, ServerMessage::ProjectFileSaved { .. }))
    );
    assert_eq!(
        fs::read_to_string(root.join("prologue.py")).unwrap(),
        "def hi():\n    return 1\n"
    );
}
