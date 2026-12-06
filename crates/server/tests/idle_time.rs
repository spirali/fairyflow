//! A segment lengthened past its latest key has an idle tail: it is reported with the segment,
//! and Remove idle time shortens the segment to that key, as one undo step with an echo.

mod support;

use fairyflow_core::{Ease, ElementId, Key, Op, Property, Ratio, Segment, SegmentId, Value};
use fairyflow_server::protocol::{ClientMessage, ConsoleLineKind, SegmentRow, ServerMessage};
use fairyflow_server::session::Session;
use support::{draw, refusals, session_at};

/// Two segments: the first empty but 500 ms long, the second keyed to 300 ms and 800 ms long.
fn lengthened() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(dir.path());
    draw(&mut session, 100.0, 100.0);
    let scene = session.current_scene().clone();
    let first = *session.document().scene(&scene).unwrap().segments()[0].id();
    let second = SegmentId::new(90);
    let key = |at, v| Key {
        seg: second,
        at,
        v: Value::Number(Ratio::from_f64(v).unwrap()),
        ease: Ease::Linear,
    };
    session
        .commit_for_tests(vec![
            Op::InsertSegment {
                scene: scene.clone(),
                index: 1,
                segment: Segment::new(second, None),
            },
            Op::SetTrack {
                scene: scene.clone(),
                id: ElementId::new("rect", 1),
                property: Property::X,
                track: vec![key(0, 0.0), key(300, 100.0)],
            },
            Op::SetSegmentLength {
                scene: scene.clone(),
                id: first,
                min_ms: Some(500),
            },
            Op::SetSegmentLength {
                scene,
                id: second,
                min_ms: Some(800),
            },
        ])
        .unwrap();
    session.take_outbound();
    (dir, session)
}

fn durations(session: &Session) -> Vec<u32> {
    session
        .document()
        .scene(session.current_scene())
        .unwrap()
        .durations()
}

fn published_segments(session: &mut Session) -> Vec<SegmentRow> {
    session.publish_state_for_tests();
    session
        .take_outbound()
        .into_iter()
        .find_map(|m| match m {
            ServerMessage::State { segments, .. } => Some(segments),
            _ => None,
        })
        .expect("a state message")
}

fn echoes(session: &mut Session) -> Vec<String> {
    session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::ConsoleLine {
                kind: ConsoleLineKind::Echo,
                text,
                ..
            } => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn the_idle_tail_starts_at_the_latest_key_or_the_segment_start() {
    let (_dir, mut session) = lengthened();
    let idle: Vec<_> = published_segments(&mut session)
        .iter()
        .map(|s| s.idle_from_ms)
        .collect();
    assert_eq!(idle, [Some(0), Some(300)]);
}

#[test]
fn removing_idle_time_shortens_the_segment_to_its_latest_key() {
    let (_dir, mut session) = lengthened();
    session.handle(ClientMessage::RemoveIdleTime { index: 1 });
    assert_eq!(durations(&session), [500, 300]);
    assert_eq!(
        echoes(&mut session),
        ["scene.remove_time(0.5, at=0.3, segment=2)"]
    );
    session.handle(ClientMessage::RemoveIdleTime { index: 0 });
    assert_eq!(durations(&session), [0, 300]);
    assert_eq!(
        echoes(&mut session),
        ["scene.remove_time(0.5, at=0, segment=1)"]
    );
    let idle: Vec<_> = published_segments(&mut session)
        .iter()
        .map(|s| s.idle_from_ms)
        .collect();
    assert_eq!(idle, [None, None]);
    // One undo step each.
    session.handle(ClientMessage::Undo);
    assert_eq!(durations(&session), [500, 300]);
}

#[test]
fn a_segment_without_idle_time_is_refused() {
    let (_dir, mut session) = lengthened();
    session.handle(ClientMessage::RemoveIdleTime { index: 1 });
    session.take_outbound();
    session.handle(ClientMessage::RemoveIdleTime { index: 1 });
    assert_eq!(refusals(&mut session).len(), 1);
    assert_eq!(durations(&session), [500, 300]);
}

#[test]
fn setting_a_duration_retimes_the_segment_in_one_undo_step() {
    let (_dir, mut session) = lengthened();
    session.handle(ClientMessage::SetSegmentDuration {
        index: 1,
        ms: 1600.0,
    });
    assert_eq!(durations(&session), [500, 1600]);
    assert_eq!(echoes(&mut session), ["scene.segments[1].duration = 1.6"]);
    let keys = |session: &Session| -> Vec<u32> {
        let scene = session.document().scene(session.current_scene()).unwrap();
        scene.elements()[0]
            .track(Property::X)
            .unwrap()
            .iter()
            .map(|k| k.at)
            .collect()
    };
    assert_eq!(keys(&session), [0, 600]);
    session.handle(ClientMessage::Undo);
    assert_eq!(durations(&session), [500, 800]);
    assert_eq!(keys(&session), [0, 300]);
}

#[test]
fn retiming_moves_the_playhead_with_its_segment() {
    let (_dir, mut session) = lengthened();
    session.handle(ClientMessage::Seek {
        segment: SegmentId::new(90).to_string(),
        ms: 400.0,
    });
    session.handle(ClientMessage::SetSegmentDuration {
        index: 1,
        ms: 1600.0,
    });
    assert_eq!(session.playhead_ms(), 800.0);
    session.handle(ClientMessage::Seek {
        segment: SegmentId::new(90).to_string(),
        ms: 1600.0,
    });
    session.handle(ClientMessage::SetSegmentDuration {
        index: 1,
        ms: 1000.0,
    });
    assert_eq!(session.playhead_ms(), 1000.0);
}

#[test]
fn a_refused_or_unchanged_duration_makes_no_undo_step() {
    let (_dir, mut session) = lengthened();
    session.handle(ClientMessage::SetSegmentDuration { index: 1, ms: 0.0 });
    session.handle(ClientMessage::SetSegmentDuration {
        index: 7,
        ms: 500.0,
    });
    let reasons = refusals(&mut session);
    assert_eq!(reasons.len(), 2);
    assert!(reasons[0].contains("at least one frame"), "{reasons:?}");
    assert!(reasons[1].contains("does not exist"), "{reasons:?}");
    session.handle(ClientMessage::SetSegmentDuration {
        index: 1,
        ms: 800.0,
    });
    assert!(echoes(&mut session).is_empty());
    assert_eq!(durations(&session), [500, 800]);
}
