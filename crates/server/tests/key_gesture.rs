//! Dragging keyframes in the timeline: a live preview, then one undo step with an echo.

mod support;

use fairyflow_core::{Ease, ElementId, Key, Op, Property, Ratio, SegmentId, Value};
use fairyflow_server::protocol::{ClientMessage, ConsoleLineKind, KeyPickRow, ServerMessage};
use fairyflow_server::session::Session;
use support::{draw, session_at};

fn key(segment: &SegmentId, at: u32, value: f64) -> Key {
    Key {
        seg: segment.clone(),
        at,
        v: Value::Number(Ratio::from_f64(value).unwrap()),
        ease: Ease::Linear,
    }
}

/// A rect whose x has keys at 0 and 1 s in the first segment.
fn keyed() -> (tempfile::TempDir, Session, SegmentId) {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(dir.path());
    draw(&mut session, 100.0, 100.0);
    let scene = session.current_scene().clone();
    let segment = session.document().scene(&scene).unwrap().segments()[0]
        .id()
        .clone();
    session
        .commit_for_tests(vec![Op::SetTrack {
            scene,
            id: ElementId::new("rect", 1),
            property: Property::X,
            track: vec![key(&segment, 0, 0.0), key(&segment, 1000, 100.0)],
        }])
        .unwrap();
    session.take_outbound();
    (dir, session, segment)
}

fn pick(segment: &SegmentId, at: u32) -> KeyPickRow {
    KeyPickRow {
        element: "rect1".to_string(),
        property: "x".to_string(),
        segment: segment.to_string(),
        at,
    }
}

fn x_times(session: &Session) -> Vec<u32> {
    let scene = session.document().scene(session.current_scene()).unwrap();
    scene
        .element(&ElementId::new("rect", 1))
        .unwrap()
        .track(Property::X)
        .unwrap()
        .iter()
        .map(|k| k.at)
        .collect()
}

fn echoes(messages: &[ServerMessage]) -> Vec<String> {
    messages
        .iter()
        .filter_map(|m| match m {
            ServerMessage::ConsoleLine {
                kind: ConsoleLineKind::Echo,
                text,
                ..
            } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn track_keys(messages: &[ServerMessage]) -> Option<Vec<u32>> {
    messages.iter().rev().find_map(|m| match m {
        ServerMessage::Tracks { rows } => rows
            .iter()
            .find(|r| r.property == "x")
            .map(|r| r.keys.iter().map(|k| k.at).collect()),
        _ => None,
    })
}

fn drag(session: &mut Session, segment: &SegmentId, by_ms: f64) {
    session.handle(ClientMessage::KeyGestureBegin {
        kind: "shift".to_string(),
        picks: vec![pick(segment, 1000)],
        about_ms: None,
    });
    session.handle(ClientMessage::KeyGestureUpdate {
        by_ms: Some(by_ms),
        factor: None,
    });
}

#[test]
fn a_drag_previews_then_commits_one_undo_step_with_an_echo() {
    let (_dir, mut session, segment) = keyed();
    drag(&mut session, &segment, -500.0);
    let during = session.take_outbound();
    assert_eq!(
        track_keys(&during),
        Some(vec![0, 500]),
        "the tracks show the preview"
    );
    assert_eq!(
        x_times(&session),
        vec![0, 1000],
        "nothing is committed while dragging"
    );

    session.handle(ClientMessage::KeyGestureEnd);
    let after = session.take_outbound();
    assert_eq!(x_times(&session), vec![0, 500]);
    assert_eq!(
        echoes(&after),
        vec!["rect1.shift_keys(-0.5, \"x\", at=1)".to_string()]
    );
    let selection = after.iter().find_map(|m| match m {
        ServerMessage::KeySelection { picks } => Some(picks.clone()),
        _ => None,
    });
    assert_eq!(
        selection,
        Some(vec![pick(&segment, 500)]),
        "the selection follows the key"
    );

    session.handle(ClientMessage::Undo);
    assert_eq!(x_times(&session), vec![0, 1000]);
}

#[test]
fn a_cancelled_drag_changes_nothing() {
    let (_dir, mut session, segment) = keyed();
    drag(&mut session, &segment, 300.0);
    session.handle(ClientMessage::KeyGestureCancel);
    let messages = session.take_outbound();
    assert_eq!(x_times(&session), vec![0, 1000]);
    assert_eq!(track_keys(&messages), Some(vec![0, 1000]));
    assert!(echoes(&messages).is_empty());
}

#[test]
fn starting_a_drag_stops_playback() {
    let (_dir, mut session, segment) = keyed();
    session.handle(ClientMessage::Play);
    assert!(session.is_playing());
    drag(&mut session, &segment, 100.0);
    assert!(!session.is_playing());
}

#[test]
fn an_unknown_pick_is_refused() {
    let (_dir, mut session, segment) = keyed();
    session.handle(ClientMessage::KeyGestureBegin {
        kind: "shift".to_string(),
        picks: vec![pick(&segment, 400)],
        about_ms: None,
    });
    let refusals: Vec<String> = session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Refused { reason, .. } => Some(reason),
            _ => None,
        })
        .collect();
    assert_eq!(
        refusals,
        vec!["no x keyframe at 0.4 s in segment 1".to_string()]
    );
    session.handle(ClientMessage::KeyGestureUpdate {
        by_ms: Some(100.0),
        factor: None,
    });
    session.handle(ClientMessage::KeyGestureEnd);
    assert_eq!(x_times(&session), vec![0, 1000]);
}

#[test]
fn record_mode_does_not_change_a_drag() {
    let (_dir, mut session, segment) = keyed();
    session.handle(ClientMessage::SetRecord { on: true });
    drag(&mut session, &segment, -500.0);
    session.handle(ClientMessage::KeyGestureEnd);
    assert_eq!(x_times(&session), vec![0, 500]);
}

#[test]
fn a_stretch_that_merges_keys_keeps_the_document() {
    let (_dir, mut session, segment) = keyed();
    session.handle(ClientMessage::KeyGestureBegin {
        kind: "stretch".to_string(),
        picks: vec![pick(&segment, 0), pick(&segment, 1000)],
        about_ms: Some(0),
    });
    session.handle(ClientMessage::KeyGestureUpdate {
        by_ms: None,
        factor: Some(1.5),
    });
    session.handle(ClientMessage::KeyGestureEnd);
    let messages = session.take_outbound();
    assert_eq!(x_times(&session), vec![0, 1500]);
    assert_eq!(
        echoes(&messages),
        vec!["rect1.stretch_keys(1.5, about=0)".to_string()]
    );
    session.handle(ClientMessage::KeyGestureBegin {
        kind: "stretch".to_string(),
        picks: vec![pick(&segment, 0), pick(&segment, 1500)],
        about_ms: Some(0),
    });
    session.handle(ClientMessage::KeyGestureUpdate {
        by_ms: None,
        factor: Some(0.001),
    });
    let hints: Vec<Option<String>> = session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::EditHint { text } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(
        hints,
        vec![Some("two x keyframes would fall on one frame".to_string())]
    );
    session.handle(ClientMessage::KeyGestureEnd);
    assert_eq!(x_times(&session), vec![0, 1500]);
}

#[test]
fn a_drag_past_the_start_stops_at_zero_and_replaces_the_key_there() {
    let (_dir, mut session, segment) = keyed();
    drag(&mut session, &segment, -1500.0);
    session.handle(ClientMessage::KeyGestureEnd);
    let messages = session.take_outbound();
    let refused: Vec<_> = messages
        .iter()
        .filter(|m| matches!(m, ServerMessage::Refused { .. }))
        .collect();
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(x_times(&session), vec![0]);
}
