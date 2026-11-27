//! Publish of the console document.

use super::*;

impl Session {
    pub(crate) fn publish_state(&mut self) {
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let segment = self.timeline.index();
        let tree = scene
            .elements()
            .iter()
            .map(|e| {
                let editors = &self.document.settings().editors;
                tree_row(scene, e, segment, true, false, editors)
            })
            .collect();
        let durations = scene.durations();
        let segments = scene
            .segments()
            .iter()
            .zip(&durations)
            .map(|(s, duration)| SegmentRow {
                id: s.id().to_string(),
                cue: s.cue().map(str::to_string),
                duration_ms: *duration,
            })
            .collect();
        let rows = self.track_rows();
        let (width, height) = self.document.settings().resolution;
        // The folder doesn't change while the editor runs, so it is looked up once.
        let project_name = self
            .project_name
            .get_or_init(|| {
                self.files
                    .root()
                    .canonicalize()
                    .ok()
                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                    .unwrap_or_default()
            })
            .clone();
        let message = ServerMessage::State {
            project_name,
            scenes: self
                .document
                .scenes()
                .iter()
                .map(|s| SceneRow {
                    id: s.id().to_string(),
                    name: s.name().to_string(),
                })
                .collect(),
            current_scene: self.current_scene.to_string(),
            tree,
            selection: self.selection.iter().map(ToString::to_string).collect(),
            resolution: [width, height],
            can_undo: self.history.can_undo(),
            can_redo: self.history.can_redo(),
            node_edit: self
                .shape_editing
                .node_edit
                .as_ref()
                .map(|n| n.id.to_string()),
            segments,
            current_segment: segment as u32,
            record: self.timeline.record,
            palette: self
                .document
                .settings()
                .colors
                .iter()
                .map(|(name, color)| crate::protocol::PaletteEntry {
                    name: name.clone(),
                    color: color.to_string(),
                })
                .collect(),
            generators: self.generators.names(),
        };
        self.send(message);
        self.send(ServerMessage::Tracks { rows });
        self.watched.sync(&self.document, &self.context);
        self.publish_files();
        self.publish_properties();
    }

    /// The tag, or the line of a code element, at a point on the slide, as a console expression.
    pub(super) fn part_at(
        &self,
        resolved: &ResolvedScene,
        id: &ElementId,
        x: f64,
        y: f64,
    ) -> Option<String> {
        use ff2_core::model::Part;
        let inside =
            |b: ff2_core::eval::Bounds| x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h;
        let metrics = resolved.text_metrics.get(id)?;
        for tag in &metrics.tags {
            if resolved
                .part_bounds(id, &Part::Tag(tag.name.clone()))
                .is_some_and(inside)
            {
                return Some(format!("{id}.tag({})", crate::python::literal(&tag.name)));
            }
        }
        let is_code = self
            .current()
            .element(id)
            .is_some_and(|e| matches!(e.kind(), ff2_core::model::ElementKind::Code(_)));
        if is_code {
            for line in 1..=metrics.lines.len() as u32 {
                if resolved
                    .part_bounds(id, &Part::Lines(line, line))
                    .is_some_and(inside)
                {
                    return Some(format!("{id}.line({line})"));
                }
            }
        }
        None
    }

    /// Sends what the properties panel shows, if it changed.
    pub(crate) fn publish_properties(&mut self) {
        let resolved = self.resolved();
        self.publish_properties_with(&resolved);
        self.publish_swatches_with(&resolved);
    }

    /// Sends the tree's swatches, if they changed. Not while playing: they settle when the
    /// playhead stops (feature 026, FR-005).
    pub(super) fn publish_swatches_with(&mut self, resolved: &ResolvedScene) {
        if self.timeline.is_playing() {
            return;
        }
        let swatches = crate::swatches::swatches(resolved, self.document.settings());
        if self.sent_swatches.as_ref() != Some(&swatches) {
            self.sent_swatches = Some(swatches.clone());
            self.send(ServerMessage::Swatches { swatches });
        }
    }

    pub(super) fn publish_properties_with(&mut self, resolved: &ResolvedScene) {
        let (width, height) = self.document.settings().resolution;
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        // The selected component's parameters at the playhead (feature 023).
        let inputs = match self.selection.as_slice() {
            [id] if scene
                .element(id)
                .is_some_and(|e| matches!(e.kind(), ff2_core::ElementKind::Component(_))) =>
            {
                ff2_core::eval::component_inputs(
                    scene,
                    self.document.settings(),
                    self.timeline.index(),
                    self.timeline.ms(),
                    &*self.context,
                    &*self.calls,
                    &self.document.place_for(scene),
                    id,
                )
            }
            _ => None,
        };
        let view = crate::properties::panel_view(&crate::properties::PanelInput {
            scene,
            resolved,
            selection: &self.selection,
            playhead: (self.timeline.index(), self.timeline.ms()),
            resolution: (f64::from(width), f64::from(height)),
            playing: self.timeline.is_playing(),
            busy: self.console_busy(),
            colors: &self.document.settings().colors,
            calls: &*self.calls,
            generators: &*self.generators,
            stale: self.stale_marks(),
            component_inputs: inputs.as_ref(),
        });
        if self.sent_properties.as_ref() != Some(&view) {
            self.sent_properties = Some(view.clone());
            self.send(ServerMessage::Properties {
                view: Box::new(view),
            });
        }
    }

    /// Sends the file status and problem list, where they changed.
    pub(crate) fn publish_files(&mut self) {
        if let Some(files) = self.watched.changed_rows() {
            self.send(ServerMessage::FileStatus { files });
        }
        self.publish_problems();
    }

    /// The scene and first element that use a file, preferring the current scene.
    pub(super) fn element_using(&self, path: &str) -> Option<(SceneId, ElementId)> {
        let current = self.document.scene(&self.current_scene).into_iter();
        let others = self
            .document
            .scenes()
            .iter()
            .filter(|s| s.id() != &self.current_scene);
        for scene in current.chain(others) {
            let mut found = None;
            scene.walk(&mut |element| {
                if found.is_none()
                    && matches!(element.kind(), ff2_core::model::ElementKind::Image(i) if i.path() == path)
                {
                    found = Some(*element.id());
                }
            });
            if let Some(id) = found {
                return Some((scene.id().clone(), id));
            }
        }
        None
    }

    /// Records that files cannot be watched, so the author knows saves will not reload.
    pub fn set_watch_problem(&mut self, error: impl std::fmt::Display) {
        self.watch_problem = Some(format!(
            "Files cannot be watched, so saved images and edited project files will not reload until the editor is restarted: {error}"
        ));
        self.publish_problems();
    }

    pub(crate) fn publish_problems(&mut self) {
        use crate::protocol::Problem;
        let mut items = Vec::new();
        if let Some(problem) = &self.watch_problem {
            items.push(Problem {
                text: problem.clone(),
                element: None,
                scene: None,
            });
        }
        let mut file_paths = HashSet::new();
        let file_problems: Vec<(String, String)> = self
            .watched
            .iter()
            .filter_map(|(_, f)| {
                f.problem()
                    .map(|p| (f.path.clone(), format!("{}: {p}", f.name())))
            })
            .collect();
        for (path, text) in file_problems {
            let using = self.element_using(&path);
            items.push(Problem {
                text,
                element: using.as_ref().map(|(_, id)| id.to_string()),
                scene: using.map(|(scene, _)| scene.to_string()),
            });
            file_paths.insert(path);
        }
        for diagnostic in &self.scene_diagnostics {
            if let Diagnostic::MissingImage { path, .. } = diagnostic
                && file_paths.contains(path)
            {
                continue;
            }
            let element = match diagnostic {
                Diagnostic::MissingImage { path, .. } => {
                    self.element_using(path).map(|(_, id)| id.to_string())
                }
                other => other.element().map(ToString::to_string),
            };
            let item = Problem {
                text: diagnostic.to_string(),
                element,
                scene: Some(self.current_scene.to_string()),
            };
            if !items.contains(&item) {
                items.push(item);
            }
        }
        for failure in &self.baking.failures {
            if !items.contains(failure) {
                items.push(failure.clone());
            }
        }
        if self.sent_problems.as_ref() != Some(&items) {
            self.sent_problems = Some(items.clone());
            self.send(ServerMessage::Problems { items });
        }
    }
}
