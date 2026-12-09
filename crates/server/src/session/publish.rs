//! Publish of the console document.

use super::*;
use crate::sent::changed;

impl Session {
    pub(crate) fn publish_state(&mut self) {
        if !self.selection.is_empty() {
            self.slide_selected = false;
        }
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
        let idle = scene.idle_tails();
        let segments = scene
            .segments()
            .iter()
            .zip(durations.iter().zip(&idle))
            .map(|(s, (duration, idle))| SegmentRow {
                id: s.id().to_string(),
                cue: s.cue().map(str::to_string),
                duration_ms: *duration,
                idle_from_ms: idle.map(|(from, _)| from),
            })
            .collect();
        let rows = self.track_rows();
        let (width, height) = self.document.settings().resolution;
        let project_name = self.project_name().to_string();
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
            slide_selected: self.slide_selected,
            view_mode: self.view_mode,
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
                .color_constants()
                .map(|(name, color)| crate::protocol::PaletteEntry {
                    name: name.to_string(),
                    color: color.to_string(),
                })
                .collect(),
            generators: self.generators.names(),
        };
        self.send(message);
        self.send(ServerMessage::Tracks { rows });
        self.publish_tool_styles();
        self.publish_styles();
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
        use fairyflow_core::model::Part;
        let inside = |b: fairyflow_core::eval::Bounds| {
            x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h
        };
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
            .is_some_and(|e| matches!(e.kind(), fairyflow_core::model::ElementKind::Code(_)));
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

    /// Sends the styles the Styles view lists and the selected one's rows, where they changed.
    pub(crate) fn publish_styles(&mut self) {
        let settings = self.document.settings();
        if let Some((old, new)) = &self.style_rename
            && self.selected_style.as_ref() == Some(old)
            && settings.style(old).is_none()
            && settings.style(new).is_some()
        {
            self.selected_style = Some(new.clone());
            self.style_rename = None;
        }
        let styles = crate::properties::style_summaries(settings, self.document.scenes());
        if changed(&mut self.sent.styles, &styles) {
            self.send(ServerMessage::Styles { styles });
        }
        self.publish_style_rows();
    }

    /// Sends what the Styles view shows of its selected style, if it changed.
    pub(crate) fn publish_style_rows(&mut self) {
        let read_only = self.timeline.is_playing() || self.console_busy();
        let view = self.selected_style.as_deref().and_then(|name| {
            crate::properties::style_view(
                self.document.settings(),
                self.document.scenes(),
                name,
                read_only,
            )
            .map(Box::new)
        });
        if changed(&mut self.sent.style_rows, &view) {
            self.send(ServerMessage::StyleRows { view });
        }
    }

    /// Chooses the style the Styles view shows.
    pub(super) fn select_style(&mut self, name: Option<String>) {
        self.selected_style = name;
        self.style_rename = None;
        self.publish_style_rows();
    }

    /// Forgets the choice of a style that no longer exists, and sends the tools' styles if they
    /// changed.
    pub(crate) fn publish_tool_styles(&mut self) {
        let settings = self.document.settings();
        self.tool_styles
            .retain(|_, name| settings.style(name).is_some());
        if changed(&mut self.sent.tool_styles, &self.tool_styles) {
            self.send(ServerMessage::ToolStyles {
                styles: self.tool_styles.clone(),
            });
        }
    }

    /// Sets or clears the style a creation tool gives new elements.
    pub(super) fn set_tool_style(&mut self, tool: crate::protocol::Tool, style: Option<String>) {
        match style {
            Some(name) => self.tool_styles.insert(tool, name),
            None => self.tool_styles.remove(&tool),
        };
        self.publish_tool_styles();
    }

    /// The style `tool` gives new elements; `None` for the built-in style of what it makes.
    pub(crate) fn tool_style(&self, tool: crate::protocol::Tool) -> Option<&str> {
        self.tool_styles
            .get(&tool)
            .map(String::as_str)
            .filter(|name| self.document.settings().style(name).is_some())
    }

    /// Sends what the properties panel shows, if it changed.
    pub(crate) fn publish_properties(&mut self) {
        let resolved = self.resolved();
        self.publish_properties_with(&resolved);
        self.publish_swatches_with(&resolved);
        self.publish_style_rows();
    }

    /// Sends the tree's swatches, if they changed. Not while playing: they settle when the
    /// playhead stops (feature 026, FR-005).
    pub(super) fn publish_swatches_with(&mut self, resolved: &ResolvedScene) {
        if self.timeline.is_playing() {
            return;
        }
        let swatches = crate::swatches::swatches(resolved, self.document.settings());
        if changed(&mut self.sent.swatches, &swatches) {
            self.send(ServerMessage::Swatches { swatches });
        }
    }

    pub(super) fn publish_properties_with(&mut self, resolved: &ResolvedScene) {
        if !self.selection.is_empty() {
            self.slide_selected = false;
        }
        let (width, height) = self.document.settings().resolution;
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        // The selected component's parameters at the playhead (feature 023).
        let inputs = match self.selection.as_slice() {
            [id] if scene
                .element(id)
                .is_some_and(|e| matches!(e.kind(), fairyflow_core::ElementKind::Component(_))) =>
            {
                let at = (self.timeline.index(), self.timeline.ms());
                let key = (
                    self.eval_cache.scene_revision(0, scene.id()),
                    at,
                    self.outside_inputs(),
                    *id,
                );
                self.component_inputs.get(key, || {
                    fairyflow_core::eval::component_inputs(
                        scene,
                        self.document.settings(),
                        at.0,
                        at.1,
                        &*self.context,
                        &*self.calls,
                        &self.document.place_for(scene),
                        id,
                    )
                })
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
            settings: self.document.settings(),
            calls: &*self.calls,
            generators: &*self.generators,
            stale: self.stale_marks(),
            component_inputs: inputs.as_ref(),
            slide_selected: self.slide_selected,
        });
        if changed(&mut self.sent.properties, &view) {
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
                    && matches!(element.kind(), fairyflow_core::model::ElementKind::Image(i) if i.path() == path)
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
        let text = format!(
            "Files cannot be watched, so saved images and edited project files will not reload until the editor is restarted: {error}"
        );
        self.problem(&text);
        self.watch_problem = Some(text);
        self.publish_problems();
    }

    /// Whether saved files go unnoticed.
    pub(crate) fn cannot_watch(&self) -> bool {
        self.watch_problem.is_some()
    }

    /// The project folder's name, empty for a root folder.
    pub(crate) fn project_name(&self) -> &str {
        // The folder doesn't change while the editor runs, so it is looked up once.
        self.project_name.get_or_init(|| {
            self.files
                .root()
                .canonicalize()
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_default()
        })
    }

    pub(crate) fn publish_problems(&mut self) {
        use crate::protocol::Problem;
        let mut items = Vec::new();
        if let Some(problem) = &self.watch_problem {
            items.push(Problem {
                text: problem.clone(),
                element: None,
                scene: None,
                location: None,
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
                location: None,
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
            let text = diagnostic.to_string();
            let item = Problem {
                location: crate::code_reload::location_in(&text),
                text,
                element,
                scene: Some(self.current_scene.to_string()),
            };
            if !items.contains(&item) {
                items.push(item);
            }
        }
        for problem in fairyflow_core::style::problems(self.document.settings()) {
            items.push(Problem {
                text: format!("project.toml: {problem}"),
                element: None,
                scene: None,
                location: None,
            });
        }
        for failure in &self.baking.failures {
            if !items.contains(failure) {
                items.push(failure.clone());
            }
        }
        if changed(&mut self.sent.problems, &items) {
            self.send(ServerMessage::Problems { items });
        }
    }
}
