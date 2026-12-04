//! Draw of the console document.

use super::*;

impl Session {
    /// The selection a box gives: its base plus every top-level element it touches, or with
    /// `enclose` only those fully inside. A child counts for its top-level ancestor, as clicks do.
    pub(super) fn box_selection(
        &self,
        area: &ElementBounds,
        base: &[ElementId],
        enclose: bool,
    ) -> Vec<ElementId> {
        let resolved = self.resolved();
        let scene = self.current();
        let (left, top, right, bottom) = (area.x, area.y, area.x + area.w, area.y + area.h);
        let mut selection = base.to_vec();
        for element in scene.elements() {
            // Elements outside their lifetime at this moment are not selectable.
            if !resolved.get(element.id()).is_some_and(|e| e.alive) {
                continue;
            }
            let Some(b) = crate::layout_overlay::placeholder_box(element, &resolved)
                .or_else(|| resolved.bounds_of(element.id()))
            else {
                continue;
            };
            let hit = if enclose {
                b.x >= left && b.y >= top && b.x + b.w <= right && b.y + b.h <= bottom
            } else {
                b.x <= right && b.x + b.w >= left && b.y <= bottom && b.y + b.h >= top
            };
            if hit && !selection.contains(element.id()) {
                selection.push(*element.id());
            }
        }
        selection
    }

    pub(super) fn start_draw(&mut self, shape: DrawShape, x: f64, y: f64) {
        self.gesture = Some(Gesture::new(Kind::Draw { shape }, (x, y), false));
    }

    /// The insert for a drawn shape and its echo: from `start` to `end`, or at its default size on
    /// a click (`end` is `None`). `constrain` makes squares, circles and 45° lines (FR-004). The
    /// element and the call come from the same defaults, so the echo recreates the element.
    pub(crate) fn insert_shape_op(
        &self,
        shape: &DrawShape,
        start: (f64, f64),
        end: Option<(f64, f64)>,
        constrain: bool,
    ) -> Option<fairyflow_core::edit::Edit> {
        let settings = self.document.settings();
        let style = self.tool_style(shape.tool());
        let positive = |value: f64| value.max(0.01);
        // The box of a drag, with Shift a square toward the drag (side = the longer one).
        let drag_box = |(ex, ey): (f64, f64)| {
            let (mut dx, mut dy) = (ex - start.0, ey - start.1);
            if constrain {
                let side = dx.abs().max(dy.abs());
                dx = side.copysign(if dx == 0.0 { 1.0 } else { dx });
                dy = side.copysign(if dy == 0.0 { 1.0 } else { dy });
            }
            (
                start.0.min(start.0 + dx),
                start.1.min(start.1 + dy),
                positive(dx.abs()),
                positive(dy.abs()),
            )
        };
        let c = |v: f64| Coord::from_f64(v).ok();
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let id_for = |prefix: &str| self.peek_element_id(prefix);
        let (element, call) = match shape {
            DrawShape::Rect | DrawShape::Ellipse => {
                let (left, top, w, h) = match end {
                    Some(end) => drag_box(end),
                    None => (
                        start.0,
                        start.1,
                        CLICK_RECT.0.to_f64(),
                        CLICK_RECT.1.to_f64(),
                    ),
                };
                let (at, size) = ((c(left)?, c(top)?), (c(w)?, c(h)?));
                if *shape == DrawShape::Rect {
                    fairyflow_core::edit::new_rect(settings, style, id_for, at, size)
                } else {
                    fairyflow_core::edit::new_ellipse(settings, style, id_for, at, size)
                }
            }
            DrawShape::Line => {
                let (mut dx, mut dy) = match end {
                    Some((ex, ey)) => (ex - start.0, ey - start.1),
                    None => (200.0, 0.0),
                };
                if constrain {
                    // 45° steps, keeping the length.
                    let length = dx.hypot(dy);
                    let step = std::f64::consts::FRAC_PI_4;
                    let angle = (dy.atan2(dx) / step).round() * step;
                    (dx, dy) = (length * angle.cos(), length * angle.sin());
                }
                let (from, by) = ((c(start.0)?, c(start.1)?), (c(dx)?, c(dy)?));
                fairyflow_core::edit::new_line(settings, style, id_for, from, by)
            }
            DrawShape::Image { path, size } => {
                let (left, top, w, h) = match end {
                    None => (start.0, start.1, None, None),
                    Some(end) => {
                        // Fits the box keeping the aspect ratio: only the limiting side is set.
                        let (left, top, bw, bh) = drag_box(end);
                        if bw / size.0.max(0.01) <= bh / size.1.max(0.01) {
                            (left, top, Some(bw), None)
                        } else {
                            (left, top, None, Some(bh))
                        }
                    }
                };
                let length = |v: Option<f64>| -> Option<Option<Coord>> {
                    match v {
                        Some(v) => c(v).map(Some),
                        None => Some(None),
                    }
                };
                fairyflow_core::edit::new_image(
                    id_for,
                    path,
                    (c(left)?, c(top)?),
                    (length(w)?, length(h)?),
                )
            }
        };
        // Inside the selected row or column the run places it; a line keeps its own place.
        let target = if matches!(shape, DrawShape::Line) {
            None
        } else {
            self.creation_target(start)
        };
        let (parent, index, element, call) = match target {
            Some(t) => {
                let element = element.with_placement(Placement::Auto { align: None });
                let inner = call.without(&["x", "y"]);
                let call = fairyflow_core::edit::add_call(&t.group.to_string(), inner, t.index);
                (Some(t.group), t.index, element, call)
            }
            None => (None, scene.elements().len(), element, call),
        };
        Some(fairyflow_core::edit::Edit {
            ops: vec![Op::InsertElement {
                scene: self.current_scene.clone(),
                parent,
                index,
                element,
            }],
            call,
        })
    }
}
