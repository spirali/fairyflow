//! A private copy of the document used by one console command. Edits go through
//! the normal op logic and are collected, so nothing reaches the real document
//! until the whole command has succeeded.

use crate::ids::{ElementId, IdAllocator, SceneId};
use crate::model::Document;
use crate::op::{Op, OpError};
use std::sync::Arc;

/// The document is shared with the editor until the command's first edit, which copies it
/// once (feature 024, FR-009b).
#[derive(Debug, Clone, Default)]
pub struct WorkingDocument {
    document: Arc<Document>,
    ops: Vec<Op>,
    allocator: IdAllocator,
    read_only: bool,
}

impl WorkingDocument {
    pub fn new(document: impl Into<Arc<Document>>, allocator: IdAllocator) -> WorkingDocument {
        WorkingDocument {
            document: document.into(),
            ops: Vec::new(),
            allocator,
            read_only: false,
        }
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn ops(&self) -> &[Op] {
        &self.ops
    }

    pub fn set_read_only(&mut self, read_only: bool) {
        self.read_only = read_only;
    }

    /// Applies `op` to the copy and records it. A refused op records nothing.
    pub fn apply(&mut self, op: Op) -> Result<(), OpError> {
        if self.read_only {
            return Err(OpError::ReadOnly);
        }
        Arc::make_mut(&mut self.document).apply(op.clone())?;
        self.ops.push(op);
        Ok(())
    }

    /// Gives out the next ID of a kind in `scene`.
    pub fn next_element_id(&mut self, scene: &SceneId, prefix: &str) -> Result<ElementId, OpError> {
        let target = self
            .document
            .scene(scene)
            .ok_or_else(|| OpError::UnknownScene(scene.to_string()))?;
        let id = self.allocator.peek(target, prefix);
        self.allocator.remember(scene, &id);
        Ok(id)
    }

    /// The collected ops and the allocator's updated state.
    pub fn finish(self) -> (Vec<Op>, IdAllocator) {
        (self.ops, self.allocator)
    }
}
