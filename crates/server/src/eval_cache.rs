//! Scene evaluations shared within the editor (feature 024, FR-005). The same document, preview,
//! segment and moment are evaluated once, however many parts of the editor need the result.
//!
//! A result is reused while its key matches: a revision that `invalidate` bumps whenever
//! anything the evaluation reads changes (the document, a preview, settings, fonts and images,
//! registered functions), which preview is shown, the scene, the segment and the moment. In debug
//! builds every reuse is checked against a fresh evaluation, so a missed `invalidate` fails the
//! tests instead of showing a stale frame (constitution III: caches must not change what is
//! shown).

use fairyflow_core::{ResolvedScene, SceneId};
use std::cell::{Cell, RefCell};
use std::sync::Arc;

/// Which of the editor's scenes an evaluation is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Slot {
    /// The scene as shown, with any preview.
    Displayed,
    /// The current scene of the document, ignoring previews.
    Document,
    /// The scene as shown, evaluated flat for the editor's flat view (feature 036).
    Flat,
}

#[derive(Debug, Clone, PartialEq)]
struct Key {
    /// Document and preview revisions; the document slot ignores the preview one.
    revision: (u64, u64),
    /// Which preview the scene came from; a preview ending changes it without a revision.
    source: u8,
    scene: SceneId,
    segment: usize,
    ms: f64,
    /// Images read from disk so far (layout reads image sizes, and any evaluation, here or in
    /// a render or thumbnail worker, may load an image the cached result did not have), and the
    /// registered functions' generation (they can change before the session notices).
    outside: (u64, u64),
}

/// See `EvalCache::scene_revision`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SceneRevision((u64, u64), u8, SceneId);

#[derive(Default)]
pub(crate) struct EvalCache {
    revision: Cell<u64>,
    preview_revision: Cell<u64>,
    displayed: RefCell<Option<(Key, Arc<ResolvedScene>)>>,
    document: RefCell<Option<(Key, Arc<ResolvedScene>)>>,
    flat: RefCell<Option<(Key, Arc<ResolvedScene>)>>,
}

impl EvalCache {
    /// Forgets every result: the document, or something else every evaluation reads, changed.
    pub(crate) fn invalidate(&self) {
        self.revision.set(self.revision.get() + 1);
    }

    /// Forgets the result for the displayed scene: a preview changed, the document did not.
    pub(crate) fn preview_changed(&self) {
        self.preview_revision.set(self.preview_revision.get() + 1);
    }

    /// What a result derived from the shown scene alone, not the moment, is valid for: it
    /// changes whenever the document, the shown preview or which scene is shown does.
    pub(crate) fn scene_revision(&self, source: u8, scene: &SceneId) -> SceneRevision {
        let preview = if source == 0 {
            0
        } else {
            self.preview_revision.get()
        };
        SceneRevision((self.revision.get(), preview), source, scene.clone())
    }

    /// The evaluation for this slot and key, from the cache or from `evaluate`.
    pub(crate) fn get(
        &self,
        slot: Slot,
        source: u8,
        scene: &SceneId,
        (segment, ms): (usize, f64),
        outside: (u64, u64),
        evaluate: impl FnOnce() -> ResolvedScene,
    ) -> Arc<ResolvedScene> {
        let cell = match slot {
            Slot::Displayed => &self.displayed,
            Slot::Document => &self.document,
            Slot::Flat => &self.flat,
        };
        let preview = match slot {
            Slot::Displayed | Slot::Flat => self.preview_revision.get(),
            Slot::Document => 0,
        };
        let key = Key {
            revision: (self.revision.get(), preview),
            source,
            scene: scene.clone(),
            segment,
            ms,
            outside,
        };
        if let Some((cached_key, cached)) = &*cell.borrow()
            && *cached_key == key
        {
            #[cfg(all(debug_assertions, not(feature = "test-counters")))]
            assert_eq!(
                **cached,
                evaluate(),
                "a cached evaluation is stale: something changed without invalidating the cache"
            );
            return cached.clone();
        }
        let fresh = Arc::new(evaluate());
        *cell.borrow_mut() = Some((key, fresh.clone()));
        fresh
    }
}

/// One result derived from what `key` stands for, kept until the key changes. In debug builds
/// every reuse is checked against `compute`, as evaluations are.
pub(crate) struct Memo<K, V>(RefCell<Option<(K, V)>>);

impl<K, V> Default for Memo<K, V> {
    fn default() -> Self {
        Memo(RefCell::new(None))
    }
}

impl<K: PartialEq, V: Clone + PartialEq + std::fmt::Debug> Memo<K, V> {
    pub(crate) fn get(&self, key: K, compute: impl FnOnce() -> V) -> V {
        if let Some((cached_key, cached)) = &*self.0.borrow()
            && *cached_key == key
        {
            #[cfg(all(debug_assertions, not(feature = "test-counters")))]
            assert_eq!(
                *cached,
                compute(),
                "a cached result is stale: what it reads changed without changing its key"
            );
            return cached.clone();
        }
        let fresh = compute();
        *self.0.borrow_mut() = Some((key, fresh.clone()));
        fresh
    }
}
