//! Project colors in project.toml (feature 015, US3): values followed by elements, removal
//! converts every use to the last value in one undoable reload (R-10).

mod support;

use ff2_core::track::{Ease, Key, Property, Value};
use ff2_core::{
    ColorRef, Coord, Element, ElementId, ElementKind, Op, Placement, Rect, SegmentId, Stroke, Text,
    TextStyle,
};
use ff2_server::protocol::{ClientMessage, NoticeLevel, ServerMessage};
use ff2_server::session::Session;
use std::fs;
use std::path::PathBuf;
use support::*;

fn named(name: &str) -> ColorRef {
    ColorRef::Named(name.to_string())
}

fn set_manifest_colors(root: &std::path::Path, session: &mut Session, colors: &str) -> PathBuf {
    let manifest = root.join("project.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    let base = text
        .split("\n[colors]")
        .next()
        .unwrap()
        .trim_end()
        .to_string();
    fs::write(&manifest, format!("{base}\n\n[colors]\n{colors}\n")).unwrap();
    session.files_changed(std::slice::from_ref(&manifest));
    manifest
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
            Some(Stroke {
                color: named("accent"),
                width: Coord::from_pixels(2),
            }),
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
                ..TextStyle::builtin_text()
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
    ff2_core::format::write_scene(session.document().scene(session.current_scene()).unwrap())
}

#[test]
fn removing_a_used_color_turns_every_use_into_its_last_value_in_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let mut session = session_at(&root);
    set_manifest_colors(&root, &mut session, "accent = \"orange\"");
    use_accent_everywhere(&mut session);
    let before = rendered_scene(&session);
    assert!(before.contains("\"accent\""));
    session.take_outbound();

    set_manifest_colors(&root, &mut session, "muted = \"#a8a4c8\"");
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
        ["Removed color accent: 4 uses now use its last value #ffa500ff."]
    );

    session.handle(ClientMessage::Undo);
    assert_eq!(
        rendered_scene(&session),
        before,
        "undo restores every reference"
    );
    assert_eq!(session.document().settings().colors[0].0, "accent");
}

#[test]
fn changing_a_value_needs_no_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let mut session = session_at(&root);
    set_manifest_colors(&root, &mut session, "accent = \"orange\"");
    use_accent_everywhere(&mut session);
    let before = rendered_scene(&session);
    set_manifest_colors(&root, &mut session, "accent = \"#3366ff\"");
    assert_eq!(rendered_scene(&session), before, "the references stay");
    assert_eq!(
        session.document().settings().colors[0].1,
        ff2_core::Color::parse("#3366ff").unwrap()
    );
}

#[test]
fn a_typo_in_a_used_color_keeps_its_previous_value() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let mut session = session_at(&root);
    set_manifest_colors(&root, &mut session, "accent = \"orange\"");
    use_accent_everywhere(&mut session);
    let before = rendered_scene(&session);
    session.take_outbound();
    set_manifest_colors(&root, &mut session, "accent = \"notacolor\"");
    assert_eq!(rendered_scene(&session), before, "no conversion");
    assert_eq!(
        session.document().settings().colors[0].1,
        ff2_core::Color::parse("orange").unwrap()
    );
    let warned = session.take_outbound().into_iter().any(|m| {
        matches!(m, ServerMessage::Notice { level: NoticeLevel::Warning, text, .. }
            if text.contains("colors.accent") && text.contains("previous value"))
    });
    assert!(warned);
}
