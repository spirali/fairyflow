//! Expressions in the editor: the panel shows them, fields are checked as they are typed, and
//! the canvas draws what the selection reads (feature 017, US1).

mod support;

use ff2_server::protocol::{ClientMessage, PanelView, ServerMessage};
use ff2_server::session::Session;
use std::fs;
use support::*;

const RECT: &str =
    r##""kind": "rect", "w": 100, "h": 40, "fill": "#112233ff", "corner_radius": 0"##;

/// A project with `title` at the top and `label` bound to it, opened in a new session.
fn project() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let id = session_at(&root).current_scene().to_string();
    let scene = format!(
        r#"{{ "schema_version": 7, "id": "{id}", "elements": [
            {{ "id": "rect1", "name": "title", "x": 100, "y": 100, {RECT} }},
            {{ "id": "rect2", "name": "label", "x": 100, "y": 0, {RECT},
               "exprs": {{ "y": {{ "=": "title.y + 50", "fallback": 150 }} }} }},
            {{ "id": "rect3", "name": "broken", "x": 100, "y": 0, {RECT},
               "exprs": {{ "y": {{ "=": "nosuch.y", "fallback": 7 }} }} }}
        ] }}"#
    );
    fs::write(root.join("scenes/scene-1.json"), scene).unwrap();
    let session = session_at(&root);
    (dir, session)
}

fn view_of(session: &mut Session, id: &str) -> PanelView {
    session.handle(ClientMessage::Select { ids: Vec::new() });
    session.take_outbound();
    session.handle(ClientMessage::Select {
        ids: vec![id.to_string()],
    });
    session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Properties { view } => Some(*view),
            _ => None,
        })
        .last()
        .expect("a properties message")
}

#[test]
fn a_bound_row_shows_its_expression_and_a_failing_one_says_why() {
    let (_dir, mut session) = project();
    let view = view_of(&mut session, "rect2");
    let rows = &view.single.unwrap().rows;
    let y = rows.iter().find(|r| r.member == "y").unwrap();
    let binding = y.binding.as_ref().expect("y is bound");
    assert_eq!(
        (binding.key.as_str(), binding.text.as_str()),
        ("y", "title.y + 50")
    );
    assert_eq!(binding.error, None);
    assert!(
        rows.iter()
            .find(|r| r.member == "x")
            .unwrap()
            .binding
            .is_none()
    );

    let view = view_of(&mut session, "rect3");
    let y = view
        .single
        .unwrap()
        .rows
        .into_iter()
        .find(|r| r.member == "y")
        .unwrap();
    let error = y.binding.unwrap().error.expect("the name does not resolve");
    assert!(error.contains("nosuch"), "{error}");
}

fn check(session: &mut Session, id: &str, key: &str, text: &str) -> Option<(u32, u32, bool)> {
    session.take_outbound();
    session.handle(ClientMessage::CheckExpression {
        request: 5,
        id: id.to_string(),
        key: key.to_string(),
        text: text.to_string(),
    });
    session
        .take_outbound()
        .into_iter()
        .find_map(|m| match m {
            ServerMessage::ExpressionChecked { request: 5, error } => {
                Some(error.map(|e| (e.start, e.end, e.unknown_name)))
            }
            _ => None,
        })
        .expect("an answer")
}

#[test]
fn typed_expressions_are_checked_with_positions() {
    let (_dir, mut session) = project();
    assert_eq!(check(&mut session, "rect2", "y", "title.y + 50"), None);
    assert_eq!(
        check(&mut session, "rect2", "y", "title.y +"),
        Some((9, 9, false))
    );
    assert_eq!(
        check(&mut session, "rect2", "y", "nosuch.y"),
        Some((0, 6, true))
    );
    let (_, _, unknown) = check(&mut session, "rect2", "y", "title.center").unwrap();
    assert!(!unknown, "a type problem is not an unknown name");
}

#[test]
fn the_overlay_draws_what_the_selection_reads_and_what_reads_it() {
    let (_dir, mut session) = project();
    for (selected, other, follower) in [("rect2", "rect1", false), ("rect1", "rect2", true)] {
        session.handle(ClientMessage::Select {
            ids: vec![selected.to_string()],
        });
        while let Some(job) = session.next_render() {
            session.handle(ClientMessage::FrameAck { seq: job.seq });
        }
        let overlay = session
            .take_outbound()
            .into_iter()
            .rev()
            .find_map(|m| match m {
                ServerMessage::Geometry { overlay, .. } => overlay,
                _ => None,
            })
            .expect("an overlay");
        let line = overlay
            .relations
            .iter()
            .find(|r| r.target.as_ref().is_some_and(|t| t.id == other) || r.id == other)
            .unwrap_or_else(|| panic!("a line for {selected}: {:?}", overlay.relations));
        assert_eq!(line.follower, follower);
        assert!(line.label.contains("title.y + 50"), "{}", line.label);
    }
}
