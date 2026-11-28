//! Layout actions and popover dry runs in the session (research R-01, R-12).

use crate::console::GuiAfter;
use crate::layout_actions;
use crate::protocol::{BirthBadge, ElementBounds, LayoutAction, OverlayGrid, ServerMessage};
use crate::session::Session;
use fairyflow_core::{ElementId, Op, Scene};

/// The open popover's latest dry run.
#[derive(Default)]
pub(crate) struct DryRunView {
    /// The latest request; older answers are ignored.
    pub seq: u32,
    pub action: Option<LayoutAction>,
    pub preview: Option<Scene>,
    pub grid: Option<OverlayGrid>,
}

/// Request IDs the server makes for its own GUI commands, away from the browser's.
pub(crate) const SERVER_REQUESTS: u32 = u32::MAX / 2;

impl Session {
    /// Runs a layout action as a console command, answered like a panel edit.
    pub(crate) fn layout_action(&mut self, request: u32, action: &LayoutAction) {
        if let LayoutAction::AddItem { group } = action
            && self.add_text_item(group)
        {
            return self.send(ServerMessage::PropertyApplied { request });
        }
        if let LayoutAction::Component { generator } = action {
            return self.place_component(request, generator.as_deref());
        }
        let scene = self.current().clone();
        let resolved = self.resolved_document();
        let text = match layout_actions::command(&scene, &resolved, action) {
            Ok(text) => text,
            Err(text) => return self.property_error(request, text),
        };
        let notice = self.layout_notice(&scene, action);
        let select_created = matches!(action, LayoutAction::InsertRun { .. });
        self.dry_run_clear();
        self.run_gui_command(
            text,
            request,
            GuiAfter {
                notice,
                select_created,
                ..GuiAfter::default()
            },
        );
    }

    /// The Component palette command: places a component of `generator` at a default size in
    /// the middle of the slide, as `Component(...)` in the console (FR-002).
    fn place_component(&mut self, request: u32, generator: Option<&str>) {
        let names = self.generators.names();
        let name = match (generator, names.as_slice()) {
            (Some(name), _) => name.to_string(),
            (None, [one]) => one.clone(),
            (None, []) => {
                return self.property_error(
                    request,
                    "No component generators are registered. Add one with @ff.component in prologue.py."
                        .to_string(),
                );
            }
            (None, many) => {
                return self.property_error(
                    request,
                    format!(
                        "Several generators are registered ({}). Run Component(name) in the console.",
                        many.join(", ")
                    ),
                );
            }
        };
        let (width, height) = self.document.settings().resolution;
        let (w, h) = (400.0, 300.0);
        let text = format!(
            "Component({}, x={}, y={}, w={}, h={})",
            crate::python::literal(&name),
            crate::panel::number((f64::from(width) - w) / 2.0),
            crate::panel::number((f64::from(height) - h) / 2.0),
            crate::panel::number(w),
            crate::panel::number(h),
        );
        self.dry_run_clear();
        self.run_gui_command(
            text,
            request,
            GuiAfter {
                select_created: true,
                ..GuiAfter::default()
            },
        );
    }

    /// "+ item" for text and code: a pending editor in the row or column, committed as
    /// `group.add_item("…")` when it closes (FR-013, research R-04). False for other kinds.
    fn add_text_item(&mut self, group: &str) -> bool {
        let Ok(group_id) = ElementId::parse(group) else {
            return false;
        };
        let scene = self.current().clone();
        let Some(run) = scene.element(&group_id) else {
            return false;
        };
        // Like the last child, empty. An empty group has nothing to copy.
        let kind = match run.children().last().map(|c| c.kind()) {
            None => return false,
            Some(fairyflow_core::ElementKind::Text(text)) => {
                fairyflow_core::ElementKind::Text(text.with_markup(""))
            }
            Some(fairyflow_core::ElementKind::Code(code)) => {
                fairyflow_core::ElementKind::Code(code.with_source(""))
            }
            Some(_) => return false,
        };
        let resolved = self.resolved_document();
        let at = crate::layout_overlay::layout_overlay(&scene, &resolved, &group_id)
            .and_then(|o| o.add_item)
            .unwrap_or([0.0, 0.0]);
        let height = match &kind {
            fairyflow_core::ElementKind::Code(code) => code.size().to_f64(),
            fairyflow_core::ElementKind::Text(text) => text.size().to_f64(),
            _ => 0.0,
        };
        let pending = crate::editor::PendingElement {
            placement: fairyflow_core::Placement::Auto { align: None },
            parent: Some(group_id),
            index: run.children().len(),
            commit: crate::editor::PendingCommit::Console {
                prefix: format!("{group_id}.add_item"),
                error_at: group_id,
            },
            caret: [at[0], at[1], height],
        };
        self.open_pending_editor(kind, pending);
        true
    }

    /// Runs GUI-built console text with what to do afterwards.
    pub(crate) fn run_gui_command(&mut self, text: String, request: u32, after: GuiAfter) {
        let busy = self.console_stuck();
        self.console_run_panel(text, request);
        if !busy {
            self.console.gui_after = Some(after);
            self.publish_console_state_for_panel();
        }
    }

    /// A request ID for a command the server starts itself.
    pub(crate) fn server_request(&mut self) -> u32 {
        self.next_server_request = self.next_server_request.wrapping_add(1);
        SERVER_REQUESTS.wrapping_add(self.next_server_request)
    }

    /// The "position binding removed" notice a wrap or a grid of a selection shows (FR-017).
    fn layout_notice(&self, scene: &Scene, action: &LayoutAction) -> Option<String> {
        let ids: Vec<ElementId> = match action {
            LayoutAction::Wrap { ids, .. } => ids,
            LayoutAction::Grid {
                targets, source, ..
            } if source == "selection" => targets,
            _ => return None,
        }
        .iter()
        .filter_map(|text| ElementId::parse(text).ok())
        .collect();
        layout_actions::relation_notice_targets(scene, &ids)
            .then(|| "position binding removed".to_string())
    }

    pub(crate) fn dry_run(&mut self, seq: u32, action: &LayoutAction) {
        let scene = self.current().clone();
        let resolved = self.resolved_document();
        self.dry.seq = seq;
        self.dry.action = Some(action.clone());
        match layout_actions::command(&scene, &resolved, action) {
            Ok(text) => self.console_dry_run(u64::from(seq), text),
            Err(error) => self.send(ServerMessage::DryRunResult {
                seq,
                error: Some(error),
                births: Vec::new(),
                cells: Vec::new(),
                extra_rows: 0,
            }),
        }
    }

    pub(crate) fn dry_run_clear(&mut self) {
        let had = self.dry.preview.is_some() || self.dry.grid.is_some();
        self.dry = DryRunView {
            seq: self.dry.seq,
            ..DryRunView::default()
        };
        if had {
            self.request_frame();
        }
    }

    /// Shows a finished dry run: its scene as the frame, the births as badges and the cells
    /// as outlines.
    pub(crate) fn dry_run_finished(&mut self, seq: u64, result: Result<Vec<Op>, String>) {
        if seq != u64::from(self.dry.seq) {
            return;
        }
        let Some(action) = self.dry.action.clone() else {
            return;
        };
        let seq = self.dry.seq;
        let ops = match result {
            Ok(ops) => ops,
            Err(error) => {
                self.dry.preview = None;
                self.dry.grid = None;
                self.request_frame();
                return self.send(ServerMessage::DryRunResult {
                    seq,
                    error: Some(error.lines().last().unwrap_or("Error").to_string()),
                    births: Vec::new(),
                    cells: Vec::new(),
                    extra_rows: 0,
                });
            }
        };
        let preview = match self.document.preview_scene(&self.current_scene, &ops) {
            Ok(preview) => preview,
            Err(error) => {
                return self.send(ServerMessage::DryRunResult {
                    seq,
                    error: Some(error.to_string()),
                    births: Vec::new(),
                    cells: Vec::new(),
                    extra_rows: 0,
                });
            }
        };
        let resolved = fairyflow_core::evaluate_with(
            &preview,
            self.document.settings(),
            self.timeline.index(),
            self.timeline.ms(),
            &*self.context,
            &self.calls_for(&self.current_scene),
            &self.document.place_for(&preview),
        );
        let births = births(&preview, &resolved, &ops);
        let mut moved: Vec<ElementId> = Vec::new();
        for op in &ops {
            let id = match op {
                Op::SetPlacement { id, .. } => *id,
                Op::InsertElement { element, .. } => *element.id(),
                _ => continue,
            };
            if !moved.contains(&id) {
                moved.push(id);
            }
        }
        let cells: Vec<ElementBounds> = match action {
            LayoutAction::Grid { .. } => moved
                .iter()
                .filter_map(|id| {
                    resolved.bounds_of(id).map(|b| ElementBounds {
                        id: id.to_string(),
                        x: b.x,
                        y: b.y,
                        w: b.w,
                        h: b.h,
                    })
                })
                .collect(),
            _ => Vec::new(),
        };
        self.dry.grid = match &action {
            LayoutAction::Grid { at, .. } => Some(OverlayGrid {
                cells: cells.clone(),
                origin: *at,
            }),
            _ => None,
        };
        self.eval_cache.preview_changed();
        self.dry.preview = Some(preview);
        self.request_frame();
        self.send(ServerMessage::DryRunResult {
            seq,
            error: None,
            births,
            cells,
            extra_rows: layout_actions::extra_rows(&action),
        });
    }

    /// The grid preview's cells for the overlay.
    pub(crate) fn dry_run_grid(&self) -> Option<OverlayGrid> {
        self.dry.grid.clone()
    }
}

/// The birth segment, counted from 1, of each element a dry run gives a lifetime.
fn births(
    preview: &Scene,
    resolved: &fairyflow_core::ResolvedScene,
    ops: &[Op],
) -> Vec<BirthBadge> {
    let mut badges: Vec<BirthBadge> = Vec::new();
    for op in ops {
        if let Op::SetLifetime { id, lifetime, .. } = op {
            let segment = lifetime
                .from
                .as_ref()
                .and_then(|from| preview.segment_index(from))
                .map_or(1, |index| index as u32 + 1);
            let (x, y) = resolved
                .bounds_of(id)
                .map_or((0.0, 0.0), |b| (b.x + b.w, b.y));
            badges.retain(|b| b.id != id.to_string());
            badges.push(BirthBadge {
                id: id.to_string(),
                segment,
                x,
                y,
            });
        }
    }
    badges
}
