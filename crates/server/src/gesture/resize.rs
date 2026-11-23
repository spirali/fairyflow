//! Resizing an element by dragging one of eight handles (feature 022, research R-10).
//!
//! The server computes the handle points and the new size; the browser only draws squares. The
//! opposite side stays where it was on the slide: after the size changes, whatever shift that
//! needs goes through `move_ops`, so static, animated and expression-bound positions follow the
//! move rules exactly.

use super::{CLICK_THRESHOLD, MoveItem, move_items};
use crate::echo;
use crate::protocol::OverlayResize;
use crate::session::Session;
use ff2_core::eval::Affine;
use ff2_core::expr::edit::{DragOffset, drag_offset};
use ff2_core::timeline::{Edit, EditContext, edit_properties};
use ff2_core::{
    Coord, Element, ElementId, ElementKind, Op, PropKey, Property, Ratio, ResolvedScene, Value,
};

/// The handle order of `Overlay.resize`: top-left, top, top-right, right, bottom-right, bottom,
/// bottom-left, left. Each is `(x, y)` with -1 the left or top side, 1 the right or bottom.
pub(super) const HANDLES: [(i8, i8); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
];

/// How near a press must be to a handle to grab it, in screen pixels: the half of its 8 px
/// square and a little more. Nearer the middle of a small element a press still moves it.
pub(crate) const RESIZE_REACH: f64 = 7.0;

/// A resize in progress, as it was when the handle was pressed.
#[derive(Clone)]
pub(super) struct ResizeDrag {
    pub id: ElementId,
    pub handle: (i8, i8),
    /// The size in the element's own coordinates when the drag began.
    pub start: (f64, f64),
    /// Maps the element's own coordinates to the slide.
    pub to_slide: Affine,
    /// The fixed point as fractions of the box: the side opposite the handle.
    pub fixed_fraction: (f64, f64),
    /// Where it is on the slide.
    pub fixed: (f64, f64),
    /// How the element is moved to keep that point; `None` for a child of a row or column.
    pub move_item: Option<MoveItem>,
    /// The proportions an image keeps on a corner (width over height).
    pub aspect: Option<f64>,
    /// Which sizes an image has not set.
    pub auto: (bool, bool),
    /// Slide pixels per unit of the element's own width and height, which the console's `w`
    /// and `h` count in.
    pub scale: (f64, f64),
}

/// What a resize makes at a pointer position.
pub(super) struct Resized {
    pub edit: Edit,
    /// The new sizes in the element's own units, for the axes that changed.
    pub sizes: (Option<f64>, Option<f64>),
    /// How far the element moved on the slide to keep its fixed side.
    pub shift: (f64, f64),
    /// Whether the shift was made by rewriting position expressions.
    pub shift_by_expression: bool,
}

impl Session {
    /// The handles of the one selected rect, ellipse, image, group, row or column: the points
    /// of its box's corners and edge midpoints on the slide. Not while nodes or text are being
    /// edited, nor during playback.
    pub(crate) fn resize_overlay(&self, resolved: &ResolvedScene) -> Option<OverlayResize> {
        let [id] = self.selection.as_slice() else {
            return None;
        };
        if self.shape_editing.node_edit.is_some()
            || self.editor.is_some()
            || self.timeline.is_playing()
        {
            return None;
        }
        let scene = self.displayed_scene();
        let element = scene.element(id)?;
        if !matches!(
            element.kind(),
            ElementKind::Rect(_)
                | ElementKind::Ellipse(_)
                | ElementKind::Image(_)
                | ElementKind::Group(_)
                | ElementKind::Component(_)
        ) {
            return None;
        }
        let current = resolved.get(id)?;
        let b = current.local_bounds;
        let mut handles = [[0.0; 2]; 8];
        for (slot, (hx, hy)) in handles.iter_mut().zip(HANDLES) {
            let (x, y) = current.transform.apply(
                b.x + f64::from(hx + 1) / 2.0 * b.w,
                b.y + f64::from(hy + 1) / 2.0 * b.h,
            );
            *slot = [x, y];
        }
        Some(OverlayResize {
            id: id.to_string(),
            handles,
        })
    }

    /// Starts a resize if the press is on one of the selection's handles.
    pub(super) fn press_resize_handle(&mut self, x: f64, y: f64) -> Option<ResizeDrag> {
        let resolved = self.resolved();
        let overlay = self.resize_overlay(&resolved)?;
        let reach = self.threshold() / CLICK_THRESHOLD * RESIZE_REACH;
        let (index, _) = overlay
            .handles
            .iter()
            .enumerate()
            .map(|(i, h)| (i, (h[0] - x).hypot(h[1] - y)))
            .filter(|(_, distance)| *distance <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let handle = HANDLES[index];
        let id = self.selection.first()?.clone();
        let scene = self.document.scene(&self.current_scene)?;
        let element = scene.element(&id)?;
        let current = resolved.get(&id)?;
        let b = current.local_bounds;
        let fixed_fraction = (
            0.5 - f64::from(handle.0) / 2.0,
            0.5 - f64::from(handle.1) / 2.0,
        );
        let fixed = current
            .transform
            .apply(b.x + fixed_fraction.0 * b.w, b.y + fixed_fraction.1 * b.h);
        let at = (self.timeline.index(), self.timeline.ms());
        let (mut items, _) = move_items(
            scene,
            &resolved,
            std::slice::from_ref(&id),
            at,
            self.timeline.record,
        );
        let (aspect, auto) = match element.kind() {
            ElementKind::Image(image) => (
                (!image.stretch() && image.w().is_some() && image.h().is_some() && b.h > 0.0)
                    .then(|| b.w / b.h),
                (image.w().is_none(), image.h().is_none()),
            ),
            _ => (None, (false, false)),
        };
        let t = current.transform;
        Some(ResizeDrag {
            id,
            handle,
            start: (b.w, b.h),
            to_slide: t,
            fixed_fraction,
            fixed,
            move_item: items.pop(),
            aspect,
            auto,
            scale: (t.a.hypot(t.b), t.c.hypot(t.d)),
        })
    }

    /// The ops that resize to the pointer's distance `(dx, dy)` from where it was pressed.
    /// `free` (Shift) lets an image's corner change its proportions. With `preview`, a
    /// transition is shown in place instead of made.
    pub(super) fn resize_ops(
        &self,
        drag: &ResizeDrag,
        (dx, dy): (f64, f64),
        free: bool,
        preview: bool,
    ) -> Option<Resized> {
        let scene = self.document.scene(&self.current_scene)?;
        let element = scene.element(&drag.id)?;
        let inverse = drag.to_slide.inverse()?;
        // The pointer's distance in the element's own coordinates, which turns with it.
        let (ldx, ldy) = (
            inverse.a * dx + inverse.c * dy,
            inverse.b * dx + inverse.d * dy,
        );
        let (hx, hy) = (f64::from(drag.handle.0), f64::from(drag.handle.1));
        let corner = drag.handle.0 != 0 && drag.handle.1 != 0;
        // The size never goes below 1 px and never turns over (FR-031).
        let mut new = (
            (drag.start.0 + hx * ldx).max(1.0),
            (drag.start.1 + hy * ldy).max(1.0),
        );
        if corner && !free && drag.aspect.is_some() {
            // The larger relative change decides; the other follows.
            let (rw, rh) = (new.0 / drag.start.0, new.1 / drag.start.1);
            let factor = if (rw - 1.0).abs() >= (rh - 1.0).abs() {
                rw
            } else {
                rh
            };
            // Neither size may drop under 1 px.
            let factor = factor.max((1.0 / drag.start.0).max(1.0 / drag.start.1));
            new = (
                (drag.start.0 * factor).max(1.0),
                (drag.start.1 * factor).max(1.0),
            );
        }
        // An image with one automatic size changes only the set one on a corner (FR-027).
        let only_set = corner && !free && (drag.auto.0 != drag.auto.1);
        let changes = (
            drag.handle.0 != 0 && !(only_set && drag.auto.0),
            drag.handle.1 != 0 && !(only_set && drag.auto.1),
        );
        let quantized = |value: f64| Coord::from_f64(value).ok();
        let new = (quantized(new.0)?, quantized(new.1)?);
        let delta = (new.0.to_f64() - drag.start.0, new.1.to_f64() - drag.start.1);

        let mut edit = Edit::default();
        let mut edits: Vec<(ElementId, Property, Value)> = Vec::new();
        let mut driven: Vec<&str> = Vec::new();
        // The sizes written into the element's kind, when nothing else owns them.
        let mut stored: (Option<Coord>, Option<Coord>) = (None, None);
        let mut sizes = (None, None);
        for (axis, (changes, value, delta, (property, key, name))) in [
            (changes.0, new.0, delta.0, (Property::W, PropKey::W, "w")),
            (changes.1, new.1, delta.1, (Property::H, PropKey::H, "h")),
        ]
        .into_iter()
        .enumerate()
        {
            if !changes || (delta == 0.0 && !drag.auto_axis(axis)) {
                continue;
            }
            if let Some(expr) = element.expr(key) {
                match drag_offset(expr, key, (delta, 0.0)) {
                    DragOffset::Rewritten(next) => edit.ops.push(Op::SetExpression {
                        scene: self.current_scene.clone(),
                        element: drag.id.clone(),
                        key,
                        expr: Some(next),
                    }),
                    DragOffset::Driven => driven.push(name),
                }
                continue;
            }
            let number = Ratio::from_f64(value.to_f64()).ok()?;
            // Only a group's size can be keyed; a rectangle's or an image's is always static.
            let keyable = matches!(
                element.kind(),
                ElementKind::Group(_) | ElementKind::Component(_)
            );
            if keyable && (self.timeline.record || element.track(property).is_some()) {
                edits.push((drag.id.clone(), property, Value::Number(number)));
            } else if axis == 0 {
                stored.0 = Some(value);
            } else {
                stored.1 = Some(value);
            }
            if axis == 0 {
                sizes.0 = Some(value.to_f64());
            } else {
                sizes.1 = Some(value.to_f64());
            }
        }
        if !driven.is_empty() {
            edit.hint = Some(format!(
                "{} {} driven by an expression",
                driven.join(" and "),
                if driven.len() == 1 { "is" } else { "are" }
            ));
        }
        if stored != (None, None)
            && let Some(kind) = self.resized_kind(element, stored, drag)
        {
            edit.ops.push(Op::SetElementKind {
                scene: self.current_scene.clone(),
                id: drag.id.clone(),
                kind,
            });
        }
        if !edits.is_empty() {
            let resolved = self.resolved();
            let context = EditContext {
                playhead: (self.timeline.index(), self.timeline.ms()),
                record: self.timeline.record,
                defaults: &self.document.settings().defaults,
                colors: &self.document.settings().colors,
                preview,
                resolved: Some(&resolved),
            };
            let animated = edit_properties(scene, &edits, context).ok()?;
            edit.ops.extend(animated.ops);
            edit.moved_ms = animated.moved_ms;
        }
        let mut shift = (0.0, 0.0);
        let mut shift_by_expression = false;
        if edit.ops.is_empty() {
            return Some(Resized {
                edit,
                sizes,
                shift,
                shift_by_expression,
            });
        }
        // Keep the opposite side where it was: see where it lands once the size changed.
        if let Some(item) = &drag.move_item {
            let after = self
                .document
                .preview_scene(&self.current_scene, &edit.ops)
                .ok()?;
            let resolved = self.resolve_other(&after);
            let current = resolved.get(&drag.id)?;
            let b = current.local_bounds;
            let landed = current.transform.apply(
                b.x + drag.fixed_fraction.0 * b.w,
                b.y + drag.fixed_fraction.1 * b.h,
            );
            shift = (drag.fixed.0 - landed.0, drag.fixed.1 - landed.1);
            if shift.0.abs() > 1e-6 || shift.1.abs() > 1e-6 {
                let moved = self.move_ops(std::slice::from_ref(item), shift.0, shift.1, preview)?;
                shift_by_expression = moved
                    .ops
                    .iter()
                    .any(|op| matches!(op, Op::SetExpression { .. }));
                edit.ops.extend(moved.ops);
                edit.moved_ms = edit.moved_ms.or(moved.moved_ms);
                if edit.hint.is_none() {
                    edit.hint = moved.hint;
                }
            } else {
                shift = (0.0, 0.0);
            }
        }
        Some(Resized {
            edit,
            sizes,
            shift,
            shift_by_expression,
        })
    }

    /// The element's kind with new stored sizes. A group sized by its children gets both (FR-029).
    fn resized_kind(
        &self,
        element: &Element,
        (w, h): (Option<Coord>, Option<Coord>),
        drag: &ResizeDrag,
    ) -> Option<ElementKind> {
        let from = |value: f64| Coord::from_f64(value).ok();
        Some(match element.kind() {
            ElementKind::Rect(rect) => ElementKind::Rect(
                rect.clone()
                    .with_size((w.unwrap_or(rect.w()), h.unwrap_or(rect.h()))),
            ),
            ElementKind::Ellipse(ellipse) => ElementKind::Ellipse(
                ellipse
                    .clone()
                    .with_size((w.unwrap_or(ellipse.w()), h.unwrap_or(ellipse.h()))),
            ),
            ElementKind::Image(image) => {
                ElementKind::Image(image.clone().with_size(w.or(image.w()), h.or(image.h())))
            }
            ElementKind::Group(group) => {
                let width = w.or(group.w());
                let height = h.or(group.h());
                // Sized by its content: both sizes become set, the other as it is shown now.
                let both = group.w().is_none() || group.h().is_none();
                let (width, height) = if both {
                    (
                        Some(width.map_or_else(|| from(drag.start.0), Some)?),
                        Some(height.map_or_else(|| from(drag.start.1), Some)?),
                    )
                } else {
                    (width, height)
                };
                ElementKind::Group(group.clone().with_size(width, height))
            }
            ElementKind::Component(component) => {
                let mut component = component.clone();
                component.w = w.unwrap_or(component.w);
                component.h = h.unwrap_or(component.h);
                ElementKind::Component(component)
            }
            _ => return None,
        })
    }

    /// A scene value evaluated at the playhead like the current one, for the preview of a edit.
    fn resolve_other(&self, scene: &ff2_core::Scene) -> ResolvedScene {
        ff2_core::evaluate_with(
            scene,
            self.document.settings(),
            self.timeline.index(),
            self.timeline.ms(),
            &*self.context,
            &self.calls_for(&self.current_scene),
            &self.document.place_for(scene),
        )
    }
}

impl ResizeDrag {
    /// Whether the axis is an image size that is automatic now, so that a drag on it sets it
    /// even when the new size equals the old one.
    fn auto_axis(&self, axis: usize) -> bool {
        if axis == 0 { self.auto.0 } else { self.auto.1 }
    }
}

/// The console equivalent of a finished resize: the sizes in slide pixels, which the `w` and
/// `h` setters take, then rewritten expressions, then the shift that kept the far side still.
pub(super) fn resize_echo(drag: &ResizeDrag, done: &Resized) -> String {
    let mut parts: Vec<String> = Vec::new();
    let id = &drag.id;
    if let Some(w) = done.sizes.0 {
        parts.push(format!(
            "{id}.w = {}",
            crate::panel::number(w * drag.scale.0)
        ));
    }
    if let Some(h) = done.sizes.1 {
        parts.push(format!(
            "{id}.h = {}",
            crate::panel::number(h * drag.scale.1)
        ));
    }
    for op in &done.edit.ops {
        if let Op::SetExpression {
            element,
            key,
            expr: Some(expr),
            ..
        } = op
        {
            parts.push(format!(
                "{element}.{} = expr({:?})",
                key.name(),
                expr.text()
            ));
        }
    }
    if !done.shift_by_expression && (done.shift.0 != 0.0 || done.shift.1 != 0.0) {
        let coord = |value: f64| Coord::from_f64(value).unwrap_or(Coord::ZERO);
        parts.push(echo::move_elements(
            std::slice::from_ref(id),
            coord(done.shift.0),
            coord(done.shift.1),
        ));
    }
    parts.join("; ")
}
