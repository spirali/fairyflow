//! A place in the whole talk (feature 014, R-12, R-13): stops, and Next, Back and the jumps
//! across scene edges, at every stop of a three-scene talk (SC-005).

use fairyflow_core::{
    BACK_AGAIN_MS, Color, Coord, Document, Ease, Element, ElementId, ElementKind, Key, Moved,
    Placement, Property, Ratio, Rect, Scene, SceneId, Segment, SegmentId, Settings, Stop,
    TalkPosition, Tick, Value, stops,
};

/// A scene whose segments last `durations` milliseconds; all but the last end at a cue.
fn scene(name: &str, durations: &[u32]) -> Scene {
    let keys = durations
        .iter()
        .enumerate()
        .filter(|(_, d)| **d > 0)
        .map(|(i, d)| Key {
            seg: SegmentId::new(i as u64 + 1),
            at: *d,
            v: Value::Number(Ratio::from_f64(i as f64 + 1.0).unwrap()),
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
    let count = durations.len() as u64;
    Scene::new(
        SceneId::parse(name).unwrap(),
        name.to_string(),
        vec![element],
    )
    .with_segments(
        (1..=count)
            .map(|n| Segment::new(SegmentId::new(n), (n < count).then(|| format!("c{n}"))))
            .collect(),
    )
}

/// Scene `a` has two cues, `b` one cue and a zero-length last segment, `c` no cues.
fn talk() -> Document {
    Document::new(
        Settings::default(),
        vec![
            scene("a", &[1000, 500, 1000]),
            scene("b", &[800, 0]),
            scene("c", &[600]),
        ],
    )
    .unwrap()
}

fn stop(scene: usize, segment: usize, ms: f64) -> Stop {
    Stop { scene, segment, ms }
}

/// The stops of `talk`, in order.
fn expected() -> Vec<Stop> {
    vec![
        stop(0, 0, 0.0),
        stop(0, 0, 1000.0),
        stop(0, 1, 500.0),
        stop(0, 2, 1000.0),
        stop(1, 0, 0.0),
        stop(1, 0, 800.0),
        stop(1, 1, 0.0),
        stop(2, 0, 0.0),
        stop(2, 0, 600.0),
    ]
}

struct Run {
    document: Document,
    at: TalkPosition,
    now: f64,
}

impl Run {
    fn new() -> Run {
        let document = talk();
        let at = TalkPosition::at(document.scenes(), 0);
        Run {
            document,
            at,
            now: 0.0,
        }
    }

    fn here(&self) -> Stop {
        stop(
            self.at.scene,
            self.at.timeline.index(),
            self.at.timeline.ms(),
        )
    }

    fn next(&mut self) -> Moved {
        self.at.next(self.document.scenes(), self.now)
    }

    fn back(&mut self) -> Moved {
        self.at.back(self.document.scenes(), self.now)
    }

    fn wait(&mut self, ms: f64) -> Tick {
        self.now += ms;
        self.at.tick(self.document.scenes(), self.now)
    }

    /// Waits for any animation to end.
    fn settle(&mut self) {
        self.wait(5000.0);
        assert!(!self.at.timeline.is_playing());
    }

    /// Goes to stop number `n` (from 0) by pressing Next.
    fn to(n: usize) -> Run {
        let mut run = Run::new();
        for _ in 0..n {
            run.next();
            run.settle();
        }
        assert_eq!(run.here(), expected()[n]);
        run
    }

    fn number(&self) -> (usize, usize) {
        self.at.stop_number(self.document.scenes())
    }

    fn next_stop(&self) -> Option<Stop> {
        self.at.next_stop(self.document.scenes())
    }
}

#[test]
fn a_scene_with_n_cues_has_n_plus_2_stops() {
    assert_eq!(stops(&talk()), expected());
}

#[test]
fn next_reaches_every_following_stop() {
    let mut run = Run::new();
    for (n, wanted) in expected().iter().enumerate().skip(1) {
        let moved = run.next();
        let new_scene = wanted.scene != expected()[n - 1].scene;
        assert_eq!(moved == Moved::Scene, new_scene, "stop {n}");
        run.settle();
        assert_eq!(run.here(), *wanted, "stop {n}");
    }
}

#[test]
fn next_at_the_end_of_a_scene_opens_the_next_at_its_start_with_no_motion() {
    let mut run = Run::to(3);
    assert_eq!(run.next(), Moved::Scene);
    assert_eq!(run.here(), stop(1, 0, 0.0));
    assert!(!run.at.timeline.is_playing());
}

#[test]
fn a_zero_length_segment_is_crossed_with_no_animation_and_is_a_stop() {
    let mut run = Run::to(5);
    run.next();
    assert!(!run.at.timeline.is_playing());
    assert_eq!(run.here(), stop(1, 1, 0.0));
    assert_eq!(run.number(), (3, 3));
    run.back();
    run.settle();
    assert_eq!(run.here(), stop(1, 0, 800.0));
}

#[test]
fn back_reaches_every_previous_stop() {
    let all = expected();
    for n in (1..all.len()).rev() {
        let mut run = Run::to(n);
        run.back();
        run.settle();
        // Into the previous scene, that is the end of its last segment.
        assert_eq!(run.here(), all[n - 1], "from stop {n}");
    }
}

#[test]
fn back_at_a_scenes_start_opens_the_previous_scene_at_its_end_then_plays_back() {
    let mut run = Run::to(7);
    assert_eq!(run.back(), Moved::Scene);
    assert_eq!(run.here(), stop(1, 1, 0.0));
    // Jumping over the edge was no reverse playback, so the next Back is an ordinary one, as in
    // the present window.
    run.back();
    run.settle();
    assert_eq!(run.here(), stop(1, 0, 800.0));

    let mut run = Run::to(4);
    run.back();
    assert_eq!(run.here(), stop(0, 2, 1000.0));
    run.back();
    assert!(run.at.timeline.is_playing());
    run.wait(300.0);
    // A second Back within a second jumps to the segment's start.
    run.back();
    assert!(!run.at.timeline.is_playing());
    assert_eq!(run.here(), stop(0, 1, 500.0));
}

#[test]
fn back_again_after_a_reverse_jumps_to_the_segments_start() {
    let mut run = Run::to(3);
    run.back();
    run.wait(1100.0);
    assert_eq!(run.here(), stop(0, 1, 500.0));
    run.wait(BACK_AGAIN_MS / 2.0);
    run.back();
    assert!(!run.at.timeline.is_playing());
    assert_eq!(run.here(), stop(0, 0, 1000.0));
}

#[test]
fn the_talks_ends_do_nothing() {
    let mut run = Run::new();
    assert_eq!(run.back(), Moved::Nowhere);
    assert_eq!(run.here(), stop(0, 0, 0.0));
    let mut run = Run::to(8);
    assert_eq!(run.next(), Moved::Nowhere);
    assert_eq!(run.here(), stop(2, 0, 600.0));
    assert!(!run.at.timeline.is_playing());
}

#[test]
fn the_jumps_go_to_the_talks_and_the_scenes_edges_without_animation() {
    let mut run = Run::to(5);
    let scenes = run.document.scenes().to_vec();
    run.at.home_talk(&scenes);
    assert_eq!(run.here(), stop(0, 0, 0.0));
    run.at.end_talk(&scenes);
    assert_eq!(run.here(), stop(2, 0, 600.0));
    run.at.home_scene(&scenes);
    assert_eq!(run.here(), stop(2, 0, 0.0));
    run.at.end_scene(&scenes);
    assert_eq!(run.here(), stop(2, 0, 600.0));
    run.at.previous_scene(&scenes);
    assert_eq!(run.here(), stop(1, 0, 0.0));
    run.at.next_scene(&scenes);
    assert_eq!(run.here(), stop(2, 0, 0.0));
    // A jump stops an animation.
    run.next();
    run.at.home_scene(&scenes);
    assert!(!run.at.timeline.is_playing());
    assert_eq!(run.here(), stop(2, 0, 0.0));
}

#[test]
fn scene_jumps_do_nothing_at_the_talks_ends() {
    let mut run = Run::to(8);
    let scenes = run.document.scenes().to_vec();
    run.at.next_scene(&scenes);
    assert_eq!(run.here(), stop(2, 0, 600.0));
    let mut run = Run::to(2);
    run.at.previous_scene(&scenes);
    assert_eq!(run.here(), stop(0, 1, 500.0));
}

#[test]
fn the_stop_number_counts_stops_not_steps() {
    let numbers = [
        (1, 4),
        (2, 4),
        (3, 4),
        (4, 4),
        (1, 3),
        (2, 3),
        (3, 3),
        (1, 2),
        (2, 2),
    ];
    for (n, wanted) in numbers.into_iter().enumerate() {
        assert_eq!(Run::to(n).number(), wanted, "stop {n}");
    }
    // While playing, the last stop passed.
    let mut run = Run::to(1);
    run.next();
    run.wait(100.0);
    assert_eq!(run.number(), (2, 4));
}

#[test]
fn the_next_stop_follows_and_ends_with_the_talk() {
    let all = expected();
    for n in 0..all.len() {
        assert_eq!(Run::to(n).next_stop(), all.get(n + 1).copied(), "stop {n}");
    }
}
