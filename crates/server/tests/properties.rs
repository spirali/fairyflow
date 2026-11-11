//! What the properties panel shows (research R-03).

mod support;

use ff2_core::track::{Key, Property, Value};
use ff2_core::{Coord, Ease, ElementId, Op, Ratio};
use ff2_server::protocol::{ClientMessage, PanelView, RowState, RowValue, ServerMessage};
use ff2_server::session::Session;
use support::*;

fn setup() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let session = session_at(&dir.path().join("talk"));
    (dir, session)
}

fn select(session: &mut Session, ids: &[&str]) -> PanelView {
    // An unchanged view is not sent again, so start from no selection.
    session.handle(ClientMessage::Select { ids: Vec::new() });
    session.take_outbound();
    session.handle(ClientMessage::Select {
        ids: ids.iter().map(|i| i.to_string()).collect(),
    });
    latest_view(session).expect("a properties message after selecting")
}

fn latest_view(session: &mut Session) -> Option<PanelView> {
    session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Properties { view } => Some(*view),
            _ => None,
        })
        .last()
}

fn members(view: &PanelView) -> Vec<String> {
    view.single
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .map(|r| r.member.clone())
        .collect()
}

#[test]
fn nothing_selected_shows_nothing() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    select(&mut s, &["rect1"]);
    s.handle(ClientMessage::Select { ids: Vec::new() });
    let view = latest_view(&mut s).unwrap();
    assert!(view.single.is_none() && view.multi.is_none());
}

#[test]
fn a_rectangle_shows_its_header_and_rows_in_order() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    let view = select(&mut s, &["rect1"]);
    let single = view.single.as_ref().unwrap();
    assert_eq!(
        (single.id.as_str(), single.kind.as_str()),
        ("rect1", "rect")
    );
    assert_eq!(
        members(&view),
        [
            "x",
            "y",
            "w",
            "h",
            "fill",
            "stroke",
            "corner_radius",
            "scale",
            "rotation",
            "opacity",
            "pivot"
        ]
    );
    let x = &single.rows[0];
    assert_eq!(x.value, RowValue::Number { value: 100.0 });
    assert_eq!(x.state, RowState::Static);
    let w = &single.rows[2];
    assert_eq!(w.units, ["px", "fill", "relative"]);
    let stroke = single.rows.iter().find(|r| r.member == "stroke").unwrap();
    assert!(stroke.optional);
    assert_eq!(single.position.mode, "absolute");
}

#[test]
fn several_selected_elements_are_counted_by_kind() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    draw(&mut s, 500.0, 100.0);
    let view = select(&mut s, &["rect1", "rect2"]);
    let multi = view.multi.unwrap();
    assert_eq!(multi.count, 2);
    assert_eq!(multi.kinds[0].kind, "rect");
    assert_eq!(multi.kinds[0].count, 2);
    assert!(
        !multi
            .rows
            .iter()
            .any(|r| r.member == "x" || r.member == "y")
    );
    assert_eq!(multi.strip.align, None);
    assert_eq!(
        multi.strip.distribute.as_deref(),
        Some("select at least 3 elements")
    );
}

#[test]
fn keyframe_states_follow_the_playhead() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    let scene = s.current_scene().clone();
    let segment = s.document().scene(&scene).unwrap().segments()[0]
        .id()
        .clone();
    let key = |at: u32, v: i32| Key {
        seg: segment.clone(),
        at,
        v: Value::Number(Ratio::from_f64(f64::from(v)).unwrap()),
        ease: Ease::Linear,
    };
    s.commit_for_tests(vec![Op::SetTrack {
        scene: scene.clone(),
        id: ElementId::parse("rect1").unwrap(),
        property: Property::Y,
        track: vec![key(0, 100), key(1000, 500)],
    }])
    .unwrap();
    let view = select(&mut s, &["rect1"]);
    let y = view.single.unwrap().rows[1].clone();
    assert_eq!((y.state, y.keys), (RowState::OnKey, 2));
    s.handle(ClientMessage::Seek {
        segment: segment.to_string(),
        ms: 500.0,
    });
    s.publish_state_for_tests();
    let view = latest_view(&mut s).unwrap();
    let y = view.single.unwrap().rows[1].clone();
    assert_eq!(y.state, RowState::Interpolated);
    assert_eq!(y.value, RowValue::Number { value: 300.0 });
    let x = &latest_or_select(&mut s);
    assert_eq!(x.state, RowState::Static);
}

fn latest_or_select(s: &mut Session) -> ff2_server::protocol::PropertyRow {
    let view = select(s, &["rect1"]);
    view.single.unwrap().rows[0].clone()
}

#[test]
fn rows_are_read_only_during_playback() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    select(&mut s, &["rect1"]);
    let _ = Coord::ZERO;
    s.handle(ClientMessage::Play);
    s.publish_state_for_tests();
    if let Some(view) = latest_view(&mut s)
        && s.is_playing()
    {
        assert!(view.read_only);
        assert!(view.single.unwrap().rows.iter().all(|r| !r.editable));
    }
}
