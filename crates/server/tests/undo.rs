mod support;

use fairyflow_core::Scene;
use fairyflow_server::protocol::{ClientMessage, Tool};
use support::eid;
use support::*;

#[test]
fn a_restored_element_returns_with_its_id_name_and_order() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    draw(&mut session, 100.0, 100.0);
    draw(&mut session, 300.0, 100.0);
    draw(&mut session, 500.0, 100.0);
    session.handle(ClientMessage::RenameElement {
        id: eid("rect2"),
        name: Some("middle".into()),
    });
    let before: Scene = session
        .document()
        .scene(session.current_scene())
        .unwrap()
        .clone();
    session.handle(ClientMessage::Select {
        ids: vec![eid("rect2")],
    });
    session.handle(ClientMessage::DeleteSelection);
    session.handle(ClientMessage::Undo);
    assert_eq!(
        session.document().scene(session.current_scene()).unwrap(),
        &before
    );
}

#[test]
fn undoing_a_drag_takes_one_step_and_redo_restores_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    draw(&mut session, 100.0, 100.0);
    drag(&mut session, (150.0, 150.0), (400.0, 300.0), Tool::Select);
    let moved = rect_position(&session, "rect1");
    session.handle(ClientMessage::Undo);
    assert_eq!(rect_position(&session, "rect1"), (100.0, 100.0));
    session.handle(ClientMessage::Redo);
    assert_eq!(rect_position(&session, "rect1"), moved);
}

#[test]
fn a_new_edit_discards_redo() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    draw(&mut session, 100.0, 100.0);
    draw(&mut session, 300.0, 100.0);
    session.handle(ClientMessage::Undo);
    draw(&mut session, 500.0, 100.0);
    let ids = element_ids(&session);
    session.handle(ClientMessage::Redo);
    assert_eq!(element_ids(&session), ids);
}

#[test]
fn the_selection_is_pruned_of_elements_that_no_longer_exist() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    draw(&mut session, 100.0, 100.0);
    assert_eq!(session.selection().len(), 1);
    session.handle(ClientMessage::Undo);
    assert!(session.selection().is_empty());
}

#[test]
fn undoing_everything_restores_the_files_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let mut session = session_at(&root);
    session.flush().unwrap();
    let before = snapshot(&root);
    draw(&mut session, 100.0, 100.0);
    session.flush().unwrap();
    drag(&mut session, (150.0, 150.0), (400.0, 300.0), Tool::Select);
    session.handle(ClientMessage::DeleteSelection);
    session.flush().unwrap();
    while session.can_undo() {
        session.handle(ClientMessage::Undo);
    }
    session.flush().unwrap();
    assert_eq!(before, snapshot(&root));
}
