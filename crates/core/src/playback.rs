//! The playhead and playback: where in a scene's timeline the canvas is. Session
//! state only, never saved. Time comes in from outside, as milliseconds on a monotonic clock
//! of the caller's, so the editor, the present window and the player share one implementation
//! (feature 014, R-13) and tests can drive it.

use crate::ids::SegmentId;
use crate::model::Scene;
/// How the UI divides a second.
pub use crate::timeline::FRAMES_PER_SECOND;

/// A second Back within this long of a reverse ending jumps instead of playing.
pub const BACK_AGAIN_MS: f64 = 1000.0;

#[derive(Debug, Clone)]
struct Playing {
    forward: bool,
    started_ms: f64,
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
    last_reverse_ms: Option<f64>,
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
            segment: *scene.segments()[0].id(),
            index: 0,
            ms: 0.0,
            record: false,
            playing: None,
            last_reverse_ms: None,
        }
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn ms(&self) -> f64 {
        self.ms
    }

    /// The ID of the segment the playhead is in.
    pub fn segment(&self) -> SegmentId {
        self.segment
    }

    pub fn is_playing(&self) -> bool {
        self.playing.is_some()
    }

    /// Whether the playhead is playing backwards.
    pub fn is_reversing(&self) -> bool {
        self.playing.as_ref().is_some_and(|p| !p.forward)
    }

    pub fn stop(&mut self) {
        self.playing = None;
    }

    /// Moves to a segment position and time, limited to what exists.
    pub fn seek(&mut self, scene: &Scene, index: usize, ms: f64) {
        let index = index.min(scene.segments().len() - 1);
        self.index = index;
        self.segment = *scene.segments()[index].id();
        self.ms = ms.clamp(0.0, f64::from(scene.durations()[index]));
    }

    /// Rests on the stop before segment `index`, from which Next plays it: the end of the
    /// previous segment, where Back lands, or the scene's start. The start of segment `index`
    /// itself is never a stop, and elements born or dying at the cue differ there.
    pub fn seek_stop_before(&mut self, scene: &Scene, index: usize) {
        let index = index.min(scene.segments().len() - 1);
        let (index, ms) = previous_cue(scene, index);
        self.playing = None;
        self.seek(scene, index, ms);
    }

    /// Stays on the same segment after a change, or the nearest if it has gone.
    pub fn settle(&mut self, scene: &Scene) {
        let index = scene.segment_index(&self.segment).unwrap_or(self.index);
        self.seek(scene, index, self.ms);
    }

    fn start_forward(&mut self, duration: f64, now_ms: f64) {
        self.last_reverse_ms = None;
        self.playing = (self.ms < duration).then_some(Playing {
            forward: true,
            started_ms: now_ms,
            from: self.ms,
            end: duration,
            lands_on: None,
        });
    }

    /// Plays the current segment, from its start if already at its end. Stops if playing.
    pub fn play(&mut self, scene: &Scene, now_ms: f64) {
        if self.playing.take().is_some() {
            return;
        }
        let duration = f64::from(scene.durations()[self.index]);
        if self.ms >= duration {
            self.ms = 0.0;
        }
        self.start_forward(duration, now_ms);
    }

    /// Plays forward to the next cue.
    pub fn next(&mut self, scene: &Scene, now_ms: f64) {
        self.playing = None;
        let durations = scene.durations();
        if self.ms < f64::from(durations[self.index]) {
            return self.start_forward(f64::from(durations[self.index]), now_ms);
        }
        if self.index + 1 < scene.segments().len() {
            self.seek(scene, self.index + 1, 0.0);
            self.start_forward(f64::from(durations[self.index]), now_ms);
        }
    }

    /// Plays back to the previous cue, or jumps if pressed again.
    pub fn back(&mut self, scene: &Scene, now_ms: f64) {
        let reversing = self.playing.as_ref().is_some_and(|p| !p.forward);
        if reversing {
            // The start of the segment being reversed.
            let (index, ms) = previous_cue(scene, self.index);
            self.playing = None;
            self.seek(scene, index, ms);
            self.last_reverse_ms = Some(now_ms);
            return;
        }
        self.playing = None;
        let just_reversed = self
            .last_reverse_ms
            .is_some_and(|at| now_ms - at <= BACK_AGAIN_MS);
        if just_reversed {
            // The reverse left us at a cue, which ends this segment, so go to its start.
            let (index, ms) = previous_cue(scene, self.index);
            self.seek(scene, index, ms);
            self.last_reverse_ms = Some(now_ms);
            return;
        }
        if self.index == 0 && self.ms <= 0.0 {
            return;
        }
        if scene.durations()[self.index] == 0 && self.index > 0 {
            // At the stop of an empty segment: cross it with no animation, as Next does.
            let (index, ms) = previous_cue(scene, self.index);
            self.seek(scene, index, ms);
            self.last_reverse_ms = Some(now_ms);
            return;
        }
        if self.ms <= 0.0 {
            let previous = self.index - 1;
            self.seek(scene, previous, f64::from(scene.durations()[previous]));
        }
        let lands_on = previous_cue(scene, self.index);
        if self.ms <= 0.0 {
            self.seek(scene, lands_on.0, lands_on.1);
            self.last_reverse_ms = Some(now_ms);
            return;
        }
        self.playing = Some(Playing {
            forward: false,
            started_ms: now_ms,
            from: self.ms,
            end: 0.0,
            lands_on: Some(lands_on),
        });
    }

    /// Advances playback to `now_ms`.
    pub fn tick(&mut self, scene: &Scene, now_ms: f64) -> Tick {
        let Some(playing) = &self.playing else {
            return Tick::Idle;
        };
        let elapsed = (now_ms - playing.started_ms).max(0.0);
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
            self.last_reverse_ms = Some(now_ms);
        }
        Tick::Finished
    }

    /// Moves by whole frames, snapping to the frame grid.
    pub fn step_frames(&mut self, scene: &Scene, count: i32) {
        let frame = (self.ms * FRAMES_PER_SECOND / 1000.0).round() + f64::from(count);
        self.seek(scene, self.index, frame * 1000.0 / FRAMES_PER_SECOND);
    }
}
