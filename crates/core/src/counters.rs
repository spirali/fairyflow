//! Test-only counters (feature `test-counters`, feature 024). Tests read them to check that
//! hot paths evaluate a scene at most once and never copy a whole scene. Counts are per thread,
//! so tests running in parallel don't see each other's work.

use std::cell::Cell;

thread_local! {
    static EVALUATIONS: Cell<u64> = const { Cell::new(0) };
    static SCENE_CLONES: Cell<u64> = const { Cell::new(0) };
}

pub(crate) fn count_evaluation() {
    EVALUATIONS.with(|c| c.set(c.get() + 1));
}

pub(crate) fn count_scene_clone() {
    SCENE_CLONES.with(|c| c.set(c.get() + 1));
}

/// Scene evaluations on this thread since the last `reset`.
pub fn evaluations() -> u64 {
    EVALUATIONS.with(Cell::get)
}

/// Whole-scene clones on this thread since the last `reset`.
pub fn scene_clones() -> u64 {
    SCENE_CLONES.with(Cell::get)
}

/// Sets both counters on this thread to zero.
pub fn reset() {
    EVALUATIONS.with(|c| c.set(0));
    SCENE_CLONES.with(|c| c.set(0));
}
