mod support;

use fairyflow_server::protocol::{ClientMessage, NoticeLevel, ServerMessage};
use fairyflow_server::session::Session;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use support::*;

fn scene_text(id: &str, x: u32) -> String {
    format!(
        r##"{{
  "schema_version": 9,
  "id": "{id}",
  "elements": [
    {{
      "id": "rect9",
      "kind": "rect",
      "x": {x},
      "y": 0,
      "w": 10,
      "h": 10,
      "fill": "#112233ff",
      "corner_radius": 0
    }}
  ]
}}
"##
    )
}

fn scene_file(root: &Path) -> PathBuf {
    root.join("scenes/scene-1.json")
}

fn current_id(session: &Session) -> String {
    session.current_scene().to_string()
}

fn warnings(session: &mut Session) -> Vec<String> {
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

fn setup() -> (tempfile::TempDir, PathBuf, Session) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let session = session_at(&root);
    (dir, root, session)
}

#[test]
fn an_external_change_is_one_undo_step() {
    let (_dir, root, mut session) = setup();
    let path = scene_file(&root);
    fs::write(&path, scene_text(&current_id(&session), 42)).unwrap();
    session.files_changed(std::slice::from_ref(&path));
    assert_eq!(element_ids(&session), ["rect9"]);
    assert_eq!(rect_position(&session, "rect9"), (42.0, 0.0));
    session.handle(ClientMessage::Undo);
    assert!(element_ids(&session).is_empty());
}

#[test]
fn a_new_rectangle_never_collides_with_a_reloaded_id() {
    let (_dir, root, mut session) = setup();
    let path = scene_file(&root);
    fs::write(&path, scene_text(&current_id(&session), 42)).unwrap();
    session.files_changed(&[path]);
    draw(&mut session, 300.0, 300.0);
    assert_eq!(element_ids(&session), ["rect9", "rect10"]);
}

#[test]
fn self_writes_are_ignored() {
    let (_dir, root, mut session) = setup();
    draw(&mut session, 100.0, 100.0);
    session.flush().unwrap();
    let undoable = session.can_undo();
    session.handle(ClientMessage::Undo);
    session.handle(ClientMessage::Redo);
    session.flush().unwrap();
    let document = session.document().clone();
    session.files_changed(&[scene_file(&root), root.join("project.toml")]);
    assert_eq!(session.document(), &document);
    assert_eq!(session.can_undo(), undoable);
    session.handle(ClientMessage::Undo);
    assert!(element_ids(&session).is_empty(), "no extra undo step");
}

#[test]
fn rewriting_identical_content_right_after_opening_is_not_a_change() {
    let (_dir, root, mut session) = setup();
    let path = scene_file(&root);
    let bytes = fs::read(&path).unwrap();
    fs::write(&path, bytes).unwrap();
    session.files_changed(&[path]);
    assert!(!session.can_undo());
}

#[test]
fn a_burst_of_changes_is_one_step() {
    let (_dir, root, mut session) = setup();
    let id = current_id(&session);
    let first = scene_file(&root);
    let second = root.join("scenes/added.json");
    fs::write(&first, scene_text(&id, 7)).unwrap();
    fs::write(&second, scene_text("addedscene", 8)).unwrap();
    let manifest = root.join("project.toml");
    let text = fs::read_to_string(&manifest).unwrap().replace(
        "scenes = [\"scene-1\"]",
        "scenes = [\"added\", \"scene-1\"]",
    );
    fs::write(&manifest, text).unwrap();
    session.files_changed(&[first, second, manifest]);
    let names: Vec<_> = session
        .document()
        .scenes()
        .iter()
        .map(|s| s.name().to_string())
        .collect();
    assert_eq!(names, ["added", "scene-1"]);
    assert_eq!(rect_position(&session, "rect9"), (7.0, 0.0));
    session.handle(ClientMessage::Undo);
    assert_eq!(session.document().scenes().len(), 1);
    assert!(element_ids(&session).is_empty());
    assert!(!session.can_undo());
}

#[test]
fn a_rename_on_disk_keeps_the_scene_identity() {
    let (_dir, root, mut session) = setup();
    let id = session.current_scene().clone();
    let old = scene_file(&root);
    let new = root.join("scenes/renamed.json");
    fs::rename(&old, &new).unwrap();
    let manifest = root.join("project.toml");
    let text = fs::read_to_string(&manifest)
        .unwrap()
        .replace("scene-1", "renamed");
    fs::write(&manifest, text).unwrap();
    session.files_changed(&[old, new, manifest]);
    assert_eq!(session.document().scene(&id).unwrap().name(), "renamed");
}

#[test]
fn an_invalid_file_keeps_the_last_good_state_and_is_not_overwritten() {
    let (_dir, root, mut session) = setup();
    draw(&mut session, 100.0, 100.0);
    session.flush().unwrap();
    let path = scene_file(&root);
    let document = session.document().clone();
    fs::write(&path, "<<<<<<< conflict").unwrap();
    session.take_outbound();
    session.files_changed(std::slice::from_ref(&path));
    assert_eq!(session.document(), &document);
    assert_eq!(warnings(&mut session).len(), 1);

    draw(&mut session, 300.0, 100.0);
    session.flush().unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"<<<<<<< conflict");

    fs::write(&path, scene_text(&current_id(&session), 5)).unwrap();
    session.files_changed(std::slice::from_ref(&path));
    assert_eq!(element_ids(&session), ["rect9"]);
    draw(&mut session, 300.0, 100.0);
    session.flush().unwrap();
    assert!(fs::read_to_string(&path).unwrap().contains("rect10"));
}

#[test]
fn an_invalid_manifest_keeps_the_last_good_state() {
    let (_dir, root, mut session) = setup();
    let manifest = root.join("project.toml");
    let document = session.document().clone();
    fs::write(&manifest, "this is not = [ valid").unwrap();
    session.take_outbound();
    session.files_changed(std::slice::from_ref(&manifest));
    assert_eq!(session.document(), &document);
    assert_eq!(warnings(&mut session).len(), 1);
    assert_eq!(
        fs::read_to_string(&manifest).unwrap(),
        "this is not = [ valid"
    );
}

#[test]
fn a_manifest_change_appears_as_settings() {
    let (_dir, root, mut session) = setup();
    let manifest = root.join("project.toml");
    let text = fs::read_to_string(&manifest)
        .unwrap()
        .replace("[1920, 1080]", "[1280, 720]");
    fs::write(&manifest, &text).unwrap();
    session.files_changed(std::slice::from_ref(&manifest));
    assert_eq!(session.document().settings().resolution, (1280, 720));
    session.flush().unwrap();
    assert_eq!(fs::read_to_string(&manifest).unwrap(), text);
}

#[test]
fn the_watcher_reports_a_change_within_two_seconds() {
    let (_dir, root, session) = setup();
    let (sender, received) = mpsc::channel();
    let _watcher = fairyflow_project::watcher::watch(&root, move |paths| {
        let _ = sender.send(paths);
    })
    .unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let start = Instant::now();
    let path = scene_file(&root);
    fs::write(&path, scene_text(&current_id(&session), 1)).unwrap();
    let paths = received.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(start.elapsed() < Duration::from_secs(2));
    assert!(paths.iter().any(|p| p.ends_with("scenes/scene-1.json")));
}

#[test]
fn the_watcher_ignores_temporary_files() {
    let (_dir, root, _session) = setup();
    let (sender, received) = mpsc::channel();
    let _watcher = fairyflow_project::watcher::watch(&root, move |paths| {
        let _ = sender.send(paths);
    })
    .unwrap();
    std::thread::sleep(Duration::from_millis(100));
    fs::write(root.join("scenes/.scene-1.json.tmp"), "x").unwrap();
    assert!(received.recv_timeout(Duration::from_millis(700)).is_err());
}

#[test]
fn cues_lifetimes_and_tracks_changed_on_disk_are_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(dir.path());
    let id = current_id(&session);
    let text = format!(
        r##"{{
  "schema_version": 9,
  "id": "{id}",
  "segments": [
    {{ "id": "s1", "cue": "reveal" }},
    {{ "id": "s2" }}
  ],
  "elements": [
    {{
      "id": "rect9",
      "kind": "rect",
      "x": 0,
      "y": 0,
      "w": 10,
      "h": 10,
      "fill": "#112233ff",
      "corner_radius": 0,
      "life": {{ "from": "s2" }},
      "tracks": {{
        "opacity": [
          {{ "seg": "s2", "at": 0, "v": 0, "ease": "linear" }},
          {{ "seg": "s2", "at": 300, "v": 1, "ease": "ease_out" }}
        ]
      }}
    }}
  ]
}}
"##
    );
    fs::write(scene_file(dir.path()), text).unwrap();
    session.files_changed(&[scene_file(dir.path())]);
    let scene = session.document().scene(session.current_scene()).unwrap();
    assert_eq!(scene.segments().len(), 2);
    assert_eq!(scene.durations(), vec![0, 300]);
    assert!(session.can_undo());
    session.handle(ClientMessage::Undo);
    let scene = session.document().scene(session.current_scene()).unwrap();
    assert_eq!(scene.segments().len(), 1);
    assert!(scene.elements().is_empty());
}
