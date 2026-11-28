//! Presenting in the native player: what the editor exports and starts.

mod support;

use fairyflow_server::native_player::{PlayerReport, Players};
use fairyflow_server::protocol::{ClientMessage, ServerMessage};
use fairyflow_server::session::Session;
use std::cell::RefCell;
use std::ffi::OsString;
use std::path::Path;

/// A stand-in for the player that notes its arguments in `record` and then runs `then`.
fn command(record: &Path, then: &str) -> Vec<OsString> {
    let script = format!(r#"test -s "$1" && echo "$@" > "$0"; {then}"#);
    vec![
        "sh".into(),
        "-c".into(),
        script.into(),
        record.as_os_str().to_owned(),
    ]
}

fn reports(players: &Players, session: &mut Session, command: &[OsString]) -> Vec<PlayerReport> {
    session.handle(ClientMessage::PresentNative);
    let job = session.take_player_job().expect("a talk to play");
    let found = RefCell::new(Vec::new());
    players.play(job, command, 1, |report| found.borrow_mut().push(report));
    found.into_inner()
}

#[test]
fn the_player_gets_the_package_and_the_playheads_place() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = support::session_at(&dir.path().join("talk"));
    support::draw(&mut session, 100.0, 100.0);
    let record = dir.path().join("record");
    let found = reports(&Players::default(), &mut session, &command(&record, "true"));
    assert_eq!(found, [PlayerReport::Started]);
    let said = std::fs::read_to_string(record).unwrap();
    assert!(
        said.trim().ends_with("talk.ffpkg --scene=1 --segment=1"),
        "{said}"
    );
    // The package is removed once the player has exited, and the project got no export.
    assert!(!Path::new(said.split(' ').next().unwrap()).exists());
    assert!(!dir.path().join("talk/export").exists());
}

#[test]
fn a_player_that_fails_is_reported_and_the_next_one_can_start() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = support::session_at(&dir.path().join("talk"));
    let record = dir.path().join("record");
    let failing = command(&record, "echo 'no screen' >&2; exit 1");
    let found = reports(&Players::default(), &mut session, &failing);
    assert_eq!(
        found,
        [
            PlayerReport::Started,
            PlayerReport::Failed("no screen".into())
        ]
    );
    // One at a time: a second request while the first is being prepared is dropped.
    session.handle(ClientMessage::PresentNative);
    assert!(session.take_player_job().is_none());
    session.take_outbound();
    session.player_report(found[1].clone());
    assert!(session.take_outbound().iter().any(|m| matches!(
        m,
        ServerMessage::Notice { text, .. } if text == "Cannot play in the native player: no screen"
    )));
    session.handle(ClientMessage::PresentNative);
    assert!(session.take_player_job().is_some());
}
