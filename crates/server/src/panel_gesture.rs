//! Panel edits in the session: commits run as console commands (research R-01); continuous
//! gestures preview with the editing rules on a copy and commit once (R-02).

use crate::panel::{self, CommandContext};
use crate::protocol::{Change, EditValue, PanelTarget, ServerMessage};
use crate::session::Session;
use fairyflow_core::edit::{MemberValue, SetContext, set_member};
use fairyflow_core::{ElementId, ResolvedScene, Scene};

/// A live preview of one property from the panel.
pub struct PanelGesture {
    pub targets: Vec<ElementId>,
    /// A style instead of elements: such a gesture previews nothing and commits at its end.
    pub target: PanelTarget,
    pub member: String,
    pub value: Option<EditValue>,
    /// The scene as it would be, shown instead of the document's.
    pub preview: Option<Scene>,
    /// The ops of the latest value, before components show their generated output.
    pub ops: Vec<fairyflow_core::Op>,
}

fn ids(targets: &[String]) -> Result<Vec<ElementId>, String> {
    targets
        .iter()
        .map(|t| ElementId::parse(t).map_err(|_| format!("no element with ID {t}")))
        .collect()
}

fn member_value(value: &EditValue) -> MemberValue {
    match value {
        EditValue::Bool(on) => MemberValue::Bool(*on),
        EditValue::Number(v) => MemberValue::Number(*v),
        EditValue::Pair([a, b]) => MemberValue::Pair(*a, *b),
        EditValue::Text(text) | EditValue::Preset { preset: text } => {
            MemberValue::Text(text.clone())
        }
        EditValue::Gradient { gradient } => match crate::panel::fill::gradient_of(gradient) {
            Ok(gradient) => MemberValue::Gradient(gradient),
            Err(_) => MemberValue::Null,
        },
        EditValue::Mode { .. } | EditValue::Null(_) => MemberValue::Null,
    }
}

impl Session {
    fn panel_context<'a>(
        &'a self,
        scene: &'a Scene,
        resolved: &'a ResolvedScene,
    ) -> CommandContext<'a> {
        let (width, height) = self.document.settings().resolution;
        CommandContext {
            scene,
            resolved,
            settings: self.document.settings(),
            resolution: (f64::from(width), f64::from(height)),
            playhead: (self.timeline.index(), self.timeline.ms()),
        }
    }

    pub(crate) fn property_error(&mut self, request: u32, text: impl Into<String>) {
        self.send(ServerMessage::PropertyError {
            request,
            text: text.into(),
        });
    }

    /// Runs a change of a style from the Styles view as its console command.
    fn style_edit(&mut self, request: u32, name: &str, change: &Change) {
        match panel::style_command(self.document.settings(), name, change) {
            // A change that changes nothing, such as choosing the mode a fill has.
            Ok(command) if command.is_empty() => {
                self.send(ServerMessage::PropertyApplied { request })
            }
            Ok(command) => {
                // The view follows its style to the new name.
                if let Change::RenameStyle { name: new } = change {
                    self.style_rename = Some((name.to_string(), new.trim().to_string()));
                }
                let busy = self.console_stuck();
                self.console_run_panel(command, request);
                if !busy {
                    self.publish_console_state_for_panel();
                }
            }
            Err(text) => self.property_error(request, text),
        }
    }

    pub(crate) fn panel_edit(
        &mut self,
        request: u32,
        targets: &[String],
        target: &PanelTarget,
        change: &Change,
    ) {
        if let PanelTarget::Style { name } = target {
            return self.style_edit(request, name, change);
        }
        // The slide's own variables: the target is `slide`.
        if let (
            [target],
            Change::Variable {
                action,
                name,
                ty,
                text,
            },
        ) = (targets, change)
            && target == "slide"
        {
            return match panel::variable_command(
                "slide",
                action,
                name,
                ty.as_deref(),
                text.as_deref(),
                (self.timeline.index(), self.timeline.ms()),
            ) {
                Ok(command) => {
                    let busy = self.console_stuck();
                    self.console_run_panel(command, request);
                    if !busy {
                        self.publish_console_state_for_panel();
                    }
                }
                Err(text) => self.property_error(request, text),
            };
        }
        // The slide camera: the target is `scene`.
        if let [target] = targets
            && target == "scene"
        {
            let scene = self.current().clone();
            let resolved = self.resolved_document();
            return match panel::slide_command(&self.panel_context(&scene, &resolved), change) {
                Ok(command) => {
                    let busy = self.console_stuck();
                    self.console_run_panel(command, request);
                    if !busy {
                        self.publish_console_state_for_panel();
                    }
                }
                Err(text) => self.property_error(request, text),
            };
        }
        let targets = match ids(targets) {
            Ok(targets) => targets,
            Err(text) => return self.property_error(request, text),
        };
        let scene = self.current().clone();
        let resolved = self.resolved_document();
        let text = panel::command(&self.panel_context(&scene, &resolved), &targets, change);
        match text {
            // An edit that changes nothing, such as choosing the mode a fill has.
            Ok(text) if text.is_empty() => self.send(ServerMessage::PropertyApplied { request }),
            Ok(text) => {
                let busy = self.console_stuck();
                self.console_run_panel(text, request);
                // Shown at once with the same editing rules; the console's result replaces it
                // (research R-14).
                if !busy
                    && let Change::Set { member, value } = change
                    && let Some((scene, _)) = self.panel_preview(&targets, member, value, &resolved)
                {
                    self.eval_cache.preview_changed();
                    self.panel_pending = Some(scene);
                    self.request_frame();
                }
                if !busy {
                    self.publish_console_state_for_panel();
                }
            }
            Err(text) => self.property_error(request, text),
        }
    }

    /// The scene with a panel value previewed, and the ops that make it. The same core
    /// function that the commit's rules come from sets the member; a target that cannot take
    /// the value is left out and the others are still previewed (FR-013).
    fn panel_preview(
        &self,
        targets: &[ElementId],
        member: &str,
        value: &EditValue,
        resolved: &ResolvedScene,
    ) -> Option<(Scene, Vec<fairyflow_core::Op>)> {
        let scene = self.current();
        let member = fairyflow_core::edit::member_name(member)?;
        let context = SetContext {
            playhead: (self.timeline.index(), self.timeline.ms()),
            record: self.timeline.record,
            settings: self.document.settings(),
            resolved: Some(resolved),
            preview: true,
        };
        let outcome = set_member(scene, targets, member, &member_value(value), &context).ok()?;
        // A component shows the last output its generator gave, and the generator is asked for
        // this value without the drag waiting for it (feature 024).
        let shown = self.live_preview_ops(outcome.edit.ops.clone(), self.panel_gesture.is_some());
        // Only the edited scene is copied, not the whole document (FR-006).
        let previewed = self.document.preview_scene(scene.id(), &shown).ok()?;
        // A color name the project doesn't have is refused, as the commit refuses it.
        if previewed
            .unknown_color(&self.document.settings().constants)
            .is_some()
        {
            return None;
        }
        Some((previewed, outcome.edit.ops))
    }

    pub(crate) fn panel_gesture_begin(
        &mut self,
        targets: &[String],
        target: PanelTarget,
        member: String,
    ) {
        let Ok(targets) = ids(targets) else {
            return;
        };
        if self.console_busy() || self.timeline.is_playing() {
            return;
        }
        self.begin_live_drag();
        self.panel_gesture = Some(PanelGesture {
            targets,
            target,
            member,
            value: None,
            preview: None,
            ops: Vec::new(),
        });
    }

    pub(crate) fn panel_gesture_update(&mut self, value: EditValue) {
        let Some(gesture) = &self.panel_gesture else {
            return;
        };
        let (targets, member) = (gesture.targets.clone(), gesture.member.clone());
        if gesture.target != PanelTarget::Selection {
            if let Some(gesture) = &mut self.panel_gesture {
                gesture.value = Some(value);
            }
            return;
        }
        let resolved = self.resolved_document();
        let preview = self.panel_preview(&targets, &member, &value, &resolved);
        if let Some(gesture) = &mut self.panel_gesture {
            gesture.value = Some(value);
            if let Some((scene, ops)) = preview {
                self.eval_cache.preview_changed();
                gesture.preview = Some(scene);
                gesture.ops = ops;
            }
        }
        self.request_frame();
    }

    pub(crate) fn panel_gesture_end(&mut self, request: u32) {
        let Some(gesture) = self.panel_gesture.take() else {
            return;
        };
        // The commit regenerates from the final value itself, and reports a failure once.
        let _ = self.end_live_drag();
        self.request_frame();
        let Some(value) = gesture.value else {
            return;
        };
        let change = Change::Set {
            member: gesture.member,
            value,
        };
        let targets: Vec<String> = gesture.targets.iter().map(ToString::to_string).collect();
        self.panel_edit(request, &targets, &gesture.target, &change);
    }

    pub(crate) fn panel_gesture_cancel(&mut self) {
        if self.panel_gesture.take().is_some() {
            let _ = self.end_live_drag();
            self.request_frame();
        }
    }

    pub(crate) fn go_property_key(&mut self, id: ElementId, member: &str, forward: bool) {
        let Some(properties) = panel::key_properties(member) else {
            return;
        };
        let scene = self.current().clone();
        let Some(element) = scene.element(&id) else {
            return;
        };
        let order: std::collections::HashMap<_, _> = scene
            .segments()
            .iter()
            .enumerate()
            .map(|(i, s)| (*s.id(), i))
            .collect();
        let mut times: Vec<(usize, u32)> = properties
            .iter()
            .filter_map(|p| element.track(*p))
            .flatten()
            .filter_map(|key| order.get(&key.seg).map(|i| (*i, key.at)))
            .collect();
        times.sort_unstable();
        times.dedup();
        let now = (self.timeline.index(), self.timeline.ms());
        let here = |i: usize, at: u32| i == now.0 && (f64::from(at) - now.1).abs() < 0.5;
        let next = if forward {
            times
                .iter()
                .find(|(i, at)| (*i, f64::from(*at)) > now && !here(*i, *at))
                .or_else(|| times.first())
        } else {
            times
                .iter()
                .rev()
                .find(|(i, at)| (*i, f64::from(*at)) < now && !here(*i, *at))
                .or_else(|| times.last())
        };
        if let Some(&(index, at)) = next {
            self.timeline.seek(&scene, index, f64::from(at));
            self.publish_state();
            self.request_frame();
        }
    }
}
