//! A place in the whole talk: a scene and a playhead in it, and the stops where playback waits
//! (feature 014, R-12 and R-13). The present window and the native player move through a talk
//! with this one implementation. Scenes are given in manifest order.

use crate::model::{Document, Scene};
use crate::playback::{Tick, Timeline};

/// A point where playback waits for input: a scene's start, and the end of each segment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stop {
    /// The scene's index in manifest order.
    pub scene: usize,
    pub segment: usize,
    /// Milliseconds from the segment's start.
    pub ms: f64,
}

/// The stops of one scene: *n* cues give *n* + 2.
fn scene_stops(index: usize, scene: &Scene) -> impl Iterator<Item = Stop> {
    let start = Stop {
        scene: index,
        segment: 0,
        ms: 0.0,
    };
    let ends = scene
        .durations()
        .into_iter()
        .enumerate()
        .map(move |(segment, duration)| Stop {
            scene: index,
            segment,
            ms: f64::from(duration),
        });
    std::iter::once(start).chain(ends)
}

/// Every stop of the talk, in order.
pub fn stops(document: &Document) -> Vec<Stop> {
    document
        .scenes()
        .iter()
        .enumerate()
        .flat_map(|(index, scene)| scene_stops(index, scene))
        .collect()
}

/// Where a Next or Back took the talk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moved {
    /// At an end of the talk: nothing changed.
    Nowhere,
    /// Within the scene: playing, or jumped to a stop.
    Within,
    /// To another scene, with no animation.
    Scene,
}

/// A scene of the talk and the playhead in it. Session state only.
#[derive(Debug, Clone)]
pub struct TalkPosition {
    /// The scene's index in manifest order.
    pub scene: usize,
    pub timeline: Timeline,
}

fn end_of(scene: &Scene) -> Timeline {
    let mut timeline = Timeline::at_start(scene);
    let last = scene.segments().len() - 1;
    timeline.seek(scene, last, f64::from(scene.durations()[last]));
    timeline
}

impl TalkPosition {
    /// The start of the scene at `index`, limited to the scenes there are. `scenes` is not empty.
    pub fn at(scenes: &[Scene], index: usize) -> TalkPosition {
        let scene = index.min(scenes.len() - 1);
        TalkPosition {
            scene,
            timeline: Timeline::at_start(&scenes[scene]),
        }
    }

    /// Plays forward to the next stop; at the end of a scene, opens the next one at its start.
    pub fn next(&mut self, scenes: &[Scene], now_ms: f64) -> Moved {
        let scene = &scenes[self.scene];
        let last = scene.segments().len() - 1;
        let at_end = !self.timeline.is_playing()
            && self.timeline.index() == last
            && self.timeline.ms() >= f64::from(scene.durations()[last]);
        if !at_end {
            self.timeline.next(scene, now_ms);
            return Moved::Within;
        }
        if self.scene + 1 >= scenes.len() {
            return Moved::Nowhere;
        }
        *self = TalkPosition::at(scenes, self.scene + 1);
        Moved::Scene
    }

    /// Plays back to the previous stop, or jumps there if pressed again (see `Timeline::back`);
    /// at the start of a scene, opens the previous one at the end of its last segment.
    pub fn back(&mut self, scenes: &[Scene], now_ms: f64) -> Moved {
        let at_start =
            !self.timeline.is_playing() && self.timeline.index() == 0 && self.timeline.ms() <= 0.0;
        if !at_start {
            self.timeline.back(&scenes[self.scene], now_ms);
            return Moved::Within;
        }
        let Some(previous) = self.scene.checked_sub(1) else {
            return Moved::Nowhere;
        };
        self.scene = previous;
        self.timeline = end_of(&scenes[previous]);
        Moved::Scene
    }

    /// The first scene's start, with no animation.
    pub fn home_talk(&mut self, scenes: &[Scene]) {
        *self = TalkPosition::at(scenes, 0);
    }

    /// The end of the last scene, with no animation.
    pub fn end_talk(&mut self, scenes: &[Scene]) {
        let last = scenes.len() - 1;
        self.scene = last;
        self.timeline = end_of(&scenes[last]);
    }

    /// The current scene's start, with no animation.
    pub fn home_scene(&mut self, scenes: &[Scene]) {
        self.timeline.stop();
        self.timeline.seek(&scenes[self.scene], 0, 0.0);
    }

    /// The current scene's final state, with no animation.
    pub fn end_scene(&mut self, scenes: &[Scene]) {
        let scene = &scenes[self.scene];
        self.timeline.stop();
        self.timeline
            .seek(scene, scene.segments().len() - 1, f64::MAX);
    }

    /// The next scene's start. Does nothing in the last scene.
    pub fn next_scene(&mut self, scenes: &[Scene]) {
        if self.scene + 1 < scenes.len() {
            *self = TalkPosition::at(scenes, self.scene + 1);
        }
    }

    /// The previous scene's start. Does nothing in the first scene.
    pub fn previous_scene(&mut self, scenes: &[Scene]) {
        if let Some(previous) = self.scene.checked_sub(1) {
            *self = TalkPosition::at(scenes, previous);
        }
    }

    /// `(k, j)`: the number, from 1, of the current or last passed stop within the scene, and
    /// how many stops the scene has. Stops, not steps: `scene.step` counts segments.
    pub fn stop_number(&self, scenes: &[Scene]) -> (usize, usize) {
        let scene = &scenes[self.scene];
        let durations = scene.durations();
        let index = self.timeline.index();
        let ended = self.timeline.ms() >= f64::from(durations[index]);
        let number = index + if ended { 2 } else { 1 };
        (number, durations.len() + 1)
    }

    /// The stop after the current one, or `None` at the end of the talk.
    pub fn next_stop(&self, scenes: &[Scene]) -> Option<Stop> {
        let (number, count) = self.stop_number(scenes);
        if number < count {
            // Stops are numbered from 1, so `number` is the next one's place from 0.
            return scene_stops(self.scene, &scenes[self.scene]).nth(number);
        }
        let next = self.scene + 1;
        scenes.get(next).and_then(|s| scene_stops(next, s).next())
    }

    /// Advances playback to `now_ms`.
    pub fn tick(&mut self, scenes: &[Scene], now_ms: f64) -> Tick {
        self.timeline.tick(&scenes[self.scene], now_ms)
    }
}
