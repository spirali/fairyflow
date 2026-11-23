//! Update of the console document.

use super::*;

impl Session {
    pub(super) fn update_gesture(&mut self, x: f64, y: f64) {
        let threshold = self.threshold();
        let scene_id = self.current_scene.clone();
        let Some(gesture) = self.gesture.as_mut() else {
            return;
        };
        let (dx, dy) = (x - gesture.start.0, y - gesture.start.1);
        if !gesture.active && dx.abs().max(dy.abs()) < threshold {
            return;
        }
        gesture.active = true;
        let start = gesture.start;
        let snap = gesture.snap;
        let mut hint = None;
        let anchors = Vec::new();
        let mut chosen = None;
        let mut drawn = None;
        let gesture = self.gesture.as_ref().expect("checked above");
        let ops = match &gesture.kind {
            Kind::DrawArrow { start: from, .. } => {
                let end = self.end_choice((x, y));
                let defaults = &self.document.settings().defaults;
                let stroke = Stroke {
                    color: defaults.stroke.clone().unwrap_or(defaults.fill.clone()),
                    width: if defaults.stroke_width > Coord::ZERO {
                        defaults.stroke_width
                    } else {
                        Coord::from_pixels(2)
                    },
                };
                let id = self.peek_element_id("path");
                let scene = self
                    .document
                    .scene(&scene_id)
                    .expect("the current scene exists");
                let ops = path_ends::new_arrow(id, from, &end, stroke)
                    .map(|element| Op::InsertElement {
                        scene: scene_id.clone(),
                        parent: None,
                        index: scene.elements().len(),
                        element,
                    })
                    .into_iter()
                    .collect();
                chosen = Some(end);
                ops
            }
            Kind::PenNode | Kind::Marquee | Kind::SelectBox { .. } | Kind::Place { .. } => {
                Vec::new()
            }
            Kind::NodeDrag {
                original,
                base,
                frame,
                indexes,
            } => {
                let moved = node_edit::moved_nodes(base, indexes, kurbo::Vec2::new(dx, dy));
                let last = base.nodes().len().saturating_sub(1);
                let pinned_end = matches!(original.kind(), ElementKind::Path(p) if p.is_pinned())
                    && indexes.iter().any(|&i| i == 0 || i == last);
                if pinned_end {
                    // Only the dragged end moves; the other nodes stay where they are (FR-007a).
                    let scene = self.document.scene(&self.current_scene);
                    let resolved = self.resolved_document();
                    moved
                        .zip(scene)
                        .and_then(|(slide, scene)| {
                            ff2_core::timeline::move_pinned_nodes(
                                scene, original, &resolved, &slide,
                            )
                            .map_err(|error| hint = Some(error.to_string()))
                            .ok()
                        })
                        .unwrap_or_default()
                } else {
                    moved
                        .and_then(|slide| slide.mapped(frame.inverse()))
                        .and_then(|local| self.shape_ops(original, &local, &mut hint))
                        .unwrap_or_default()
                }
            }
            Kind::HandleDrag {
                original,
                base,
                frame,
                index,
                side,
            } => {
                let node = &base.nodes()[*index];
                let start = match side {
                    HandleSide::In => node.in_handle(),
                    HandleSide::Out => node.out_handle(),
                };
                let (sx, sy) = start.map_or((0.0, 0.0), |(a, b)| (a.to_f64(), b.to_f64()));
                let handle = kurbo::Vec2::new(sx + dx, sy + dy);
                node_edit::moved_handle(base, *index, *side, handle)
                    .and_then(|slide| slide.mapped(frame.inverse()))
                    .and_then(|local| self.shape_ops(original, &local, &mut hint))
                    .unwrap_or_default()
            }
            Kind::Bend {
                original,
                body,
                to_slide,
                segment,
                t,
                ..
            } => {
                // The drag on the slide, in the shape's own frame.
                let delta = to_slide.inverse() * kurbo::Point::new(dx, dy)
                    - to_slide.inverse() * kurbo::Point::ORIGIN;
                let Some(bent) = path_ends::bend_segment(body, *segment, *t, delta) else {
                    return;
                };
                let ops = self
                    .shape_ops(original, &bent, &mut hint)
                    .unwrap_or_default();
                if let Some(Gesture {
                    kind: Kind::Bend { bent: slot, .. },
                    ..
                }) = self.gesture.as_mut()
                {
                    *slot = Some(bent);
                }
                ops
            }
            Kind::DragEnd {
                id: _,
                side,
                original,
                to_parent,
                ..
            } => {
                let choice = self.end_choice((x, y));
                let ops = self
                    .end_ops(original, *side, &choice, *to_parent, (dx, dy), &mut hint)
                    .unwrap_or_default();
                chosen = Some(choice);
                ops
            }
            Kind::Resize(drag) => {
                let free = gesture.constrain;
                match self.resize_ops(drag, (dx, dy), free, true) {
                    Some(resized) => {
                        hint = resized.edit.hint;
                        resized.edit.ops
                    }
                    None => return,
                }
            }
            Kind::Move { items, .. } => {
                let dragged: Vec<ElementId> = items.iter().map(|i| i.id.clone()).collect();
                let target = if gesture.constrain {
                    None
                } else {
                    self.drop_target_at((x, y), &dragged, None)
                };
                if let Some(Gesture {
                    kind: Kind::Move { drop, .. },
                    ..
                }) = self.gesture.as_mut()
                {
                    *drop = target;
                }
                let gesture = self.gesture.as_ref().expect("checked above");
                let Kind::Move { items, .. } = &gesture.kind else {
                    return;
                };
                if dx == 0.0 && dy == 0.0 {
                    Vec::new()
                } else if snap {
                    // Ctrl is held: copies follow the pointer and the originals stay (R-12).
                    let Some(edit) = self.copy_drag_ops(items, dx, dy) else {
                        return;
                    };
                    hint = edit.hint;
                    edit.ops
                } else {
                    let Some(edit) = self.move_ops(items, dx, dy, true) else {
                        return;
                    };
                    hint = edit.hint;
                    edit.ops
                }
            }
            Kind::Child {
                id, group, bounds, ..
            } => {
                let (id, group, bounds) = (id.clone(), group.clone(), *bounds);
                let target = self.drop_target_at((x, y), std::slice::from_ref(&id), Some(&group));
                if let Some(gesture) = self.gesture.as_mut() {
                    gesture.ghost = Some(crate::protocol::ElementBounds {
                        id: id.to_string(),
                        x: bounds.x + dx,
                        y: bounds.y + dy,
                        w: bounds.w,
                        h: bounds.h,
                    });
                    if let Kind::Child { drop, .. } = &mut gesture.kind {
                        *drop = target;
                    }
                }
                Vec::new()
            }
            Kind::Draw { shape } => {
                let constrain = gesture.constrain;
                let edit = self.insert_shape_op(shape, start, Some((x, y)), constrain);
                drawn = edit.as_ref().map(|edit| edit.call.clone());
                edit.map(|edit| edit.ops).unwrap_or_default()
            }
        };
        // A component being resized shows the last output its generator gave as it goes, and the
        // generator is asked for the latest size without the drag waiting (feature 024).
        let resizing = matches!(
            self.gesture.as_ref().map(|g| &g.kind),
            Some(Kind::Resize(_))
        );
        if resizing && !self.live_drag_active() {
            self.begin_live_drag();
        }
        let shown = if resizing {
            self.live_preview_ops(ops.clone(), true)
        } else {
            ops.clone()
        };
        let preview = self.document.preview_scene(&scene_id, &shown).ok();
        let (slide_w, slide_h) = self.document.settings().resolution;
        let slide = (f64::from(slide_w), f64::from(slide_h));
        if let Some(gesture) = self.gesture.as_mut() {
            self.eval_cache.preview_changed();
            gesture.ops = ops;
            gesture.call = drawn;
            gesture.preview = preview;
            gesture.anchors = anchors;
            if matches!(gesture.kind, Kind::Marquee) {
                gesture.marquee = Some(node_edit::marquee_box(start, (x, y)));
            }
            if matches!(gesture.kind, Kind::SelectBox { .. }) {
                gesture.marquee = Some(clipped_box(start, (x, y), slide));
            }
            if let Some(choice) = chosen {
                match &mut gesture.kind {
                    Kind::DrawArrow { end, .. } => *end = choice,
                    Kind::DragEnd { choice: c, .. } => *c = choice,
                    _ => {}
                }
            }
        }
        // A selection box selects while it is dragged.
        let boxed = match self.gesture.as_ref() {
            Some(Gesture {
                kind: Kind::SelectBox { base, .. },
                marquee: Some(area),
                enclose,
                ..
            }) => Some((area.clone(), base.clone(), *enclose)),
            _ => None,
        };
        if let Some((area, base, enclose)) = boxed {
            let selection = self.box_selection(&area, &base, enclose);
            if selection != self.selection {
                self.selection = selection;
                self.publish_state();
            }
        }
        self.send(ServerMessage::EditHint { text: hint });
        self.request_frame();
    }
}
