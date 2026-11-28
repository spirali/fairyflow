//! New drawings: named, sized, empty images (US3, amended 2026-11-10).

mod support;

use fairyflow_core::Settings;
use fairyflow_core::model::ElementKind;
use fairyflow_server::drawing::{candidate_path, centered, create_file, drawing_size};
use fairyflow_server::protocol::{ClientMessage, ServerMessage};
use fairyflow_server::session::Session;
use std::fs;
use support::*;

fn setup() -> (tempfile::TempDir, std::path::PathBuf, Session) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let mut session = session_at(&root);
    // No program will be found, so nothing starts.
    session.launcher_mut().search_path = Some(dir.path().join("no-programs").into_os_string());
    (dir, root, session)
}

fn new_drawing(session: &mut Session, name: Option<&str>, w: f64, h: f64) -> Vec<ServerMessage> {
    session.take_outbound();
    session.handle(ClientMessage::NewDrawing {
        name: name.map(str::to_string),
        w,
        h,
    });
    session.take_outbound()
}

/// (name, path, x, y, w, h) of each image in the current scene.
fn images(session: &Session) -> Vec<(Option<String>, String, f64, f64, f64, f64)> {
    let scene = session.document().scene(session.current_scene()).unwrap();
    scene
        .elements()
        .iter()
        .filter_map(|e| match (e.kind(), e.placement()) {
            (ElementKind::Image(image), fairyflow_core::Placement::Absolute { x, y }) => Some((
                e.name().map(str::to_string),
                image.path().to_string(),
                x.to_f64(),
                y.to_f64(),
                image.w().unwrap().to_f64(),
                image.h().unwrap().to_f64(),
            )),
            _ => None,
        })
        .collect()
}

fn refusals(sent: &[ServerMessage]) -> Vec<String> {
    sent.iter()
        .filter_map(|m| match m {
            ServerMessage::Refused { request, reason } if request == "new_drawing" => {
                Some(reason.clone())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_named_drawing_is_an_element_and_a_file_of_that_name_centered_on_the_slide() {
    let (_dir, root, mut session) = setup();
    let sent = new_drawing(&mut session, Some("bird"), 400.0, 300.0);
    assert_eq!(
        images(&session),
        vec![(
            Some("bird".to_string()),
            "assets/bird.kra".to_string(),
            760.0,
            390.0,
            400.0,
            300.0
        )]
    );
    let bytes = fs::read(root.join("assets/bird.kra")).unwrap();
    let merged = fairyflow_assets::kra::read_merged_image(&bytes).unwrap();
    assert_eq!(
        merged.dimensions(),
        (800, 600),
        "two pixels per slide unit (FR-015)"
    );
    assert!(sent.iter().any(|m| matches!(m,
        ServerMessage::ConsoleLine { text, .. } if text == r#"Drawing("bird", w=400, h=300)"#)));
}

#[test]
fn a_taken_file_name_gets_a_number_and_nothing_is_overwritten() {
    let (_dir, root, mut session) = setup();
    fs::create_dir_all(root.join("assets")).unwrap();
    fs::write(root.join("assets/bird.kra"), "mine").unwrap();
    new_drawing(&mut session, Some("bird"), 100.0, 100.0);
    assert_eq!(images(&session)[0].1, "assets/bird2.kra");
    assert_eq!(fs::read(root.join("assets/bird.kra")).unwrap(), b"mine");
}

#[test]
fn an_unnamed_drawing_takes_the_lowest_free_number() {
    let (_dir, root, mut session) = setup();
    fs::create_dir_all(root.join("assets")).unwrap();
    fs::write(root.join("assets/drawing1.kra"), "mine").unwrap();
    let sent = new_drawing(&mut session, None, 400.0, 300.0);
    let (name, path, ..) = images(&session).remove(0);
    assert_eq!((name, path.as_str()), (None, "assets/drawing2.kra"));
    assert!(sent.iter().any(|m| matches!(m,
        ServerMessage::ConsoleLine { text, .. } if text == "Drawing(w=400, h=300)")));
}

#[test]
fn a_bad_or_used_name_and_a_bad_size_are_refused_before_any_file_is_written() {
    let (_dir, root, mut session) = setup();
    new_drawing(&mut session, Some("bird"), 100.0, 100.0);
    let used = new_drawing(&mut session, Some("bird"), 100.0, 100.0);
    assert_eq!(
        refusals(&used),
        vec![r#"the name "bird" is already used"#.to_string()]
    );
    let invalid = new_drawing(&mut session, Some("two words"), 100.0, 100.0);
    assert_eq!(
        refusals(&invalid),
        vec![r#""two words" is not a valid name"#.to_string()]
    );
    let reserved = new_drawing(&mut session, Some("fill"), 100.0, 100.0);
    assert_eq!(refusals(&reserved).len(), 1);
    let empty = new_drawing(&mut session, Some("cloud"), 0.0, 100.0);
    assert_eq!(
        refusals(&empty),
        vec!["a drawing's width and height must be above 0".to_string()]
    );
    let files: Vec<_> = fs::read_dir(root.join("assets")).unwrap().collect();
    assert_eq!(files.len(), 1, "only bird.kra was written");
    assert_eq!(images(&session).len(), 1);
}

#[test]
fn sizes_must_be_within_the_readers_limits() {
    assert!(drawing_size(16_384.0, 10.0).is_ok());
    assert!(
        drawing_size(16_385.0, 10.0).is_err(),
        "32768 pixels per side"
    );
    assert!(drawing_size(16_000.0, 16_000.0).is_err(), "2 GB decoded");
    assert_eq!(
        drawing_size(100.3, 0.2).unwrap().pixels,
        (201, 1),
        "rounded up"
    );
    let size = drawing_size(400.0, 300.0).unwrap();
    assert_eq!(centered(&Settings::default(), &size), (760.0, 390.0));
}

#[test]
fn file_names_follow_the_drawing_name() {
    assert_eq!(candidate_path(Some("bird"), 1), "assets/bird.kra");
    assert_eq!(candidate_path(Some("bird"), 2), "assets/bird2.kra");
    assert_eq!(candidate_path(None, 3), "assets/drawing3.kra");
}

#[test]
fn files_made_one_after_another_take_the_next_names_and_leave_no_temporary_file() {
    let (_dir, root, session) = setup();
    let context = session.render_context();
    let size = drawing_size(10.0, 10.0).unwrap();
    assert_eq!(
        create_file(&context, Some("a"), &size).unwrap(),
        "assets/a.kra"
    );
    assert_eq!(
        create_file(&context, Some("a"), &size).unwrap(),
        "assets/a2.kra"
    );
    let hidden: Vec<_> = fs::read_dir(root.join("assets"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with('.'))
        .collect();
    assert!(hidden.is_empty(), "{hidden:?}");
}

#[test]
fn a_new_drawing_is_alive_in_every_segment_and_selected() {
    let (_dir, _root, mut session) = setup();
    session.handle(ClientMessage::AddCue);
    new_drawing(&mut session, Some("bird"), 400.0, 300.0);
    let scene = session.document().scene(session.current_scene()).unwrap();
    let element = scene.elements().last().unwrap();
    assert_eq!(
        element.lifetime(),
        &fairyflow_core::Lifetime::default(),
        "FR-014a"
    );
    assert_eq!(session.selection(), [element.id().clone()]);
}

#[test]
fn undo_removes_the_element_and_keeps_the_file() {
    let (_dir, root, mut session) = setup();
    new_drawing(&mut session, None, 400.0, 300.0);
    session.handle(ClientMessage::Undo);
    assert!(images(&session).is_empty(), "FR-018");
    assert!(root.join("assets/drawing1.kra").is_file());
    new_drawing(&mut session, None, 400.0, 300.0);
    assert_eq!(
        images(&session)[0].1,
        "assets/drawing2.kra",
        "the kept file's number stays taken"
    );
}
