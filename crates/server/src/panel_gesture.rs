//! Panel edits in the session: commits run as console commands (research R-01); continuous
//! gestures preview with the editing rules on a copy and commit once (R-02).

use crate::panel::{self, CommandContext};
use crate::protocol::{Change, EditValue, ServerMessage};
use crate::session::Session;
use ff2_core::model::{Element, ElementKind, Group};
use ff2_core::timeline::{EditContext, edit_properties, value_at};
use ff2_core::track::{Property, Value};
use ff2_core::{Coord, ElementId, Op, Ratio, ResolvedScene, Scene};

/// A live preview of one property from the panel.
pub struct PanelGesture {
    pub targets: Vec<ElementId>,
    pub member: String,
    pub value: Option<EditValue>,
    /// The scene as it would be, shown instead of the document's.
    pub preview: Option<Scene>,
}

fn ids(targets: &[String]) -> Result<Vec<ElementId>, String> {
    targets
        .iter()
        .map(|t| ElementId::parse(t).map_err(|_| format!("no element with ID {t}")))
        .collect()
}

fn number_of(value: &EditValue) -> Option<f64> {
    match value {
        EditValue::Number(v) if v.is_finite() => Some(*v),
        EditValue::Text(text) => text.trim().parse::<f64>().ok().filter(|v| v.is_finite()),
        _ => None,
    }
}

fn ratio(value: f64) -> Option<Value> {
    Ratio::from_f64(value).ok().map(Value::Number)
}

/// The tracked properties a panel member edits, with their values, for the editing rules.
fn track_edits(
    scene: &Scene,
    resolved: &ResolvedScene,
    at: (usize, f64),
    element: &Element,
    member: &str,
    value: &EditValue,
) -> Option<Vec<(Property, Value)>> {
    let id = element.id();
    match member {
        "x" | "y" => {
            let target = number_of(value)?;
            let now = resolved.get(id)?.slide_position();
            let (dx, dy) = if member == "x" {
                (target - now.0, 0.0)
            } else {
                (0.0, target - now.1)
            };
            let (local_dx, local_dy) = resolved.delta_to_parent(id, dx, dy);
            let stored = |p| {
                value_at(scene, element, p, at, &[])
                    .as_number()
                    .unwrap_or_default()
            };
            let mut edits = Vec::new();
            if local_dx != 0.0 || member == "x" {
                edits.push((Property::X, ratio(stored(Property::X) + local_dx)?));
            }
            if local_dy != 0.0 || member == "y" {
                edits.push((Property::Y, ratio(stored(Property::Y) + local_dy)?));
            }
            Some(edits)
        }
        "rotation" => Some(vec![(Property::Rotation, ratio(number_of(value)?)?)]),
        "opacity" => Some(vec![(Property::Opacity, ratio(number_of(value)?)?)]),
        "scale" => {
            let (sx, sy) = match value {
                EditValue::Pair([a, b]) => (*a, *b),
                other => {
                    let v = number_of(other)?;
                    (v, v)
                }
            };
            Some(vec![
                (Property::ScaleX, ratio(sx)?),
                (Property::ScaleY, ratio(sy)?),
            ])
        }
        "fill" | "stroke_color" => {
            let EditValue::Text(text) = value else {
                return None;
            };
            let color = ff2_core::ColorRef::parse(text.trim()).ok()?;
            let property = if member == "fill" {
                Property::Fill
            } else {
                Property::StrokeColor
            };
            Some(vec![(property, Value::Color(color))])
        }
        "stroke_width" => Some(vec![(Property::StrokeWidth, ratio(number_of(value)?)?)]),
        "w" | "h" if matches!(element.kind(), ElementKind::Group(_)) => {
            let property = if member == "w" {
                Property::W
            } else {
                Property::H
            };
            Some(vec![(property, ratio(number_of(value)?.max(1.0))?)])
        }
        "align" => match value {
            EditValue::Pair([fx, fy]) => Some(vec![
                (Property::AlignX, ratio(*fx)?),
                (Property::AlignY, ratio(*fy)?),
            ]),
            _ => None,
        },
        _ => None,
    }
}

/// A kind with one plain (not animatable) field changed, for previews.
fn changed_kind(element: &Element, member: &str, value: &EditValue) -> Option<ElementKind> {
    let v = number_of(value)?;
    let coord = Coord::from_f64(v).ok()?;
    let px = Coord::from_f64(v.max(0.01)).ok()?;
    Some(match (element.kind(), member) {
        (ElementKind::Rect(r), "w") => ElementKind::Rect(ff2_core::Rect::new(
            (px, r.h()),
            r.fill().cloned(),
            r.stroke().cloned(),
            r.corner_radius(),
        )),
        (ElementKind::Rect(r), "h") => ElementKind::Rect(ff2_core::Rect::new(
            (r.w(), px),
            r.fill().cloned(),
            r.stroke().cloned(),
            r.corner_radius(),
        )),
        (ElementKind::Rect(r), "corner_radius") => ElementKind::Rect(ff2_core::Rect::new(
            (r.w(), r.h()),
            r.fill().cloned(),
            r.stroke().cloned(),
            coord.max(Coord::ZERO),
        )),
        (ElementKind::Ellipse(e), "w") => ElementKind::Ellipse(ff2_core::Ellipse::new(
            (px, e.h()),
            e.fill().cloned(),
            e.stroke().cloned(),
        )),
        (ElementKind::Ellipse(e), "h") => ElementKind::Ellipse(ff2_core::Ellipse::new(
            (e.w(), px),
            e.fill().cloned(),
            e.stroke().cloned(),
        )),
        (ElementKind::Group(g), "padding") => {
            ElementKind::Group(Group::clone(g).with_padding(coord.max(Coord::ZERO)))
        }
        _ => return None,
    })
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
            defaults: &self.document.settings().defaults,
            resolution: (f64::from(width), f64::from(height)),
        }
    }

    pub(crate) fn property_error(&mut self, request: u32, text: impl Into<String>) {
        self.send(ServerMessage::PropertyError {
            request,
            text: text.into(),
        });
    }

    pub(crate) fn panel_edit(&mut self, request: u32, targets: &[String], change: &Change) {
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
        let targets = match ids(targets) {
            Ok(targets) => targets,
            Err(text) => return self.property_error(request, text),
        };
        let scene = self.current().clone();
        let resolved = self.resolved_document();
        let text = panel::command(&self.panel_context(&scene, &resolved), &targets, change);
        match text {
            Ok(text) => {
                if let Change::Set {
                    member,
                    value: EditValue::Text(font),
                } = change
                    && member == "font"
                {
                    let font = font.trim().to_string();
                    self.panel_font_edits
                        .extend(targets.iter().map(|id| (id.clone(), font.clone())));
                }
                let busy = self.console_stuck();
                self.console_run_panel(text, request);
                // Shown at once with the same editing rules; the console's result replaces it
                // (research R-14).
                if !busy
                    && let Change::Set { member, value } = change
                    && let Some((scene, _)) = self.panel_preview(&targets, member, value, &resolved)
                {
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

    /// The scene with a panel value previewed, and the hint the edit would show.
    fn panel_preview(
        &self,
        targets: &[ElementId],
        member: &str,
        value: &EditValue,
        resolved: &ResolvedScene,
    ) -> Option<(Scene, Option<String>)> {
        let scene = self.current().clone();
        let at = (self.timeline.index(), self.timeline.ms());
        let mut edits = Vec::new();
        let mut kinds = Vec::new();
        for id in targets {
            let element = scene.element(id)?;
            if let Some(values) = track_edits(&scene, resolved, at, element, member, value) {
                edits.extend(values.into_iter().map(|(p, v)| (id.clone(), p, v)));
            } else {
                let kind = changed_kind(element, member, value)?;
                kinds.push(Op::SetElementKind {
                    scene: scene.id().clone(),
                    id: id.clone(),
                    kind,
                });
            }
        }
        let mut ops = kinds;
        let mut hint = None;
        if !edits.is_empty() {
            let context = EditContext {
                playhead: at,
                record: self.timeline.record,
                defaults: &self.document.settings().defaults,
                colors: &self.document.settings().colors,
                preview: true,
                resolved: Some(resolved),
            };
            let edit = edit_properties(&scene, &edits, context).ok()?;
            hint = edit.hint;
            ops.extend(edit.ops);
        }
        let mut document = self.document.clone();
        for op in ops {
            document.apply(op).ok()?;
        }
        let previewed = document.scene(scene.id())?.clone();
        Some((previewed, hint))
    }

    pub(crate) fn panel_gesture_begin(&mut self, targets: &[String], member: String) {
        let Ok(targets) = ids(targets) else {
            return;
        };
        if self.console_busy() || self.timeline.is_playing() {
            return;
        }
        self.panel_gesture = Some(PanelGesture {
            targets,
            member,
            value: None,
            preview: None,
        });
    }

    pub(crate) fn panel_gesture_update(&mut self, value: EditValue) {
        let Some(gesture) = &self.panel_gesture else {
            return;
        };
        let (targets, member) = (gesture.targets.clone(), gesture.member.clone());
        let resolved = self.resolved_document();
        let preview = self.panel_preview(&targets, &member, &value, &resolved);
        let hint = preview.as_ref().and_then(|(_, hint)| hint.clone());
        if let Some(gesture) = &mut self.panel_gesture {
            gesture.value = Some(value);
            if let Some((scene, _)) = preview {
                gesture.preview = Some(scene);
            }
        }
        self.send(ServerMessage::EditHint { text: hint });
        self.request_frame();
    }

    pub(crate) fn panel_gesture_end(&mut self, request: u32) {
        let Some(gesture) = self.panel_gesture.take() else {
            return;
        };
        self.send(ServerMessage::EditHint { text: None });
        self.request_frame();
        let Some(value) = gesture.value else {
            return;
        };
        let change = Change::Set {
            member: gesture.member,
            value,
        };
        let targets: Vec<String> = gesture.targets.iter().map(ToString::to_string).collect();
        self.panel_edit(request, &targets, &change);
    }

    pub(crate) fn panel_gesture_cancel(&mut self) {
        if self.panel_gesture.take().is_some() {
            self.send(ServerMessage::EditHint { text: None });
            self.request_frame();
        }
    }

    pub(crate) fn property_preview(&mut self, targets: &[String], member: &str, value: &EditValue) {
        let Ok(targets) = ids(targets) else {
            return;
        };
        let resolved = self.resolved_document();
        let hint = self
            .panel_preview(&targets, member, value, &resolved)
            .and_then(|(_, hint)| hint);
        self.send(ServerMessage::EditHint { text: hint });
    }

    /// The scene evaluated from the document, ignoring any preview.
    pub(crate) fn resolved_document(&self) -> ResolvedScene {
        ff2_core::evaluate(
            self.current(),
            self.document.settings(),
            self.timeline.index(),
            self.timeline.ms(),
            &*self.context,
        )
    }

    pub(crate) fn go_property_key(&mut self, id: &str, member: &str) {
        let Ok(id) = ElementId::parse(id) else {
            return;
        };
        let properties: &[Property] = match member {
            "x" | "y" | "offset" => &[Property::X, Property::Y],
            "scale" => &[Property::ScaleX, Property::ScaleY],
            "rotation" => &[Property::Rotation],
            "opacity" => &[Property::Opacity],
            "fill" => &[Property::Fill],
            "stroke" => &[Property::StrokeColor, Property::StrokeWidth],
            "w" => &[Property::W],
            "h" => &[Property::H],
            "align" => &[Property::AlignX, Property::AlignY],
            "end" | "end_offset" => &[Property::EndX, Property::EndY],
            _ => return,
        };
        let scene = self.current().clone();
        let Some(element) = scene.element(&id) else {
            return;
        };
        let order: std::collections::HashMap<_, _> = scene
            .segments()
            .iter()
            .enumerate()
            .map(|(i, s)| (s.id().clone(), i))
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
        let next = times
            .iter()
            .find(|(i, at)| {
                (*i, f64::from(*at)) > now && !(*i == now.0 && (f64::from(*at) - now.1).abs() < 0.5)
            })
            .or_else(|| times.first());
        if let Some(&(index, at)) = next {
            self.timeline.seek(&scene, index, f64::from(at));
            self.publish_state();
            self.request_frame();
        }
    }
}
