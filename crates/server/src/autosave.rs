//! Tracks which files need writing and when.

use fairyflow_core::{Document, Op, SceneId, Transaction};
use fairyflow_project::ProjectFiles;
use std::collections::HashSet;
use std::io;
use std::time::{Duration, Instant};

const FLUSH_DELAY: Duration = Duration::from_millis(200);

#[derive(Default)]
pub struct Autosave {
    dirty: HashSet<SceneId>,
    pending: bool,
    last_change: Option<Instant>,
}

impl Autosave {
    /// Records the files a just-applied transaction affects.
    pub fn mark(&mut self, transaction: &Transaction) {
        for op in &transaction.ops {
            if op.changes_scene_content() {
                self.dirty.extend(op.scene().cloned());
            }
            if let Op::InsertScene { scene, .. } = op {
                self.dirty.insert(scene.id().clone());
            }
        }
        self.pending = true;
        self.last_change = Some(Instant::now());
    }

    /// When the next flush is due, if any.
    pub fn deadline(&self) -> Option<Instant> {
        self.pending
            .then(|| self.last_change.expect("set when pending") + FLUSH_DELAY)
    }

    /// Writes pending changes, and returns how many files it wrote. On failure they stay pending
    /// and are retried.
    pub fn flush(&mut self, files: &mut ProjectFiles, document: &Document) -> io::Result<usize> {
        if !self.pending {
            return Ok(0);
        }
        match files.sync(document, &self.dirty) {
            Ok(written) => {
                self.dirty.clear();
                self.pending = false;
                Ok(written)
            }
            Err(error) => {
                self.last_change = Some(Instant::now());
                Err(error)
            }
        }
    }
}
