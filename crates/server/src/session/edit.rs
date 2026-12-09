//! Edit of the console document.

use super::*;

impl Session {
    pub(crate) fn after_change(&mut self, transaction: &Transaction) {
        self.eval_cache.invalidate();
        // A popover's preview shows the document as it was.
        self.dry.preview = None;
        self.dry.grid = None;
        self.autosave.mark(transaction);
        self.components_regenerated(transaction);
        let warnings = std::mem::take(&mut self.live.borrow_mut().warnings);
        for warning in warnings {
            self.notice(crate::protocol::NoticeLevel::Warning, &warning, None);
        }
        self.diagnostics_dirty = true;
        if !self.baking.failures.is_empty() {
            self.baking.failures.clear();
            self.publish_problems();
        }
        self.thumbnails_changed();
        self.settle_current_scene();
        self.publish_state();
        self.request_frame();
        self.present.document_changed(&self.document);
        if transaction
            .ops
            .iter()
            .any(|op| matches!(op, Op::SetProjectSettings { .. }))
        {
            self.refresh_context();
            self.force_full_frame();
            self.present.force_full();
        }
    }

    /// Keeps the current scene valid and the selection free of missing elements.
    pub(super) fn settle_current_scene(&mut self) {
        match self
            .document
            .scenes()
            .iter()
            .position(|s| s.id() == &self.current_scene)
        {
            Some(index) => self.current_index = index,
            None => {
                let index = self.current_index.min(self.document.scenes().len() - 1);
                self.current_scene = self.document.scenes()[index].id().clone();
                self.current_index = index;
                self.selection.clear();
                self.sent.swatches = None;
            }
        }
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        self.selection.retain(|id| scene.element(id).is_some());
        self.timeline.settle(scene);
    }

    pub(crate) fn switch_scene(&mut self, id: SceneId) {
        if id != self.current_scene {
            self.current_scene = id;
            self.selection.clear();
            self.slide_selected = false;
            self.dry = Default::default();
            let scene = self
                .document
                .scene(&self.current_scene)
                .expect("the scene being opened exists");
            self.timeline = Timeline::at_start(scene);
            self.next_tick = None;
            self.sent.swatches = None;
            self.thumbnails_reset();
            self.settle_current_scene();
            let opened = self.current_scene.clone();
            self.update_components_of(&opened);
            self.schedule_stale_check();
        }
    }

    /// Switches to a scene the transaction affected, unless the current one was.
    pub(super) fn follow(&mut self, transaction: &Transaction) {
        let scenes = transaction.scenes();
        if scenes.is_empty() || scenes.contains(&self.current_scene) {
            return;
        }
        if let Some(id) = scenes.iter().find(|id| self.document.scene(id).is_some()) {
            self.switch_scene(id.clone());
        }
    }

    pub(crate) fn undo(&mut self) {
        self.cancel_gesture();
        self.cancel_editor();
        match self.history.undo(Arc::make_mut(&mut self.document)) {
            Ok(Some(transaction)) => {
                self.follow(&transaction);
                self.after_change(&transaction);
            }
            Ok(None) => {}
            Err(error) => self.refuse("undo", error),
        }
    }

    pub(crate) fn redo(&mut self) {
        self.cancel_gesture();
        self.cancel_editor();
        match self.history.redo(Arc::make_mut(&mut self.document)) {
            Ok(Some(transaction)) => {
                self.follow(&transaction);
                self.after_change(&transaction);
            }
            Ok(None) => {}
            Err(error) => self.refuse("redo", error),
        }
    }

    pub(crate) fn delete_selection(&mut self) {
        self.commit_editor();
        if self.selection.is_empty() {
            return;
        }
        let text = format!("{}.delete()", echo::target(&self.selection));
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        // Deleting a group already deletes what is inside it.
        let removed: Vec<ElementId> = self
            .selection
            .iter()
            .filter(|id| {
                !self
                    .selection
                    .iter()
                    .any(|other| other != *id && scene.is_within(id, other))
            })
            .cloned()
            .collect();
        // What reads a deleted element keeps its fallback value and a diagnostic.
        let _ = scene;
        let mut ops: Vec<Op> = Vec::new();
        ops.extend(removed.into_iter().map(|id| Op::RemoveElement {
            scene: self.current_scene.clone(),
            id,
        }));
        match self.commit(ops) {
            Ok(()) => self.echo(text),
            Err(error) => self.refuse("delete_selection", error),
        }
    }

    pub(crate) fn select(&mut self, ids: &[ElementId]) {
        self.commit_editor();
        self.slide_selected = false;
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        self.selection = ids
            .iter()
            .copied()
            .filter(|id| scene.element(id).is_some())
            .collect();
        self.publish_selection();
        self.request_frame();
    }

    /// Selects the slide itself, which clears the element selection (feature 036, FR-016a).
    /// View state: no console command and no undo step.
    pub(crate) fn select_slide(&mut self) {
        self.commit_editor();
        self.selection.clear();
        self.slide_selected = true;
        self.publish_selection();
        self.request_frame();
    }

    /// Sends what a change of selection changes, and nothing else (feature 024, FR-009a).
    pub(crate) fn publish_selection(&mut self) {
        if !self.selection.is_empty() {
            self.slide_selected = false;
        }
        self.send(ServerMessage::Selection {
            selection: self.selection.iter().map(ToString::to_string).collect(),
            slide_selected: self.slide_selected,
        });
        let rows = self.track_rows();
        self.send(ServerMessage::Tracks { rows });
        self.publish_properties();
    }

    pub(crate) fn rename_element(&mut self, id: ElementId, name: Option<String>) {
        // An empty name takes the name away: the element is reached by its ID again.
        let name = name.filter(|n| !n.is_empty());
        if let Some(name) = &name
            && !is_available_for_new_name(name)
        {
            return self.refuse("rename_element", OpError::InvalidName(name.clone()));
        }
        let text = echo::rename_element(&id, name.as_deref());
        let ops = match self
            .document
            .scene(&self.current_scene)
            .map(|scene| match &name {
                Some(name) => fairyflow_core::expr::edit::rename_ops(
                    scene,
                    &fairyflow_core::expr::edit::RenameTarget::Element(id),
                    name,
                ),
                None => fairyflow_core::expr::edit::clear_name_ops(scene, &id),
            }) {
            Some(Ok(ops)) => ops,
            Some(Err(error)) => return self.refuse("rename_element", error),
            None => return self.refuse("rename_element", "unknown scene"),
        };
        match self.commit(ops) {
            Ok(()) => self.echo(text),
            Err(error) => self.refuse("rename_element", error),
        }
    }

    /// The ID the next element of this kind would get in the current scene.
    pub(crate) fn peek_element_id(&self, prefix: &str) -> ElementId {
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        self.id_allocator.peek(scene, prefix)
    }

    pub(crate) fn remember_element_id(&mut self, id: &ElementId) {
        self.id_allocator.remember(&self.current_scene, id);
    }

    // ---- saving ---------------------------------------------------------
}
