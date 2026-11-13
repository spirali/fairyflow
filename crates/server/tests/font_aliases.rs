//! `[defaults.fonts]` aliases reach the editor's renderer on reload (feature 015, US4).

mod support;

use ff2_server::protocol::{NoticeLevel, ServerMessage};
use std::fs;
use support::*;

fn warnings(session: &mut ff2_server::session::Session) -> Vec<String> {
    session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Notice {
                level: NoticeLevel::Warning,
                text,
                ..
            } => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn aliases_are_applied_on_reload_and_missing_ones_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let mut session = session_at(&root);
    session.take_outbound();
    let manifest = root.join("project.toml");
    let base = fs::read_to_string(&manifest).unwrap();
    let base = base
        .split("\n[defaults.fonts]")
        .next()
        .unwrap()
        .trim_end()
        .to_string();

    fs::write(
        &manifest,
        format!("{base}\n\n[defaults.fonts]\npaths = []\nmonospace = \"Missing Font\"\n"),
    )
    .unwrap();
    session.files_changed(std::slice::from_ref(&manifest));
    assert_eq!(
        session
            .document()
            .settings()
            .fonts
            .aliases
            .get("monospace")
            .map(String::as_str),
        Some("Missing Font")
    );
    assert!(
        warnings(&mut session)
            .iter()
            .any(|w| w.contains("Missing Font") && w.contains("monospace")),
        "a missing alias font is a warning"
    );

    fs::write(
        &manifest,
        format!("{base}\n\n[defaults.fonts]\npaths = []\nfoo = \"Bar\"\n"),
    )
    .unwrap();
    session.files_changed(std::slice::from_ref(&manifest));
    let warned = warnings(&mut session);
    assert!(
        warned
            .iter()
            .any(|w| w.contains("\"foo\"") && w.contains("monospace")),
        "an unknown key lists the allowed names: {warned:?}"
    );
    assert!(session.document().settings().fonts.aliases.is_empty());
}
