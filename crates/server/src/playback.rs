//! The playhead and playback: where in a scene's timeline the canvas is. Session
//! state only, never saved. Time comes in from outside so tests can drive it.

use ff2_core::{Scene, SegmentId};
use std::time::{Duration, Instant};

/// A second Back within this long of a reverse ending jumps instead of playing.
pub const BACK_AGAIN: Duration = Duration::from_secs(1);
/// How the UI divides a second.
pub use ff2_core::timeline::FRAMES_PER_SECOND;

#[derive(Debug, Clone)]
struct Playing {
    forward: bool,
    started: Instant,
    from: f64,
    /// Where it stops within the segment.
    end: f64,
    /// Where the playhead lands when it finishes, if not at `end`.
    lands_on: Option<(usize, f64)>,
}

/// What a clock tick did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tick {
    Idle,
    Moved,
    Finished,
}

#[derive(Debug, Clone)]
pub struct Timeline {
    segment: SegmentId,
    index: usize,
    ms: f64,
    pub record: bool,
    playing: Option<Playing>,
    last_reverse: Option<Instant>,
}

/// The cue before segment `index`, or the scene's start.
fn previous_cue(scene: &Scene, index: usize) -> (usize, f64) {
    match index.checked_sub(1) {
        Some(previous) => (previous, f64::from(scene.durations()[previous])),
        None => (0, 0.0),
    }
}

impl Timeline {
    pub fn at_start(scene: &Scene) -> Timeline {
        Timeline {
            segment: scene.segments()[0].id().clone(),
            index: 0,
            ms: 0.0,
            record: false,
            playing: None,
            last_reverse: None,
        }
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn ms(&self) -> f64 {
        self.ms
    }

    pub fn is_playing(&self) -> bool {
        self.playing.is_some()
    }

    pub fn stop(&mut self) {
        self.playing = None;
    }

    /// Moves to a segment position and time, limited to what exists.
    pub fn seek(&mut self, scene: &Scene, index: usize, ms: f64) {
        let index = index.min(scene.segments().len() - 1);
        self.index = index;
        self.segment = scene.segments()[index].id().clone();
        self.ms = ms.clamp(0.0, f64::from(scene.durations()[index]));
    }

    /// Stays on the same segment after a change, or the nearest if it has gone.
    pub fn settle(&mut self, scene: &Scene) {
        let index = scene.segment_index(&self.segment).unwrap_or(self.index);
        self.seek(scene, index, self.ms);
    }

    fn start_forward(&mut self, duration: f64, now: Instant) {
        self.last_reverse = None;
        self.playing = (self.ms < duration).then_some(Playing {
            forward: true,
            started: now,
            from: self.ms,
            end: duration,
            lands_on: None,
        });
    }

    /// Plays the current segment, from its start if already at its end. Stops if playing.
    pub fn play(&mut self, scene: &Scene, now: Instant) {
        if self.playing.take().is_some() {
            return;
        }
        let duration = f64::from(scene.durations()[self.index]);
        if self.ms >= duration {
            self.ms = 0.0;
        }
        self.start_forward(duration, now);
    }

    /// Plays forward to the next cue.
    pub fn next(&mut self, scene: &Scene, now: Instant) {
        self.playing = None;
        let durations = scene.durations();
        if self.ms < f64::from(durations[self.index]) {
            return self.start_forward(f64::from(durations[self.index]), now);
        }
        if self.index + 1 < scene.segments().len() {
            self.seek(scene, self.index + 1, 0.0);
            self.start_forward(f64::from(durations[self.index]), now);
        }
    }

    /// Plays back to the previous cue, or jumps if pressed again.
    pub fn back(&mut self, scene: &Scene, now: Instant) {
        let reversing = self.playing.as_ref().is_some_and(|p| !p.forward);
        if reversing {
            // The start of the segment being reversed.
            let (index, ms) = previous_cue(scene, self.index);
            self.playing = None;
            self.seek(scene, index, ms);
            self.last_reverse = Some(now);
            return;
        }
        self.playing = None;
        let just_reversed = self
            .last_reverse
            .is_some_and(|at| now.duration_since(at) <= BACK_AGAIN);
        if just_reversed {
            // The reverse left us at a cue, which ends this segment, so go to its start.
            let (index, ms) = previous_cue(scene, self.index);
            self.seek(scene, index, ms);
            self.last_reverse = Some(now);
            return;
        }
        if self.index == 0 && self.ms <= 0.0 {
            return;
        }
        if self.ms <= 0.0 {
            let previous = self.index - 1;
            self.seek(scene, previous, f64::from(scene.durations()[previous]));
        }
        let lands_on = previous_cue(scene, self.index);
        if self.ms <= 0.0 {
            self.seek(scene, lands_on.0, lands_on.1);
            self.last_reverse = Some(now);
            return;
        }
        self.playing = Some(Playing {
            forward: false,
            started: now,
            from: self.ms,
            end: 0.0,
            lands_on: Some(lands_on),
        });
    }

    /// Advances playback to `now`.
    pub fn tick(&mut self, scene: &Scene, now: Instant) -> Tick {
        let Some(playing) = &self.playing else {
            return Tick::Idle;
        };
        let elapsed = now.duration_since(playing.started).as_secs_f64() * 1000.0;
        let position = if playing.forward {
            playing.from + elapsed
        } else {
            playing.from - elapsed
        };
        let done = if playing.forward {
            position >= playing.end
        } else {
            position <= playing.end
        };
        if !done {
            self.ms = position;
            return Tick::Moved;
        }
        let (forward, end, lands_on) = (playing.forward, playing.end, playing.lands_on);
        self.playing = None;
        self.ms = end;
        if let Some((index, ms)) = lands_on {
            self.seek(scene, index, ms);
        }
        if !forward {
            self.last_reverse = Some(now);
        }
        Tick::Finished
    }

    /// Moves by whole frames, snapping to the frame grid.
    pub fn step_frames(&mut self, scene: &Scene, count: i32) {
        let frame = (self.ms * FRAMES_PER_SECOND / 1000.0).round() + f64::from(count);
        self.seek(scene, self.index, frame * 1000.0 / FRAMES_PER_SECOND);
    }
}
