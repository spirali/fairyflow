//! Playback through the editor session. Next, Back and Back again themselves are tested in
//! `fairyflow-core` (`tests/playback.rs`).

mod support;

mod through_the_session {
    use super::support::*;
    use fairyflow_server::protocol::ClientMessage;
    use fairyflow_server::session::Session;
    use std::path::PathBuf;

    fn animated() -> (tempfile::TempDir, Session, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let session = session_at(dir.path());
        let scene = session.current_scene().to_string();
        let text = format!(
            r##"{{ "schema_version": 9, "id": "{scene}", "elements": [
  {{ "id": "rect1", "kind": "rect", "x": 0, "y": 0, "w": 10, "h": 10,
     "fill": "#112233ff", "corner_radius": 0, "tracks": {{ "x": [
       {{ "seg": "s1", "at": 0, "v": 0, "ease": "linear" }},
       {{ "seg": "s1", "at": 1000, "v": 100, "ease": "linear" }} ] }} }} ] }}
"##
        );
        let path = dir.path().join("scenes/scene-1.json");
        std::fs::write(&path, text).unwrap();
        let mut session = session;
        session.files_changed(std::slice::from_ref(&path));
        (dir, session, path)
    }

    fn playing(session: &mut Session) -> bool {
        session.handle(ClientMessage::Play);
        session.timeline_deadline().is_some()
    }

    #[test]
    fn an_edit_stops_playback() {
        let (_dir, mut session, _) = animated();
        assert!(playing(&mut session));
        session.handle(ClientMessage::AddCue);
        assert!(!session.is_playing());
    }

    #[test]
    fn the_heartbeat_does_not_stop_playback() {
        let (_dir, mut session, _) = animated();
        assert!(playing(&mut session));
        session.handle(ClientMessage::Ping);
        assert!(session.is_playing());
    }

    #[test]
    fn a_console_command_stops_playback() {
        let (_dir, mut session, _) = animated();
        assert!(playing(&mut session));
        session.handle(ClientMessage::ConsoleRun {
            text: "print(1)".to_string(),
        });
        assert!(!session.is_playing());
    }

    #[test]
    fn a_file_reload_stops_playback() {
        let (_dir, mut session, path) = animated();
        assert!(playing(&mut session));
        let text = std::fs::read_to_string(&path)
            .unwrap()
            .replace("\"y\": 0", "\"y\": 5");
        std::fs::write(&path, text).unwrap();
        session.files_changed(std::slice::from_ref(&path));
        assert!(!session.is_playing());
    }

    #[test]
    fn a_full_frame_follows_playback() {
        let (_dir, mut session, _) = animated();
        let first = session.next_render().unwrap();
        session.handle(ClientMessage::FrameAck { seq: first.seq });
        assert!(playing(&mut session));
        session.handle(ClientMessage::Play);
        let last = session.next_render().unwrap();
        assert!(last.regions.is_none());
    }
}
