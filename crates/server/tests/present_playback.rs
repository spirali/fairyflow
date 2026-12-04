//! The present window's playback: the editor's Next, Back and Back again inside a
//! scene, scene edges, starts, and live document changes (feature 013).

mod support;

use fairyflow_core::{
    Color, Coord, Document, Ease, Element, ElementId, ElementKind, Key, Op, Placement, Property,
    Ratio, Rect, Scene, SceneId, Segment, SegmentId, Settings, Value,
};
use fairyflow_server::playback::BACK_AGAIN;
use fairyflow_server::present::PresentSession;
use fairyflow_server::present_protocol::PresentStart;
use std::time::{Duration, Instant};

/// A scene with `segments` segments of 1 s each.
fn scene(name: &str, segments: u64) -> Scene {
    let keys = (1..=segments)
        .map(|segment| Key {
            seg: SegmentId::new(segment),
            at: 1000,
            v: Value::Number(Ratio::from_f64(segment as f64).unwrap()),
            ease: Ease::Linear,
        })
        .collect();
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
    Scene::new(
        SceneId::parse(name).unwrap(),
        name.to_string(),
        vec![element],
    )
    .with_segments(
        (1..=segments)
            .map(|n| Segment::new(SegmentId::new(n), (n < segments).then(|| format!("c{n}"))))
            .collect(),
    )
}

/// Three scenes of 2, 3 and 1 segments.
fn talk() -> Document {
    Document::new(
        Settings::default(),
        vec![scene("a", 2), scene("b", 3), scene("c", 1)],
    )
    .unwrap()
}

struct Run {
    document: Document,
    present: PresentSession,
    now: Instant,
}

impl Run {
    fn from(start: PresentStart, scene: &str, segment: usize) -> Run {
        let document = talk();
        let mut present = PresentSession::default();
        present.start(&document, start, &SceneId::parse(scene).unwrap(), segment);
        Run {
            document,
            present,
            now: Instant::now(),
        }
    }

    fn at(&self) -> (String, usize, f64) {
        let (scene, index, ms) = self.present.moment().unwrap();
        (scene.to_string(), index, ms)
    }

    /// Lets time pass, ticking as the clock would.
    fn wait(&mut self, ms: u64) {
        let end = self.now + Duration::from_millis(ms);
        while self.now < end {
            self.now += Duration::from_millis(10);
            self.present.tick(&self.document, self.now);
        }
    }

    fn next(&mut self) {
        self.present.next(&self.document, self.now);
    }

    fn back(&mut self) {
        self.present.back(&self.document, self.now);
    }
}

#[test]
fn each_start_lands_on_its_moment() {
    // The stop before the segment, where Back lands, not the segment's own start.
    assert_eq!(
        Run::from(PresentStart::Segment, "b", 2).at(),
        ("b".into(), 1, 1000.0)
    );
    assert_eq!(
        Run::from(PresentStart::Segment, "b", 0).at(),
        ("b".into(), 0, 0.0)
    );
    assert_eq!(
        Run::from(PresentStart::Scene, "b", 2).at(),
        ("b".into(), 0, 0.0)
    );
    assert_eq!(
        Run::from(PresentStart::Beginning, "b", 2).at(),
        ("a".into(), 0, 0.0)
    );
}

#[test]
fn next_from_a_segment_start_plays_that_segment() {
    let mut run = Run::from(PresentStart::Segment, "b", 2);
    run.next();
    assert!(run.present.is_playing());
    run.wait(1200);
    assert_eq!(run.at(), ("b".into(), 2, 1000.0));
    run.back();
    run.wait(1200);
    assert_eq!(run.at(), ("b".into(), 1, 1000.0));
}

#[test]
fn next_plays_to_the_cue_and_back_reverses() {
    let mut run = Run::from(PresentStart::Scene, "b", 0);
    run.next();
    assert!(run.present.is_playing());
    run.wait(1200);
    assert_eq!(run.at(), ("b".into(), 0, 1000.0));
    run.next();
    run.wait(1200);
    assert_eq!(run.at(), ("b".into(), 1, 1000.0));
    run.back();
    assert!(run.present.is_playing());
    run.wait(1200);
    assert_eq!(run.at(), ("b".into(), 0, 1000.0));
}

#[test]
fn back_again_jumps_to_the_segment_start() {
    let mut run = Run::from(PresentStart::Scene, "b", 0);
    run.next();
    run.wait(1200);
    run.next();
    run.wait(1200);
    run.back();
    run.wait(1200);
    // Within one second of the reverse ending.
    run.wait(BACK_AGAIN.as_millis() as u64 / 2);
    run.back();
    assert!(!run.present.is_playing());
    assert_eq!(run.at(), ("b".into(), 0, 0.0));
}

#[test]
fn next_at_a_scenes_end_opens_the_next_scene_at_its_start() {
    let mut run = Run::from(PresentStart::Segment, "a", 1);
    run.next();
    run.wait(1200);
    assert_eq!(run.at(), ("a".into(), 1, 1000.0));
    run.next();
    assert_eq!(run.at(), ("b".into(), 0, 0.0));
    assert!(!run.present.is_playing());
}

#[test]
fn back_at_a_scenes_start_opens_the_previous_scene_at_its_end() {
    let mut run = Run::from(PresentStart::Scene, "b", 0);
    run.back();
    assert_eq!(run.at(), ("a".into(), 1, 1000.0));
}

#[test]
fn the_talks_ends_do_nothing() {
    let mut run = Run::from(PresentStart::Beginning, "a", 0);
    run.back();
    assert_eq!(run.at(), ("a".into(), 0, 0.0));
    let mut run = Run::from(PresentStart::Scene, "c", 0);
    run.next();
    run.wait(1200);
    run.next();
    assert_eq!(run.at(), ("c".into(), 0, 1000.0));
}

#[test]
fn home_and_end_jump_without_animation() {
    let mut run = Run::from(PresentStart::Segment, "b", 1);
    run.present.edge(&run.document, true);
    assert_eq!(run.at(), ("b".into(), 2, 1000.0));
    run.present.edge(&run.document, false);
    assert_eq!(run.at(), ("b".into(), 0, 0.0));
    assert!(!run.present.is_playing());
}

#[test]
fn a_deleted_scene_moves_to_the_one_in_its_place_or_the_last() {
    let mut run = Run::from(PresentStart::Scene, "b", 0);
    run.document
        .apply(Op::RemoveScene {
            id: SceneId::parse("b").unwrap(),
        })
        .unwrap();
    run.present.document_changed(&run.document);
    assert_eq!(run.at(), ("c".into(), 0, 0.0));
    run.document
        .apply(Op::RemoveScene {
            id: SceneId::parse("c").unwrap(),
        })
        .unwrap();
    run.present.document_changed(&run.document);
    assert_eq!(run.at(), ("a".into(), 0, 0.0));
}

#[test]
fn a_shorter_segment_clamps_the_time() {
    let mut run = Run::from(PresentStart::Scene, "a", 0);
    run.next();
    run.wait(1200);
    let segment = SegmentId::new(1);
    run.document
        .apply(Op::SetTrack {
            scene: SceneId::parse("a").unwrap(),
            id: ElementId::new("rect", 1),
            property: Property::X,
            track: vec![Key {
                seg: segment,
                at: 400,
                v: Value::Number(Ratio::from_f64(1.0).unwrap()),
                ease: Ease::Linear,
            }],
        })
        .unwrap();
    run.present.document_changed(&run.document);
    assert_eq!(run.at(), ("a".into(), 0, 400.0));
}

#[test]
fn presenting_changes_nothing_in_the_editor() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = support::session_at(dir.path());
    support::draw(&mut session, 100.0, 100.0);
    session.take_outbound();
    let undo_before = session.can_undo();
    let playhead = session.playhead_ms();
    let selection = session.selection().to_vec();
    session.handle(fairyflow_server::protocol::ClientMessage::Present {
        from: PresentStart::Scene,
    });
    session.present_connected();
    session.handle_present(fairyflow_server::present_protocol::PresentClientMessage::Next);
    let messages = session.take_outbound();
    assert!(messages.iter().all(|m| !matches!(
        m,
        fairyflow_server::protocol::ServerMessage::ConsoleLine { .. }
            | fairyflow_server::protocol::ServerMessage::State { .. }
    )));
    assert_eq!(session.can_undo(), undo_before);
    assert_eq!(session.playhead_ms(), playhead);
    assert_eq!(session.selection(), selection.as_slice());
    assert!(session.present().moment().is_some());
}
