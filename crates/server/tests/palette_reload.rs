//! Color constants in project.toml (feature 015, US3; feature 028): values followed by
//! elements, removal converts every use to the last value in one undoable reload (R-10).

mod support;

use fairyflow_core::track::{Ease, Key, Property, Value};
use fairyflow_core::{
    ColorRef, Coord, Element, ElementId, ElementKind, Op, Placement, Rect, SegmentId, Stroke, Text,
    TextStyle,
};
use fairyflow_server::protocol::{ClientMessage, NoticeLevel, ServerMessage};
use fairyflow_server::session::Session;
use std::fs;
use std::path::PathBuf;
use support::*;

fn named(name: &str) -> ColorRef {
    ColorRef::Named(name.to_string())
}

/// Rewrites the manifest's `[constants]`, written after everything else.
fn set_manifest_colors(root: &std::path::Path, session: &mut Session, colors: &str) -> PathBuf {
    let manifest = root.join("project.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    let base = text
        .split("\n[constants]\n")
        .next()
        .unwrap()
        .trim_end()
        .to_string();
    fs::write(&manifest, format!("{base}\n\n[constants]\n{colors}\n")).unwrap();
    session.files_changed(std::slice::from_ref(&manifest));
    manifest
}

/// The first color constant.
fn first_color(session: &Session) -> (String, fairyflow_core::Color) {
    let (name, color) = session
        .document()
        .settings()
        .color_constants()
        .next()
        .expect("a color constant");
    (name.to_string(), color)
}

/// A rect, a text and a background all using `accent`, as fill, stroke, keyframe, color and span.
fn use_accent_everywhere(session: &mut Session) {
    let scene = session.current_scene().clone();
    let at = Placement::at(Coord::from_pixels(10), Coord::from_pixels(10));
    let rect = Element::new(
        ElementId::new("rect", 1),
        at.clone(),
        ElementKind::Rect(Rect::new(
            (Coord::from_pixels(50), Coord::from_pixels(50)),
            named("accent"),
            Some(Stroke::solid(named("accent"), Coord::from_pixels(2))),
            Coord::ZERO,
        )),
    );
    let text = Element::new(
        ElementId::new("text", 1),
        at,
        ElementKind::Text(Text::new(
            "a <text color='accent'>b</text>",
            TextStyle {
                color: named("accent"),
                ..TextStyle::default()
            },
        )),
    );
    let ops = vec![
        Op::InsertElement {
            scene: scene.clone(),
            parent: None,
            index: 0,
            element: rect,
        },
        Op::InsertElement {
            scene: scene.clone(),
            parent: None,
            index: 1,
            element: text,
        },
        Op::SetTrack {
            scene: scene.clone(),
            id: ElementId::new("rect", 1),
            property: Property::Fill,
            track: vec![Key {
                seg: SegmentId::new(1),
                at: 0,
                v: Value::Color(named("accent")),
                ease: Ease::Linear,
            }],
        },
        Op::SetSceneBackground {
            id: scene,
            background: Some(named("accent")),
        },
    ];
    session.commit_for_tests(ops).unwrap();
}

fn rendered_scene(session: &Session) -> String {
    fairyflow_core::format::write_scene(session.document().scene(session.current_scene()).unwrap())
}

#[test]
fn removing_a_used_color_turns_every_use_into_its_last_value_in_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let mut session = session_at(&root);
    set_manifest_colors(&root, &mut session, "accent = { color = \"orange\" }");
    use_accent_everywhere(&mut session);
    let before = rendered_scene(&session);
    assert!(before.contains("\"accent\""));
    session.take_outbound();

    set_manifest_colors(&root, &mut session, "muted = { color = \"#a8a4c8\" }");
    let after = rendered_scene(&session);
    assert!(!after.contains("accent"), "{after}");
    assert!(
        after.contains("color='#ffa500ff'"),
        "the span is rewritten: {after}"
    );
    assert_eq!(after.matches("#ffa500ff").count(), 6, "{after}");
    let notices: Vec<String> = session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Notice {
                level: NoticeLevel::Info,
                text,
                ..
            } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(
        notices,
        // The background, the rect, its fill keyframes and the text (its color and span).
        ["Removed constant accent: 4 uses now use its last value #ffa500ff."]
    );

    session.handle(ClientMessage::Undo);
    assert_eq!(
        rendered_scene(&session),
        before,
        "undo restores every reference"
    );
    assert_eq!(first_color(&session).0, "accent");
}

#[test]
fn changing_a_value_needs_no_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let mut session = session_at(&root);
    set_manifest_colors(&root, &mut session, "accent = { color = \"orange\" }");
    use_accent_everywhere(&mut session);
    let before = rendered_scene(&session);
    set_manifest_colors(&root, &mut session, "accent = { color = \"#3366ff\" }");
    assert_eq!(rendered_scene(&session), before, "the references stay");
    assert_eq!(
        first_color(&session).1,
        fairyflow_core::Color::parse("#3366ff").unwrap()
    );
}

/// A color that cannot be read is skipped, so its uses keep their last value (FR-017).
#[test]
fn a_typo_in_a_used_color_removes_it_and_keeps_every_look() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let mut session = session_at(&root);
    set_manifest_colors(&root, &mut session, "accent = { color = \"orange\" }");
    use_accent_everywhere(&mut session);
    session.take_outbound();
    set_manifest_colors(&root, &mut session, "accent = { color = \"notacolor\" }");
    assert!(!rendered_scene(&session).contains("accent"));
    let warned = session.take_outbound().into_iter().any(|m| {
        matches!(m, ServerMessage::Notice { level: NoticeLevel::Warning, text, .. }
            if text.contains("constants.accent") && text.contains("not a color"))
    });
    assert!(warned);
}

/// Rewrites the manifest with `tables` after the new project's own (feature 028).
fn set_manifest_tables(root: &std::path::Path, session: &mut Session, base: &str, tables: &str) {
    let manifest = root.join("project.toml");
    fs::write(&manifest, format!("{}\n\n{tables}\n", base.trim_end())).unwrap();
    session.files_changed(std::slice::from_ref(&manifest));
}

fn infos(session: &mut Session) -> Vec<String> {
    session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Notice {
                level: NoticeLevel::Info,
                text,
                ..
            } => Some(text),
            _ => None,
        })
        .collect()
}

/// The stroke of the drawn line: its width and color as shown.
fn line_stroke(session: &Session) -> (f64, String) {
    let scene = session.document().scene(session.current_scene()).unwrap();
    let line = scene.element(&ElementId::new("path", 1)).unwrap();
    let stroke = line.kind().stroke().expect("a stroke");
    let color = session.document().settings().resolve(&stroke.color);
    (stroke.width.to_f64(), color.to_string())
}

const CONSTANTS: &str = "[constants]\naccent = { color = \"orange\" }\nthick = 6";
const CONNECTOR: &str = "[styles.connector]\nstroke_color = \"accent\"\nstroke_width = \"thick\"";

/// A new project whose line `path1` uses the hand-written style `connector`.
fn connected_line(root: &std::path::Path) -> (Session, String) {
    let mut session = session_at(root);
    let base = fs::read_to_string(root.join("project.toml")).unwrap();
    session.handle(ClientMessage::ToolStyle {
        tool: fairyflow_server::protocol::Tool::Line,
        style: Some("connector".to_string()),
    });
    let tables = format!("{CONSTANTS}\n\n{CONNECTOR}");
    set_manifest_tables(root, &mut session, &base, &tables);
    session.handle(ClientMessage::ToolStyle {
        tool: fairyflow_server::protocol::Tool::Line,
        style: Some("connector".to_string()),
    });
    drag(
        &mut session,
        (100.0, 100.0),
        (500.0, 100.0),
        fairyflow_server::protocol::Tool::Line,
    );
    session.take_outbound();
    (session, base)
}

#[test]
fn a_hand_edit_of_a_style_is_one_undoable_change() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let (mut session, base) = connected_line(&root);
    assert_eq!(line_stroke(&session), (6.0, "#ffa500ff".to_string()));
    let wider = format!("{CONSTANTS}\n\n{}", CONNECTOR.replace("\"thick\"", "9"));
    set_manifest_tables(&root, &mut session, &base, &wider);
    assert_eq!(line_stroke(&session).0, 9.0);
    session.handle(ClientMessage::Undo);
    assert_eq!(line_stroke(&session).0, 6.0);
}

#[test]
fn removing_a_used_style_by_hand_keeps_every_look() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let (mut session, base) = connected_line(&root);
    let before = rendered_scene(&session);
    set_manifest_tables(&root, &mut session, &base, CONSTANTS);
    assert_eq!(line_stroke(&session), (6.0, "#ffa500ff".to_string()));
    assert!(!rendered_scene(&session).contains("connector"));
    assert_eq!(
        infos(&mut session),
        ["1 element kept the look of style \"connector\"."]
    );
    // The line's file holds the look, so an editor opened again shows it.
    session.flush().unwrap();
    let reopened = session_at(&root);
    assert_eq!(line_stroke(&reopened), (6.0, "#ffa500ff".to_string()));
    session.handle(ClientMessage::Undo);
    assert_eq!(rendered_scene(&session), before);
    assert!(session.document().settings().style("connector").is_some());
}

/// FR-020: a style that names a constant keeps its last value when the constant goes or
/// changes its type.
#[test]
fn removing_or_retyping_a_constant_freezes_the_styles_that_use_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let (mut session, base) = connected_line(&root);
    let tables = format!("[constants]\nthick = \"six\"\n\n{CONNECTOR}");
    set_manifest_tables(&root, &mut session, &base, &tables);
    assert_eq!(line_stroke(&session), (6.0, "#ffa500ff".to_string()));
    let style = session.document().settings().style("connector").unwrap();
    assert_eq!(
        style.props.stroke_width,
        Some(fairyflow_core::NumberRef::Literal(Coord::from_pixels(6)))
    );
    session.flush().unwrap();
    let written = fs::read_to_string(root.join("project.toml")).unwrap();
    let frozen = "[styles.connector]\nstroke_color = \"#ffa500ff\"\nstroke_width = 6\n";
    assert!(written.contains(frozen), "{written}");
    session.handle(ClientMessage::Undo);
    let style = session.document().settings().style("connector").unwrap();
    assert_eq!(
        style.props.stroke_width,
        Some(fairyflow_core::NumberRef::Named("thick".to_string()))
    );
}
