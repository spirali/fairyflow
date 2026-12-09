//! The slide camera in the editor (feature 036): slide selection, the panel's Camera tab and the
//! camera's keys in the timeline.

mod support;

use fairyflow_core::track::{Key, Property, Value};
use fairyflow_core::{Ease, ElementId, IdAllocator, Op, Ratio, SceneCamera, SegmentId};
use fairyflow_server::console::{
    CommandRequest, CommandResult, CommandStatus, ConsoleJob, ConsoleReply,
};
use fairyflow_server::protocol::{
    Change, ClientMessage, ConsoleLineKind, EditValue, KeyPickRow, PanelTab, PanelView, RowValue,
    ServerMessage,
};
use fairyflow_server::session::Session;
use support::*;

fn setup() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    session.take_console_jobs();
    session.console_reply(ConsoleReply::Trust(
        fairyflow_server::console::TrustStatus::NoCode { known: false },
    ));
    (dir, session)
}

fn ok_result() -> CommandResult {
    CommandResult {
        status: CommandStatus::Ok,
        output: String::new(),
        error: None,
        ops: Vec::new(),
        allocator: IdAllocator::default(),
        request: CommandRequest::None,
        summary: None,
        side_effects: Vec::new(),
        copy_history: Vec::new(),
        selection: None,
        playhead: None,
        open_files: Vec::new(),
        created_files: Vec::new(),
        clipboard: None,
        force: false,
        regenerate: Vec::new(),
        locations: Vec::new(),
        code_load: None,
    }
}

fn last_panel(messages: Vec<ServerMessage>) -> Option<PanelView> {
    messages
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Properties { view } => Some(*view),
            _ => None,
        })
        .next_back()
}

fn zoom_key(segment: &SegmentId, at: u32, zoom: f64) -> Key {
    Key {
        seg: *segment,
        at,
        v: Value::Number(Ratio::from_f64(zoom).unwrap()),
        ease: Ease::Linear,
    }
}

/// Gives the current scene a camera zooming from 1× to 2× over the first second.
fn keyed_camera(session: &mut Session) -> SegmentId {
    let scene = session.current_scene().clone();
    let segment = *session.document().scene(&scene).unwrap().segments()[0].id();
    let mut camera = SceneCamera::default();
    camera.tracks.insert(
        Property::Zoom,
        vec![zoom_key(&segment, 0, 1.0), zoom_key(&segment, 1000, 2.0)],
    );
    session
        .commit_for_tests(vec![Op::SetSceneCamera { scene, camera }])
        .unwrap();
    session.take_outbound();
    segment
}

#[test]
fn selecting_the_slide_clears_the_elements_and_shows_its_tabs() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    s.take_outbound();
    s.handle(ClientMessage::SelectSlide);
    let out = s.take_outbound();
    assert!(s.selection().is_empty());
    assert!(out.iter().any(|m| matches!(
        m,
        ServerMessage::Selection { slide_selected: true, selection } if selection.is_empty()
    )));
    let slide = last_panel(out).unwrap().slide.expect("the slide view");
    assert_eq!(slide.tabs, [PanelTab::Camera, PanelTab::Variables]);
    let members: Vec<_> = slide.rows.iter().map(|r| r.member.as_str()).collect();
    assert_eq!(members, ["zoom", "focus"]);
    assert_eq!(slide.rows[0].value, RowValue::Number { value: 1.0 });
    assert_eq!(
        slide.rows[1].value,
        RowValue::Pair {
            value: [960.0, 540.0]
        }
    );
    assert!(slide.rows.iter().all(|r| r.tab == PanelTab::Camera));
}

#[test]
fn nothing_selected_shows_no_slide_view() {
    let (_dir, mut s) = setup();
    s.handle(ClientMessage::Select { ids: Vec::new() });
    let panel = last_panel(s.take_outbound());
    assert!(panel.is_none_or(|p| p.slide.is_none()));
}

#[test]
fn an_element_selection_or_escape_clears_the_slide() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    s.handle(ClientMessage::SelectSlide);
    s.take_outbound();
    s.handle(ClientMessage::Select {
        ids: vec![eid("rect1")],
    });
    let out = s.take_outbound();
    assert!(out.iter().any(|m| matches!(
        m,
        ServerMessage::Selection {
            slide_selected: false,
            ..
        }
    )));
    assert!(last_panel(out).unwrap().slide.is_none());

    s.handle(ClientMessage::SelectSlide);
    s.take_outbound();
    // Esc on the canvas selects nothing.
    s.handle(ClientMessage::Select { ids: Vec::new() });
    let out = s.take_outbound();
    assert!(out.iter().any(|m| matches!(
        m,
        ServerMessage::Selection {
            slide_selected: false,
            ..
        }
    )));
}

#[test]
fn camera_edits_are_console_commands_on_the_scene() {
    let (_dir, mut s) = setup();
    s.handle(ClientMessage::SelectSlide);
    s.take_outbound();
    fn run(s: &mut Session, change: Change) -> String {
        s.handle(ClientMessage::PanelEdit {
            request: 3,
            targets: vec!["scene".to_string()],
            target: Default::default(),
            change,
        });
        match s.take_console_jobs().as_slice() {
            [ConsoleJob::Run { text, .. }] => text.clone(),
            other => panic!("expected one command, got {} jobs", other.len()),
        }
    }
    let set = |member: &str, value| Change::Set {
        member: member.to_string(),
        value,
    };
    assert_eq!(
        run(&mut s, set("zoom", EditValue::Number(2.0))),
        "scene.zoom = 2"
    );
    // The panel runs one command at a time.
    s.console_reply(ConsoleReply::Result(Box::new(ok_result())));
    assert_eq!(
        run(&mut s, set("focus", EditValue::Pair([1200.0, 300.0]))),
        "scene.focus = (1200, 300)"
    );
}

#[test]
fn a_camera_member_other_than_zoom_or_focus_is_refused() {
    let (_dir, mut s) = setup();
    s.handle(ClientMessage::PanelEdit {
        request: 4,
        targets: vec!["scene".to_string()],
        target: Default::default(),
        change: Change::Set {
            member: "x".to_string(),
            value: EditValue::Number(1.0),
        },
    });
    assert!(s.take_console_jobs().is_empty());
    assert!(s.take_outbound().iter().any(|m| matches!(
        m,
        ServerMessage::PropertyError { text, .. } if text.contains("scene has no member")
    )));
}

fn pick(segment: &SegmentId, at: u32) -> KeyPickRow {
    KeyPickRow {
        element: ElementId::slide_owner(),
        property: "zoom".to_string(),
        segment: segment.to_string(),
        at,
    }
}

#[test]
fn the_cameras_keys_are_timeline_rows_and_can_be_dragged() {
    let (_dir, mut s) = setup();
    let segment = keyed_camera(&mut s);
    s.handle(ClientMessage::Select { ids: Vec::new() });
    let rows = s
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Tracks { rows } => Some(rows),
            _ => None,
        })
        .next_back()
        .unwrap();
    let zoom = rows
        .iter()
        .find(|r| r.property == "zoom")
        .expect("a zoom row");
    assert_eq!(zoom.element, "slide0");
    assert_eq!(
        zoom.keys.iter().map(|k| k.at).collect::<Vec<_>>(),
        [0, 1000]
    );

    s.handle(ClientMessage::KeyGestureBegin {
        kind: "shift".to_string(),
        picks: vec![pick(&segment, 1000)],
        about_ms: None,
    });
    s.handle(ClientMessage::KeyGestureUpdate {
        by_ms: Some(-500.0),
        factor: None,
    });
    s.handle(ClientMessage::KeyGestureEnd);
    let out = s.take_outbound();
    let scene = s.document().scene(s.current_scene()).unwrap();
    let times: Vec<u32> = scene.camera().tracks[&Property::Zoom]
        .iter()
        .map(|k| k.at)
        .collect();
    assert_eq!(times, [0, 500]);
    let echoes: Vec<_> = out
        .iter()
        .filter_map(|m| match m {
            ServerMessage::ConsoleLine {
                kind: ConsoleLineKind::Echo,
                text,
                ..
            } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(echoes, ["scene.shift_keys(-0.5, \"zoom\", at=1)"]);

    s.handle(ClientMessage::Undo);
    let scene = s.document().scene(s.current_scene()).unwrap();
    let times: Vec<u32> = scene.camera().tracks[&Property::Zoom]
        .iter()
        .map(|k| k.at)
        .collect();
    assert_eq!(times, [0, 1000], "one undo step");
}
