//! Work counts on a 500-element slide (feature 024, SC-002, SC-004, FR-005 to FR-009c). These
//! count scene evaluations and whole-scene copies, so they don't depend on machine speed.
//! Run with `--features test-counters`.
#![cfg(feature = "test-counters")]

mod support;

use fairyflow_core::counters;
use fairyflow_server::protocol::{ClientMessage, EditValue, ServerMessage, Tool};
use fairyflow_server::session::Session;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

fn rect(n: u32, x: f64, y: f64) -> Value {
    json!({ "id": format!("rect{n}"), "name": format!("rect{n}"), "kind": "rect",
            "x": x, "y": y, "w": 80, "h": 40, "fill": "#968ae0ff", "corner_radius": 0 })
}

/// 500 elements: 460 rectangles in a grid, ten groups of three children, and a row of nine.
fn write_project(root: &Path, animated: bool) {
    let mut elements = Vec::new();
    for i in 0..460u32 {
        let (x, y) = (
            40.0 + f64::from(i % 20) * 92.0,
            120.0 + f64::from(i / 20) * 40.0,
        );
        let mut r = rect(i + 1, x, y);
        if animated && i % 10 == 0 {
            r["tracks"] = json!({ "x": [
                { "seg": "s1", "at": 0, "v": x, "ease": "linear" },
                { "seg": "s1", "at": 1000, "v": x + 50.0, "ease": "linear" },
            ]});
        }
        elements.push(r);
    }
    for g in 0..10u32 {
        elements.push(json!({
            "id": format!("group{}", g + 1), "name": format!("group{}", g + 1), "kind": "group",
            "x": 40.0 + f64::from(g) * 180.0, "y": 1050,
            "children": [rect(1001 + g * 3, 0.0, 0.0), rect(1002 + g * 3, 10.0, 0.0),
                         rect(1003 + g * 3, 20.0, 0.0)],
        }));
    }
    elements.push(json!({
        "id": "group11", "name": "group11", "kind": "group", "x": 1700, "y": 20,
        "direction": "row", "gap": 4,
        "children": (0..9).map(|i| rect(2001 + i, 0.0, 0.0)).collect::<Vec<_>>(),
    }));
    fs::create_dir_all(root.join("scenes")).unwrap();
    fs::write(
        root.join("scenes/many.json"),
        serde_json::to_string_pretty(
            &json!({ "schema_version": 9, "id": "many", "name": "many", "elements": elements }),
        )
        .unwrap()
            + "\n",
    )
    .unwrap();
    fs::write(
        root.join("project.toml"),
        "schema_version = 9\nresolution = [1920, 1080]\nscenes = [\"many\"]\n",
    )
    .unwrap();
}

fn session(animated: bool) -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    write_project(dir.path(), animated);
    let mut session = support::session_at(dir.path());
    session.handle(ClientMessage::Viewport {
        width: 1920.0,
        height: 1080.0,
        dpr: 1.0,
    });
    frames(&mut session);
    (dir, session)
}

/// Takes every frame the session asks for and acknowledges it, as the browser does.
fn frames(session: &mut Session) {
    while let Some(job) = session.next_render() {
        session.handle(ClientMessage::FrameAck { seq: job.seq });
    }
}

fn down(x: f64, y: f64, tool: Tool) -> ClientMessage {
    ClientMessage::PointerDown {
        x,
        y,
        tool,
        extend: false,
        snap: false,
        alt: false,
        image: None,
        tool_session: 0,
    }
}

fn moved(x: f64, y: f64) -> ClientMessage {
    ClientMessage::PointerMove {
        x,
        y,
        snap: false,
        constrain: false,
        alt: false,
    }
}

fn up(x: f64, y: f64) -> ClientMessage {
    ClientMessage::PointerUp {
        x,
        y,
        snap: false,
        constrain: false,
        alt: false,
    }
}

/// Evaluations caused by `messages` and the frames they ask for.
fn evaluations(session: &mut Session, messages: Vec<ClientMessage>) -> u64 {
    counters::reset();
    for message in messages {
        session.handle(message);
    }
    frames(session);
    counters::evaluations()
}

#[test]
fn a_click_evaluates_once() {
    let (_dir, mut session) = session(false);
    let n = evaluations(
        &mut session,
        vec![down(80.0, 140.0, Tool::Select), up(80.0, 140.0)],
    );
    assert!(n <= 1, "a click evaluated the scene {n} times");
}

#[test]
fn a_commit_evaluates_once() {
    let (_dir, mut session) = session(false);
    session.handle(down(80.0, 140.0, Tool::Select));
    session.handle(moved(200.0, 300.0));
    frames(&mut session);
    let n = evaluations(&mut session, vec![up(200.0, 300.0)]);
    assert!(n <= 1, "releasing a drag evaluated the scene {n} times");
}

#[test]
fn each_move_of_an_element_drag_evaluates_at_most_once() {
    let (_dir, mut session) = session(false);
    session.handle(down(80.0, 140.0, Tool::Select));
    frames(&mut session);
    for step in 1..=10 {
        let n = evaluations(
            &mut session,
            vec![moved(80.0 + f64::from(step) * 20.0, 300.0)],
        );
        assert!(n <= 1, "move {step} evaluated the scene {n} times");
    }
}

#[test]
fn each_move_of_a_selection_box_evaluates_at_most_once() {
    let (_dir, mut session) = session(false);
    session.handle(down(1905.0, 110.0, Tool::Select));
    frames(&mut session);
    for step in 1..=10 {
        let n = evaluations(
            &mut session,
            vec![moved(
                1900.0 - f64::from(step) * 80.0,
                110.0 + f64::from(step) * 40.0,
            )],
        );
        assert!(n <= 1, "move {step} evaluated the scene {n} times");
    }
}

#[test]
fn each_step_of_a_panel_drag_evaluates_at_most_once() {
    let (_dir, mut session) = session(false);
    session.handle(ClientMessage::Select {
        ids: vec!["rect1".to_string()],
    });
    session.handle(ClientMessage::PanelGestureBegin {
        target: Default::default(),
        targets: vec!["rect1".to_string()],
        member: "x".to_string(),
    });
    frames(&mut session);
    for step in 1..=10 {
        let n = evaluations(
            &mut session,
            vec![ClientMessage::PanelGestureUpdate {
                value: EditValue::Number(40.0 + f64::from(step)),
            }],
        );
        assert!(n <= 1, "step {step} evaluated the scene {n} times");
    }
}

#[test]
fn hovering_with_the_node_tool_does_not_evaluate() {
    let (_dir, mut session) = session(false);
    session.handle(ClientMessage::Select {
        ids: vec!["rect1".to_string()],
    });
    frames(&mut session);
    for step in 1..=5 {
        let n = evaluations(&mut session, vec![moved(500.0 + f64::from(step), 500.0)]);
        assert_eq!(n, 0, "hover {step} evaluated the scene {n} times");
    }
}

#[test]
fn a_reload_during_a_drag_is_not_hidden_by_an_old_result() {
    let (dir, mut session) = session(false);
    session.handle(down(80.0, 140.0, Tool::Select));
    session.handle(moved(100.0, 160.0));
    frames(&mut session);
    // Another program moves rect2.
    let path = dir.path().join("scenes/many.json");
    let mut scene: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    scene["elements"][1]["x"] = json!(900);
    fs::write(&path, serde_json::to_string_pretty(&scene).unwrap() + "\n").unwrap();
    session.files_changed(&[path]);
    session.handle(moved(120.0, 180.0));
    frames(&mut session);
    let resolved = session.resolved_for_tests();
    let id = fairyflow_core::ElementId::parse("rect2").unwrap();
    assert_eq!(resolved.bounds_of(&id).map(|b| b.x), Some(900.0));
}

#[test]
fn playback_copies_no_scene() {
    let (_dir, mut session) = session(true);
    session.handle(ClientMessage::Play);
    frames(&mut session);
    counters::reset();
    let start = std::time::Instant::now();
    let mut ticks = 0;
    while ticks < 5 && start.elapsed() < std::time::Duration::from_secs(2) {
        if let Some(deadline) = session.timeline_deadline() {
            std::thread::sleep(deadline.saturating_duration_since(std::time::Instant::now()));
        }
        session.timeline_tick(std::time::Instant::now());
        frames(&mut session);
        ticks += 1;
    }
    assert_eq!(counters::scene_clones(), 0, "{ticks} frames of playback");
}

#[test]
fn a_selection_change_sends_no_whole_state() {
    let (_dir, mut session) = session(false);
    session.take_outbound();
    session.handle(ClientMessage::Select {
        ids: vec!["rect3".to_string()],
    });
    let states = session
        .take_outbound()
        .into_iter()
        .filter(|m| matches!(m, ServerMessage::State { .. }))
        .count();
    assert_eq!(states, 0, "a selection change sent the whole state");
}
