//! Tree swatches (feature 026): each element's colors as drawn at the playhead.

mod support;

use fairyflow_core::{Color, Op};
use fairyflow_server::protocol::{
    ClientMessage, ServerMessage, Swatch, SwatchGradient, SwatchStroke,
};
use fairyflow_server::session::Session;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use support::eid;
use support::*;

type Swatches = BTreeMap<String, Swatch>;

/// A one-second segment in which `rect1`'s fill goes from red to blue.
fn scene() -> (tempfile::TempDir, Session, Swatches) {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(dir.path());
    let mut settings = session.document().settings().clone();
    let accent = Color::from_rgba8(0xff, 0xa5, 0x00, 0xff);
    settings
        .constants
        .push(("accent".into(), fairyflow_core::ConstValue::Color(accent)));
    session
        .commit_for_tests(vec![Op::SetProjectSettings { settings }])
        .unwrap();
    // The scene file below is checked against the colors in project.toml.
    session.flush().unwrap();
    let scene = session.current_scene().to_string();
    let elements = r##"
  { "id": "rect1", "kind": "rect", "x": 0, "y": 0, "w": 10, "h": 10,
    "fill": "#ff0000ff", "corner_radius": 0, "tracks": { "fill": [
      { "seg": "s1", "at": 0, "v": "#ff0000ff", "ease": "linear" },
      { "seg": "s1", "at": 1000, "v": "#0000ffff", "ease": "linear" } ] } },
  { "id": "rect2", "kind": "rect", "x": 0, "y": 0, "w": 10, "h": 10,
    "fill": "#3fa34dff", "stroke_color": "#222222ff", "stroke_width": 2, "corner_radius": 0 },
  { "id": "path1", "kind": "path", "x": 0, "y": 0,
    "shape": { "closed": false, "nodes": [ { "x": 0, "y": 0 }, { "x": 100, "y": 0 } ] },
    "stroke_color": "#ff0000ff", "stroke_width": 3 },
  { "id": "text1", "kind": "text", "x": 0, "y": 0, "markup": "hi", "color": "#33aa5580",
    "font": "DejaVu Sans", "size": 48, "weight": 400, "italic": false },
  { "id": "text2", "kind": "text", "x": 0, "y": 0, "markup": "hi", "color": "accent",
    "font": "DejaVu Sans", "size": 48, "weight": 400, "italic": false },
  { "id": "code1", "kind": "code", "x": 0, "y": 0, "source": "fn main() {}", "language": "rust",
    "theme": "base16-ocean.dark", "color": "#c0c5ceff", "font": "DejaVu Sans", "size": 48, "weight": 400, "italic": false },
  { "id": "ellipse1", "kind": "ellipse", "x": 0, "y": 0, "w": 10, "h": 10,
    "fill": "#00000000", "stroke_color": "#12345600", "stroke_width": 1 },
  { "id": "rect3", "kind": "rect", "x": 0, "y": 0, "w": 10, "h": 10, "corner_radius": 0,
    "fill": { "linear": { "angle": 450, "stops": [[0, "accent"], [1, "#ffffff00"]] } } },
  { "id": "group1", "kind": "group", "x": 0, "y": 0, "w": 10, "h": 10, "children": [] }
"##;
    let text =
        format!(r##"{{ "schema_version": 9, "id": "{scene}", "elements": [ {elements} ] }}"##);
    let path = dir.path().join("scenes/scene-1.json");
    std::fs::write(&path, text).unwrap();
    session.take_outbound();
    session.files_changed(std::slice::from_ref(&path));
    let first = sent(&mut session).pop().expect("swatches after the load");
    (dir, session, first)
}

fn sent(session: &mut Session) -> Vec<Swatches> {
    session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Swatches { swatches } => Some(swatches),
            _ => None,
        })
        .collect()
}

/// Renders the pending frame, if any, as the render worker and the window would.
fn frame(session: &mut Session) {
    if let Some(job) = session.next_render() {
        session.handle(ClientMessage::FrameAck { seq: job.seq });
    }
}

fn shape(fill: Option<&str>, stroke: Option<(&str, f64)>) -> Swatch {
    Swatch::Shape {
        fill: fill.map(str::to_string),
        stroke: stroke.map(|(color, width)| SwatchStroke {
            color: color.to_string(),
            width,
            dash: Vec::new(),
        }),
        gradient: None,
    }
}

fn ink(color: &str) -> Swatch {
    Swatch::Ink {
        color: color.to_string(),
    }
}

#[test]
fn each_kind_shows_its_resolved_colors() {
    let (_dir, _session, swatches) = scene();
    assert_eq!(
        swatches["rect2"],
        shape(Some("#3fa34d"), Some(("#222222", 2.0)))
    );
    assert_eq!(swatches["path1"], shape(None, Some(("#ff0000", 3.0))));
    // A color that is not opaque keeps its alpha.
    assert_eq!(swatches["text1"], ink("#33aa5580"));
    // A project color shows as it is drawn, and code shows its base color.
    assert_eq!(swatches["text2"], ink("#ffa500"));
    assert_eq!(swatches["code1"], ink("#c0c5ce"));
    // Fully transparent counts as absent.
    assert_eq!(swatches["ellipse1"], shape(None, None));
    assert!(!swatches.contains_key("group1"));
}

#[test]
fn the_colors_follow_the_playhead() {
    let (_dir, mut s, first) = scene();
    assert_eq!(first["rect1"], shape(Some("#ff0000"), None));
    s.handle(ClientMessage::Seek {
        segment: "s1".into(),
        ms: 1000.0,
    });
    frame(&mut s);
    let moved = sent(&mut s).pop().expect("swatches after the seek");
    assert_eq!(moved["rect1"], shape(Some("#0000ff"), None));
}

#[test]
fn nothing_is_sent_while_playing_or_when_unchanged() {
    let (_dir, mut s, _) = scene();
    frame(&mut s);
    s.handle(ClientMessage::Select {
        ids: vec![eid("rect1")],
    });
    frame(&mut s);
    assert!(sent(&mut s).is_empty(), "nothing changed");

    s.handle(ClientMessage::Play);
    assert!(s.is_playing());
    for step in 1..=3 {
        s.timeline_tick(Instant::now() + Duration::from_millis(100 * step));
        frame(&mut s);
    }
    assert!(s.playhead_ms() > 0.0, "the playhead moved");
    assert!(sent(&mut s).is_empty(), "playing");

    s.handle(ClientMessage::Play);
    assert!(!s.is_playing());
    frame(&mut s);
    assert_eq!(sent(&mut s).len(), 1);
}

#[test]
fn a_swatch_carries_the_dash_pattern_as_drawn() {
    let (_dir, mut s, _) = scene();
    let drawn = |s: &mut Session, lengths: &[f64]| {
        stroked(s, "rect2", 2, |stroke| {
            stroke.dash = lengths
                .iter()
                .map(|l| fairyflow_core::Coord::from_f64(*l).unwrap())
                .collect();
        });
        frame(s);
        let swatches = sent(s).pop().expect("swatches after a dash change");
        let Swatch::Shape {
            stroke: Some(stroke),
            ..
        } = &swatches["rect2"]
        else {
            panic!("a stroked shape");
        };
        stroke.dash.clone()
    };
    assert_eq!(drawn(&mut s, &[12.0, 6.0]), [12.0, 6.0]);
    // Too short to see, so solid.
    assert_eq!(drawn(&mut s, &[0.3, 0.3]), [0.0; 0]);
}

/// A gradient fill shows as drawn: its angle, its stops with constants resolved, and its first
/// stop as the fill (feature 033).
#[test]
fn a_gradient_fill_shows_its_stops() {
    let (_dir, _session, swatches) = scene();
    let Swatch::Shape { fill, gradient, .. } = &swatches["rect3"] else {
        panic!("a shape swatch");
    };
    assert_eq!(fill.as_deref(), Some("#ffa500"));
    assert_eq!(
        gradient.as_ref(),
        Some(&SwatchGradient {
            angle: 90.0,
            stops: vec![(0.0, "#ffa500".into()), (1.0, "#ffffff00".into())],
        })
    );
}
