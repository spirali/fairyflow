//! The editor's and present window's playback: `fairyflow_core::Timeline` (feature 014, R-13),
//! fed with the time of the machine's monotonic clock.

use std::time::{Duration, Instant};

pub use fairyflow_core::playback::{BACK_AGAIN_MS, FRAMES_PER_SECOND, Tick, Timeline};

/// A second Back within this long of a reverse ending jumps instead of playing.
pub const BACK_AGAIN: Duration = Duration::from_millis(BACK_AGAIN_MS as u64);

/// Turns instants into the milliseconds `Timeline` counts in. Time starts at the first instant
/// asked about, so whole milliseconds apart stay exact.
#[derive(Debug, Clone, Copy, Default)]
pub struct Clock {
    epoch: Option<Instant>,
}

impl Clock {
    pub fn ms(&mut self, now: Instant) -> f64 {
        let epoch = *self.epoch.get_or_insert(now);
        match now.checked_duration_since(epoch) {
            Some(after) => after.as_secs_f64() * 1000.0,
            None => -(epoch.duration_since(now).as_secs_f64() * 1000.0),
        }
    }
}
