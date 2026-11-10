//! Next, Back and Back again, in every position, on an injected clock.

mod support;

use ff2_core::{
    Color, Coord, Ease, Element, ElementId, ElementKind, Key, Placement, Property, Ratio, Rect,
    Scene, SceneId, Segment, SegmentId, Value,
};
use ff2_server::playback::{BACK_AGAIN, Tick, Timeline};
use std::time::{Duration, Instant};

/// Three segments of 1 s, an empty one, then 1 s.
fn scene() -> Scene {
    let key = |segment, at, value: f64| Key {
        seg: SegmentId::new(segment),
        at,
        v: Value::Number(Ratio::from_f64(value).unwrap()),
        ease: Ease::Linear,
    };
    let keys = vec![
        key(1, 1000, 1.0),
        key(2, 1000, 2.0),
        key(3, 1000, 3.0),
        key(5, 1000, 5.0),
    ];
    let element = Element::new(
        ElementId::new("rect", 1),
        Placement::origin(),
        ElementKind::Rect(Rect::new(
            (Coord::from_pixels(10), Coord::from_pixels(10)),
            Color::from_rgba8(0, 0, 0, 255),
            None,
            Coord::ZERO,
        )),
    )
    .with_track(Property::X, keys);
    Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), vec![element]).with_segments(
        (1..=5)
            .map(|n| Segment::new(SegmentId::new(n), (n < 5).then(|| format!("c{n}"))))
            .collect(),
    )
}

struct Clock {
    scene: Scene,
    timeline: Timeline,
    now: Instant,
}

impl Clock {
    fn at(index: usize, ms: f64) -> Clock {
        let scene = scene();
        let mut timeline = Timeline::at_start(&scene);
        timeline.seek(&scene, index, ms);
        Clock {
            scene,
            timeline,
            now: Instant::now(),
        }
    }

    fn position(&self) -> (usize, f64) {
        (self.timeline.index(), self.timeline.ms())
    }

    fn advance(&mut self, ms: u64) -> Tick {
        self.now += Duration::from_millis(ms);
        self.timeline.tick(&self.scene, self.now)
    }

    fn next(&mut self) {
        self.timeline.next(&self.scene, self.now);
    }

    fn back(&mut self) {
        self.timeline.back(&self.scene, self.now);
    }

    fn play(&mut self) {
        self.timeline.play(&self.scene, self.now);
    }
}

#[test]
fn play_runs_the_segment_and_stops_at_its_end() {
    let mut clock = Clock::at(0, 0.0);
    clock.play();
    assert_eq!(clock.advance(400), Tick::Moved);
    assert_eq!(clock.position(), (0, 400.0));
    assert_eq!(clock.advance(700), Tick::Finished);
    assert_eq!(clock.position(), (0, 1000.0));
    assert!(!clock.timeline.is_playing());
}

#[test]
fn play_at_the_end_restarts_from_the_start() {
    let mut clock = Clock::at(0, 1000.0);
    clock.play();
    assert_eq!(clock.position(), (0, 0.0));
    assert!(clock.timeline.is_playing());
}

#[test]
fn play_while_playing_stops() {
    let mut clock = Clock::at(0, 0.0);
    clock.play();
    clock.advance(100);
    clock.play();
    assert!(!clock.timeline.is_playing());
    assert_eq!(clock.position(), (0, 100.0));
}

#[test]
fn next_inside_a_segment_plays_to_its_end() {
    let mut clock = Clock::at(1, 400.0);
    clock.next();
    assert_eq!(clock.advance(600), Tick::Finished);
    assert_eq!(clock.position(), (1, 1000.0));
}

#[test]
fn next_at_a_cue_plays_the_following_segment() {
    let mut clock = Clock::at(0, 1000.0);
    clock.next();
    assert_eq!(clock.position(), (1, 0.0));
    assert!(clock.timeline.is_playing());
    clock.advance(1000);
    assert_eq!(clock.position(), (1, 1000.0));
}

#[test]
fn next_into_an_empty_segment_stops_at_its_cue_with_no_motion() {
    let mut clock = Clock::at(2, 1000.0);
    clock.next();
    assert_eq!(clock.position(), (3, 0.0));
    assert!(!clock.timeline.is_playing());
}

#[test]
fn next_at_the_end_of_the_scene_does_nothing() {
    let mut clock = Clock::at(4, 1000.0);
    clock.next();
    assert_eq!(clock.position(), (4, 1000.0));
    assert!(!clock.timeline.is_playing());
}

#[test]
fn back_at_the_start_of_the_scene_does_nothing() {
    let mut clock = Clock::at(0, 0.0);
    clock.back();
    assert_eq!(clock.position(), (0, 0.0));
    assert!(!clock.timeline.is_playing());
}

#[test]
fn back_at_a_cue_plays_its_segment_in_reverse() {
    let mut clock = Clock::at(1, 1000.0);
    clock.back();
    assert!(clock.timeline.is_playing());
    clock.advance(400);
    assert_eq!(clock.position(), (1, 600.0));
    assert_eq!(clock.advance(700), Tick::Finished);
    assert_eq!(clock.position(), (0, 1000.0));
}

#[test]
fn back_in_the_first_segment_ends_at_the_scene_start() {
    let mut clock = Clock::at(0, 1000.0);
    clock.back();
    clock.advance(1100);
    assert_eq!(clock.position(), (0, 0.0));
}

#[test]
fn back_at_time_zero_reverses_the_segment_before() {
    let mut clock = Clock::at(1, 0.0);
    clock.back();
    assert_eq!(clock.position(), (0, 1000.0));
    assert!(clock.timeline.is_playing());
}

#[test]
fn back_again_during_reverse_jumps_to_the_start_of_that_segment() {
    let mut clock = Clock::at(2, 1000.0);
    clock.back();
    clock.advance(300);
    clock.back();
    assert_eq!(clock.position(), (1, 1000.0));
    assert!(!clock.timeline.is_playing());
}

#[test]
fn back_again_right_after_reverse_jumps_with_no_animation() {
    let mut clock = Clock::at(2, 1000.0);
    clock.back();
    clock.advance(1100);
    assert_eq!(clock.position(), (1, 1000.0));
    clock.advance(BACK_AGAIN.as_millis() as u64 / 2);
    clock.back();
    assert_eq!(clock.position(), (0, 1000.0));
    assert!(!clock.timeline.is_playing());
}

#[test]
fn back_long_after_reverse_plays_in_reverse_again() {
    let mut clock = Clock::at(2, 1000.0);
    clock.back();
    clock.advance(1100);
    clock.advance(BACK_AGAIN.as_millis() as u64 + 50);
    clock.back();
    assert!(clock.timeline.is_playing());
    assert_eq!(clock.position(), (1, 1000.0));
}

#[test]
fn next_after_a_reverse_forgets_it() {
    let mut clock = Clock::at(1, 1000.0);
    clock.back();
    clock.advance(1100);
    clock.next();
    assert!(clock.timeline.is_playing());
    clock.advance(1100);
    clock.back();
    assert!(clock.timeline.is_playing(), "a fresh Back plays again");
}

#[test]
fn frame_steps_land_on_the_frame_grid() {
    let mut clock = Clock::at(0, 10.0);
    clock.timeline.step_frames(&clock.scene, 1);
    let ms = clock.timeline.ms();
    assert!((ms - 33.333).abs() < 0.01, "{ms}");
    clock.timeline.step_frames(&clock.scene, -10);
    assert_eq!(clock.timeline.ms(), 0.0);
}

mod through_the_session {
    use super::support::*;
    use ff2_server::protocol::ClientMessage;
    use ff2_server::session::Session;
    use std::path::PathBuf;

    fn animated() -> (tempfile::TempDir, Session, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let session = session_at(dir.path());
        let scene = session.current_scene().to_string();
        let text = format!(
            r##"{{ "schema_version": 3, "id": "{scene}", "elements": [
  {{ "id": "rect1", "kind": "rect", "x": 0, "y": 0, "w": 10, "h": 10,
     "fill": "#112233ff", "corner_radius": 0, "tracks": {{ "x": [
       {{ "seg": "s1", "at": 0, "v": 0, "ease": "linear" }},
       {{ "seg": "s1", "at": 1000, "v": 100, "ease": "linear" }} ] }} }} ] }}
"##
        );
        let path = dir.path().join("scenes/scene-1.json");
        std::fs::write(&path, text).unwrap();
        let mut session = session;
        session.files_changed(std::slice::from_ref(&path));
        (dir, session, path)
    }

    fn playing(session: &mut Session) -> bool {
        session.handle(ClientMessage::Play);
        session.timeline_deadline().is_some()
    }

    #[test]
    fn an_edit_stops_playback() {
        let (_dir, mut session, _) = animated();
        assert!(playing(&mut session));
        session.handle(ClientMessage::AddCue);
        assert!(!session.is_playing());
    }

    #[test]
    fn a_console_command_stops_playback() {
        let (_dir, mut session, _) = animated();
        assert!(playing(&mut session));
        session.handle(ClientMessage::ConsoleRun {
            text: "print(1)".to_string(),
        });
        assert!(!session.is_playing());
    }

    #[test]
    fn a_file_reload_stops_playback() {
        let (_dir, mut session, path) = animated();
        assert!(playing(&mut session));
        let text = std::fs::read_to_string(&path)
            .unwrap()
            .replace("\"y\": 0", "\"y\": 5");
        std::fs::write(&path, text).unwrap();
        session.files_changed(std::slice::from_ref(&path));
        assert!(!session.is_playing());
    }

    #[test]
    fn a_full_frame_follows_playback() {
        let (_dir, mut session, _) = animated();
        let first = session.next_render().unwrap();
        session.handle(ClientMessage::FrameAck { seq: first.seq });
        assert!(playing(&mut session));
        session.handle(ClientMessage::Play);
        let last = session.next_render().unwrap();
        assert!(last.regions.is_none());
    }
}
