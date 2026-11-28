//! Play, Next and Present bake the scene's Python functions first and then run none of them
//! (feature 021, US2). Python is stood in for by a counting host.

mod support;

use fairyflow_core::expr::{EvalValue, Problem};
use fairyflow_core::{
    CallSite, Calls, Color, Coord, Ease, Element, ElementId, ElementKind, Expr, Key, Moment, Op,
    Placement, PropKey, Property, Ratio, Reader, Rect, SegmentId, Value,
};
use fairyflow_server::present_protocol::PresentStart;
use fairyflow_server::protocol::{ClientMessage, ConsoleLineKind, ServerMessage};
use fairyflow_server::session::Session;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use support::eid;
use support::*;

/// Gives 42 for every call, counts them, and fails on request.
#[derive(Default)]
struct Counting {
    calls: AtomicUsize,
    fail: AtomicBool,
    generation: AtomicU64,
}

impl Calls for Counting {
    fn call(
        &self,
        _: &CallSite,
        _: &str,
        _: &[EvalValue],
        _: Moment,
        _: &mut dyn Reader,
    ) -> Result<EvalValue, Problem> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.fail.load(Ordering::SeqCst) {
            return Err(Problem::Function("boom".to_string()));
        }
        Ok(EvalValue::Number(42.0))
    }
    fn has(&self, _: &str) -> bool {
        true
    }
    fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }
}

impl Counting {
    fn count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

fn rect(n: u64, name: &str) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::at(Coord::from_pixels(0), Coord::from_pixels(0)),
        ElementKind::Rect(Rect::new(
            (Coord::from_pixels(40), Coord::from_pixels(40)),
            Color::from_rgba8(1, 2, 3, 255),
            None,
            Coord::ZERO,
        )),
    )
    .with_name(name)
}

/// A project with `dot.y` bound to `wave(1)` and a `clock` that animates for one second.
fn setup() -> (tempfile::TempDir, Session, Arc<Counting>) {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    let host = Arc::new(Counting::default());
    session.set_calls(host.clone());
    let scene = session.current_scene().clone();
    let key = |at: u32, v: f64| Key {
        seg: SegmentId::new(1),
        at,
        v: Value::Number(Ratio::from_f64(v).unwrap()),
        ease: Ease::Linear,
    };
    session
        .commit_for_tests(vec![
            Op::InsertElement {
                scene: scene.clone(),
                parent: None,
                index: 0,
                element: rect(1, "dot"),
            },
            Op::InsertElement {
                scene: scene.clone(),
                parent: None,
                index: 1,
                element: rect(2, "clock"),
            },
        ])
        .unwrap();
    session
        .commit_for_tests(vec![
            Op::SetTrack {
                scene: scene.clone(),
                id: ElementId::new("rect", 2),
                property: Property::X,
                track: vec![key(0, 0.0), key(1000, 100.0)],
            },
            Op::SetExpression {
                scene,
                element: ElementId::new("rect", 1),
                key: PropKey::Y,
                expr: Some(Expr::parse("wave(1)", PropKey::Y).unwrap()),
            },
        ])
        .unwrap();
    session.take_outbound();
    (dir, session, host)
}

/// Runs every bake the session asked for, as the editor's threads would.
fn finish_bakes(session: &mut Session) -> usize {
    let jobs = session.take_bake_jobs();
    let count = jobs.len();
    for job in jobs {
        session.bake_finished(job.run());
    }
    count
}

fn stop(session: &mut Session) {
    if session.is_playing() {
        session.handle(ClientMessage::Play);
    }
    assert!(!session.is_playing());
}

#[test]
fn play_bakes_first_and_runs_no_function_while_playing() {
    let (dir, mut session, host) = setup();
    host.calls.store(0, Ordering::SeqCst);
    session.handle(ClientMessage::Play);
    assert!(!session.is_playing(), "playback waits for the bake");
    assert_eq!(host.count(), 0);
    assert_eq!(finish_bakes(&mut session), 1);
    assert!(session.is_playing());
    // One second on the 30 fps grid is 31 moments.
    assert_eq!(host.count(), 31);

    // Everything that evaluates while playing answers from the bake.
    let before = host.count();
    let mut now = Instant::now();
    for _ in 0..5 {
        now += Duration::from_millis(33);
        session.timeline_tick(now);
        if let Some(job) = session.next_render() {
            session.handle(ClientMessage::FrameAck { seq: job.seq });
        }
        session.take_outbound();
    }
    session.handle(ClientMessage::Select {
        ids: vec![eid("rect1")],
    });
    assert!(
        session
            .take_thumbnail_jobs(now + Duration::from_secs(5))
            .is_empty()
    );
    // Rendering the saved project, as the console does, uses no functions either.
    session.flush().unwrap();
    let scene = session.current_scene().to_string();
    fairyflow_server::moments::render_moments(
        &dir.path().join("talk"),
        &scene,
        &[(0, None)],
        160,
        false,
    )
    .unwrap();
    assert!(session.is_playing());
    assert_eq!(host.count(), before, "Python ran during playback");

    // Stopped, the editor calls the functions live again.
    stop(&mut session);
    if let Some(job) = session.next_render() {
        session.handle(ClientMessage::FrameAck { seq: job.seq });
    }
    assert!(host.count() > before, "no live call after stopping");
}

#[test]
fn playing_again_without_changes_does_not_bake_again() {
    let (_dir, mut session, host) = setup();
    session.handle(ClientMessage::Play);
    finish_bakes(&mut session);
    stop(&mut session);
    let calls = host.count();
    session.handle(ClientMessage::Play);
    assert!(session.is_playing(), "a valid bake starts playback at once");
    assert!(session.take_bake_jobs().is_empty());
    assert_eq!(host.count(), calls);
}

#[test]
fn editing_the_scene_or_changing_a_function_bakes_again() {
    let (_dir, mut session, host) = setup();
    session.handle(ClientMessage::Play);
    finish_bakes(&mut session);
    stop(&mut session);

    // A change to the scene.
    let scene = session.current_scene().clone();
    session
        .commit_for_tests(vec![Op::RenameElement {
            scene,
            id: ElementId::new("rect", 2),
            name: Some("ticker".to_string()),
        }])
        .unwrap();
    session.handle(ClientMessage::Play);
    assert!(!session.is_playing());
    assert_eq!(finish_bakes(&mut session), 1);
    stop(&mut session);

    // A change to a function.
    host.generation.fetch_add(1, Ordering::SeqCst);
    session.handle(ClientMessage::Play);
    assert!(!session.is_playing());
    assert_eq!(finish_bakes(&mut session), 1);
    assert!(session.is_playing());
}

#[test]
fn a_bake_with_a_failure_refuses_playback_and_lists_it() {
    let (_dir, mut session, host) = setup();
    host.fail.store(true, Ordering::SeqCst);
    session.take_outbound();
    session.handle(ClientMessage::Play);
    finish_bakes(&mut session);
    assert!(!session.is_playing());
    let messages = session.take_outbound();
    let lines: Vec<&String> = messages
        .iter()
        .filter_map(|m| match m {
            ServerMessage::ConsoleLine {
                kind: ConsoleLineKind::Error,
                text,
                ..
            } => Some(text),
            _ => None,
        })
        .collect();
    assert!(
        lines
            .iter()
            .any(|l| l.contains("segment 1") && l.contains("dot.y") && l.contains("boom")),
        "{lines:?}"
    );
    let problems: Vec<String> = messages
        .iter()
        .filter_map(|m| match m {
            ServerMessage::Problems { items } => Some(items.iter().map(|p| p.text.clone())),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(problems.iter().any(|p| p.contains("boom")), "{problems:?}");
    // Once the function works, Play bakes again and plays.
    host.fail.store(false, Ordering::SeqCst);
    session.handle(ClientMessage::Play);
    assert_eq!(finish_bakes(&mut session), 1);
    assert!(session.is_playing());
}

#[test]
fn present_uses_the_same_bake_and_refuses_the_same_way() {
    let (_dir, mut session, host) = setup();
    session.handle(ClientMessage::Present {
        from: PresentStart::Beginning,
    });
    assert!(
        session.present().moment().is_none(),
        "Present waits for the bake"
    );
    assert_eq!(finish_bakes(&mut session), 1);
    assert!(session.present().moment().is_some());

    // The editor's Play now finds the bake the presentation made.
    session.handle(ClientMessage::Play);
    assert!(session.is_playing());
    assert!(session.take_bake_jobs().is_empty());
    stop(&mut session);

    // A failing function: no presentation.
    let (_dir2, mut other, host2) = setup();
    host2.fail.store(true, Ordering::SeqCst);
    other.handle(ClientMessage::Present {
        from: PresentStart::Beginning,
    });
    finish_bakes(&mut other);
    assert!(other.present().moment().is_none());
    let _ = host;
}

#[test]
fn a_scene_without_functions_starts_playing_with_no_bake() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    session.set_calls(Arc::new(Counting::default()));
    let scene = session.current_scene().clone();
    session
        .commit_for_tests(vec![Op::InsertElement {
            scene,
            parent: None,
            index: 0,
            element: rect(1, "dot"),
        }])
        .unwrap();
    session.handle(ClientMessage::Next);
    assert!(session.take_bake_jobs().is_empty());
}
