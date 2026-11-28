//! The text and code tools: a pending editor committed once when it closes (research R-04).

mod support;

use fairyflow_core::ElementKind;
use fairyflow_server::protocol::{ClientMessage, ServerMessage, Tool};
use fairyflow_server::session::Session;
use support::*;

fn project() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let session = session_at(&dir.path().join("talk"));
    (dir, session)
}

fn click_with(session: &mut Session, tool: Tool, x: f64, y: f64) {
    down(session, x, y, tool, false);
    session.handle(ClientMessage::PointerUp {
        x,
        y,
        snap: false,
        constrain: false,
        alt: false,
    });
}

fn typed(session: &mut Session, text: &str) {
    session.handle(ClientMessage::EditorUpdate {
        source: text.to_string(),
    });
}

fn echoes(out: &[ServerMessage]) -> Vec<String> {
    out.iter()
        .filter_map(|m| match m {
            ServerMessage::ConsoleLine { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// The overlay's caret in the next frame.
fn caret(session: &mut Session) -> Option<[f64; 3]> {
    session.next_render();
    session.take_outbound().into_iter().find_map(|m| match m {
        ServerMessage::Geometry { overlay, seq, .. } => {
            session.handle(ClientMessage::FrameAck { seq });
            overlay.and_then(|o| o.text_cursor)
        }
        _ => None,
    })
}

#[test]
fn a_click_opens_a_pending_editor_and_changes_nothing() {
    let (_dir, mut s) = project();
    s.take_outbound();
    click_with(&mut s, Tool::Text, 120.0, 80.0);
    let out = s.take_outbound();
    assert!(out.iter().any(|m| matches!(m,
        ServerMessage::EditorOpened { pending: true, kind, source, .. } if kind == "text" && source.is_empty())));
    assert!(element_ids(&s).is_empty());
    assert!(!s.can_undo());
    assert_eq!(caret(&mut s), Some([120.0, 80.0, 48.0]));
}

#[test]
fn typing_previews_and_closing_commits_one_step_with_one_echo() {
    let (_dir, mut s) = project();
    click_with(&mut s, Tool::Text, 120.0, 80.0);
    typed(&mut s, "H");
    typed(&mut s, "Hi");
    assert!(element_ids(&s).is_empty(), "typing only previews");
    assert!(!s.can_undo());
    assert_eq!(
        caret(&mut s),
        None,
        "the caret goes once something is typed"
    );
    s.take_outbound();
    s.handle(ClientMessage::EditorCommit);
    let out = s.take_outbound();
    assert_eq!(element_ids(&s), ["text1"]);
    assert_eq!(echoes(&out), ["Text(\"Hi\", x=120, y=80)"]);
    assert!(out.iter().any(|m| matches!(m,
        ServerMessage::ToolFinished { id, tool: Tool::Text, .. } if id == "text1")));
    assert_eq!(s.selection()[0].to_string(), "text1");
    s.handle(ClientMessage::Undo);
    assert!(element_ids(&s).is_empty(), "one undo removes it");
    assert!(!s.can_undo());
}

#[test]
fn closing_empty_or_after_deleting_everything_leaves_nothing() {
    let (_dir, mut s) = project();
    click_with(&mut s, Tool::Text, 120.0, 80.0);
    s.handle(ClientMessage::EditorCommit);
    click_with(&mut s, Tool::Text, 120.0, 80.0);
    typed(&mut s, "Hi");
    typed(&mut s, "");
    s.handle(ClientMessage::EditorCommit);
    click_with(&mut s, Tool::Code, 120.0, 80.0);
    typed(&mut s, "x");
    s.handle(ClientMessage::EditorCancel);
    assert!(element_ids(&s).is_empty());
    assert!(!s.can_undo());
}

#[test]
fn a_dragged_box_uses_its_top_left() {
    let (_dir, mut s) = project();
    drag(&mut s, (400.0, 300.0), (200.0, 100.0), Tool::Text);
    typed(&mut s, "Box");
    s.handle(ClientMessage::EditorCommit);
    assert_eq!(rect_position(&s, "text1"), (200.0, 100.0));
}

#[test]
fn the_code_tool_makes_code_in_text_language() {
    let (_dir, mut s) = project();
    click_with(&mut s, Tool::Code, 50.0, 60.0);
    assert_eq!(caret(&mut s), Some([50.0, 60.0, 32.0]));
    typed(&mut s, "x = 1");
    s.take_outbound();
    s.handle(ClientMessage::EditorCommit);
    assert_eq!(echoes(&s.take_outbound()), ["Code(\"x = 1\", x=50, y=60)"]);
    let scene = s.document().scene(s.current_scene()).unwrap();
    let ElementKind::Code(code) = scene.elements()[0].kind() else {
        panic!("expected code");
    };
    assert_eq!((code.source(), code.language()), ("x = 1", "text"));
}

#[test]
fn the_text_tool_on_a_text_edits_it() {
    let (_dir, mut s) = project();
    click_with(&mut s, Tool::Text, 120.0, 80.0);
    typed(&mut s, "Title");
    s.handle(ClientMessage::EditorCommit);
    s.take_outbound();
    click_with(&mut s, Tool::Text, 130.0, 95.0);
    let out = s.take_outbound();
    assert!(out.iter().any(|m| matches!(m,
        ServerMessage::EditorOpened { pending: false, id, .. } if id == "text1")));
    assert_eq!(element_ids(&s), ["text1"]);
}

#[test]
fn record_mode_creates_no_keys() {
    let (_dir, mut s) = project();
    s.handle(ClientMessage::SetRecord { on: true });
    click_with(&mut s, Tool::Text, 120.0, 80.0);
    typed(&mut s, "Hi");
    s.handle(ClientMessage::EditorCommit);
    let scene = s.document().scene(s.current_scene()).unwrap();
    assert!(scene.elements()[0].tracks().is_empty());
}

#[test]
fn a_second_click_after_leaving_empty_opens_a_new_pending_editor() {
    let (_dir, mut s) = project();
    click_with(&mut s, Tool::Text, 120.0, 80.0);
    s.handle(ClientMessage::EditorCommit);
    s.take_outbound();
    click_with(&mut s, Tool::Text, 300.0, 300.0);
    let out = s.take_outbound();
    assert!(
        out.iter()
            .any(|m| matches!(m, ServerMessage::EditorOpened { pending: true, .. })),
        "{out:?}"
    );
}
