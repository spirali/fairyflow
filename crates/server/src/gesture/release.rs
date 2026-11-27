//! Release of the console document.

use super::*;

impl Session {
    pub(crate) fn pointer_up(&mut self, x: f64, y: f64, snap: bool, constrain: bool, alt: bool) {
        if let Some(gesture) = self.gesture.as_mut() {
            gesture.snap = snap;
            gesture.constrain = constrain;
            gesture.enclose = alt;
        }
        self.update_gesture(x, y);
        let Some(gesture) = self.gesture.take() else {
            return;
        };
        // The commit regenerates from the final value itself, and reports a failure once.
        let _ = self.end_live_drag();
        if !gesture.active
            && let Some(id) = &gesture.deselect_on_click
        {
            self.selection.retain(|s| s != id);
            self.publish_state();
            return self.request_frame();
        }
        match gesture.kind {
            Kind::DrawArrow { start, end } => {
                if !gesture.active || gesture.ops.is_empty() {
                    // A click draws nothing: an arrow needs a direction.
                    self.request_frame();
                    return;
                }
                let Some(Op::InsertElement { element, .. }) = gesture.ops.first() else {
                    return;
                };
                let id = *element.id();
                let style = self
                    .tool_style(Tool::Arrow)
                    .map_or_else(String::new, |name| {
                        format!(", style={}", crate::python::literal(name))
                    });
                let (from, to) = (start.expression(), end.expression());
                let text = format!("Arrow({from}, {to}{style})");
                match self.commit(gesture.ops) {
                    Ok(()) => {
                        self.echo(text);
                        self.remember_element_id(&id);
                        self.tool_finished(&id, Tool::Arrow);
                        self.selection = vec![id];
                        self.publish_state();
                        self.request_frame();
                    }
                    Err(error) => self.refuse("pointer_up", error),
                }
            }
            Kind::Place { tool } => {
                let (left, top) = if gesture.active {
                    (gesture.start.0.min(x), gesture.start.1.min(y))
                } else {
                    gesture.start
                };
                self.start_new_text(tool, left, top);
            }
            Kind::PenNode => {
                let (dx, dy) = (x - gesture.start.0, y - gesture.start.1);
                let handle = gesture.active.then_some((dx, dy));
                if let Some(pen) = self.shape_editing.pen.as_mut() {
                    pen.nodes.push(PenNode {
                        point: gesture.start,
                        handle,
                    });
                }
                self.update_pen_preview();
            }
            Kind::NodeDrag {
                original, indexes, ..
            } => {
                if !gesture.active || gesture.ops.is_empty() {
                    self.request_frame();
                    return;
                }
                let delta = (x - gesture.start.0, y - gesture.start.1);
                let text = node_edit::move_echo(original.id(), &indexes, delta);
                match self.commit(gesture.ops) {
                    Ok(()) => {
                        self.echo(text);
                        self.request_frame();
                    }
                    Err(error) => self.refuse("pointer_up", error),
                }
            }
            Kind::HandleDrag {
                original,
                base,
                index,
                side,
                ..
            } => {
                if !gesture.active || gesture.ops.is_empty() {
                    self.request_frame();
                    return;
                }
                let handle = base.nodes()[index].clone();
                let start = match side {
                    HandleSide::In => handle.in_handle(),
                    HandleSide::Out => handle.out_handle(),
                };
                let (sx, sy) = start.map_or((0.0, 0.0), |(a, b)| (a.to_f64(), b.to_f64()));
                let moved = (
                    Coord::from_f64(sx + x - gesture.start.0).unwrap_or(Coord::ZERO),
                    Coord::from_f64(sy + y - gesture.start.1).unwrap_or(Coord::ZERO),
                );
                let text = node_edit::handle_echo(original.id(), index, side, Some(moved));
                match self.commit(gesture.ops) {
                    Ok(()) => {
                        self.echo(text);
                        self.request_frame();
                    }
                    Err(error) => self.refuse("pointer_up", error),
                }
            }
            Kind::SelectBox { .. } => {
                // A click on empty canvas already cleared the selection when it was pressed.
                self.request_frame();
            }
            Kind::Marquee => {
                if !gesture.active {
                    // A click away from the shape ends node editing.
                    self.set_node_edit(None);
                    return;
                }
                let area = node_edit::marquee_box(gesture.start, (x, y));
                if let Some((element, slide, _)) = self.editing_shape() {
                    let count = slide.nodes().len();
                    let inside: Vec<usize> = slide
                        .nodes()
                        .iter()
                        .enumerate()
                        .filter(|(i, n)| {
                            let (nx, ny) = (n.x().to_f64(), n.y().to_f64());
                            node_edit::selectable(&element, *i, count)
                                && nx >= area.x
                                && nx <= area.x + area.w
                                && ny >= area.y
                                && ny <= area.y + area.h
                        })
                        .map(|(i, _)| i)
                        .collect();
                    if let Some(editing) = self.shape_editing.node_edit.as_mut() {
                        editing.selected = inside;
                    }
                }
                self.request_frame();
            }
            Kind::Bend {
                id,
                to_slide,
                segment,
                bent: Some(bent),
                ..
            } => {
                if !gesture.active || gesture.ops.is_empty() {
                    self.request_frame();
                    return;
                }
                // Handles are echoed in slide units, as the console shows them.
                let text = path_ends::bend_echo(&id, &bent, segment, to_slide);
                match self.commit(gesture.ops) {
                    Ok(()) => {
                        self.echo(text);
                        self.request_frame();
                    }
                    Err(error) => self.refuse("pointer_up", error),
                }
            }
            Kind::Bend { .. } => self.request_frame(),
            Kind::DragEnd {
                id,
                side,
                original,
                choice,
                ..
            } => {
                if !gesture.active || gesture.ops.is_empty() {
                    self.request_frame();
                    return;
                }
                let name = match side {
                    ArrowSide::Start => "start",
                    ArrowSide::End => "end",
                };
                let value = choice.expression();
                // Released over another element: the end follows it, 8 px short of its outline
                // (feature 017, FR-045); one command, so one undo step.
                if let Some(text) = self.attach_command(&id, side, (x, y)) {
                    let request = self.server_request();
                    self.run_gui_command(text, request, crate::console::GuiAfter::default());
                    return;
                }
                // A free path's end is its first or last node, which moves alone (feature 012).
                let free_node = free_end_node(&original, side);
                let text = match free_node {
                    Some(index) => node_edit::move_echo(
                        &id,
                        &[index],
                        (x - gesture.start.0, y - gesture.start.1),
                    ),
                    None => format!("{id}.{name} = {value}"),
                };
                match self.commit(gesture.ops) {
                    Ok(()) => {
                        self.echo(text);
                        self.request_frame();
                    }
                    Err(error) => self.refuse("pointer_up", error),
                }
            }
            Kind::Child {
                id,
                group,
                slide,
                drop,
                ..
            } => {
                self.send(ServerMessage::EditHint { text: None });
                if !gesture.active {
                    return self.request_frame();
                }
                // Ctrl: the copy is reordered or taken out, and the original stays (R-12).
                let copying = gesture.snap;
                let current = self
                    .document
                    .scene(&self.current_scene)
                    .and_then(|s| s.locate(&id))
                    .map(|(_, index)| index);
                let moved = if copying {
                    "_c".to_string()
                } else {
                    id.to_string()
                };
                let text = match drop {
                    Some(target) => {
                        if !copying && current == Some(target.index) {
                            return self.request_frame();
                        }
                        // The index counts the group without the dragged element, but with the
                        // original still in it the copy's slot is one further past it.
                        let index = match current {
                            Some(at) if copying && target.index > at => target.index + 1,
                            _ => target.index,
                        };
                        format!("{group}.move_child({moved}, {index})")
                    }
                    None => {
                        let (dx, dy) = (x - gesture.start.0, y - gesture.start.1);
                        let c = |v: f64| Coord::from_f64(v).unwrap_or(Coord::ZERO);
                        format!(
                            "{group}.remove({moved})\n{moved}.place({}, {})",
                            c(slide.0 + dx),
                            c(slide.1 + dy)
                        )
                    }
                };
                if copying {
                    let ids = [id];
                    let with =
                        |drawings| format!("_c = {}\n{text}", echo::duplicate(&ids, drawings));
                    let count = crate::clipboard::drawing_count(self.current(), &ids);
                    if count > 0 {
                        self.ask_about_drawings(
                            count,
                            crate::clipboard::PendingCopy {
                                copy: with(None),
                                share: with(Some("share")),
                            },
                        );
                    } else {
                        self.run_copy_command(with(None));
                    }
                } else {
                    let request = self.server_request();
                    self.run_gui_command(text, request, Default::default());
                }
                self.request_frame();
            }
            Kind::Move {
                items,
                drop: Some(target),
                ..
            } if gesture.active => {
                // Joins the row or column: the console's `add` carries its rules (R-11).
                self.send(ServerMessage::EditHint { text: None });
                let ids: Vec<ElementId> = items.iter().map(|i| i.id).collect();
                if gesture.snap {
                    // Ctrl: copies join the row or column (R-12).
                    let lines = |drawings| {
                        let mut text = format!("_c = {}", echo::duplicate(&ids, drawings));
                        for k in 0..ids.len() {
                            let copy = if ids.len() == 1 {
                                "_c".to_string()
                            } else {
                                format!("_c[{k}]")
                            };
                            text.push_str(&format!(
                                "\n{}.add({copy}, {})",
                                target.group,
                                target.index + k
                            ));
                        }
                        text
                    };
                    let count = crate::clipboard::drawing_count(self.current(), &ids);
                    if count > 0 {
                        self.ask_about_drawings(
                            count,
                            crate::clipboard::PendingCopy {
                                copy: lines(None),
                                share: lines(Some("share")),
                            },
                        );
                    } else {
                        self.run_copy_command(lines(None));
                    }
                    return self.request_frame();
                }
                let text = ids
                    .iter()
                    .enumerate()
                    .map(|(k, id)| format!("{}.add({id}, {})", target.group, target.index + k))
                    .collect::<Vec<_>>()
                    .join("\n");
                let scene = self
                    .document
                    .scene(&self.current_scene)
                    .expect("the current scene exists");
                let notice = crate::layout_actions::relation_notice_targets(scene, &ids)
                    .then(|| "position binding removed".to_string());
                let request = self.server_request();
                self.run_gui_command(
                    text,
                    request,
                    crate::console::GuiAfter {
                        notice,
                        ..Default::default()
                    },
                );
                self.request_frame();
            }
            Kind::Move { items, .. } if gesture.active && gesture.snap => {
                // Ctrl: the copies are made where the pointer was released (R-12).
                self.send(ServerMessage::EditHint { text: None });
                let ids: Vec<ElementId> = items.iter().map(|i| i.id).collect();
                let coord = |value: f64| Coord::from_f64(value).unwrap_or(Coord::ZERO);
                let (dx, dy) = (coord(x - gesture.start.0), coord(y - gesture.start.1));
                let count = crate::clipboard::drawing_count(self.current(), &ids);
                if count > 0 {
                    self.ask_about_drawings(
                        count,
                        crate::clipboard::PendingCopy {
                            copy: echo::duplicate_and_move(&ids, None, dx, dy),
                            share: echo::duplicate_and_move(&ids, Some("share"), dx, dy),
                        },
                    );
                } else {
                    self.run_copy_command(echo::duplicate_and_move(&ids, None, dx, dy));
                }
                self.request_frame();
            }
            Kind::Move { items, .. } => {
                if gesture.active && !gesture.ops.is_empty() {
                    self.send(ServerMessage::EditHint { text: None });
                    let (dx, dy) = (x - gesture.start.0, y - gesture.start.1);
                    let mut ops = gesture.ops;
                    let mut moved_ms = None;
                    // While dragging, a transition is shown in place. Now it is made.
                    if items.iter().any(|item| item.animated) {
                        let Some(edit) = self.move_ops(&items, dx, dy, false) else {
                            return;
                        };
                        ops = edit.ops;
                        moved_ms = edit.moved_ms;
                    }
                    let expressions: Vec<String> = ops
                        .iter()
                        .filter_map(|op| match op {
                            Op::SetExpression {
                                element,
                                key,
                                expr: Some(expr),
                                ..
                            } => Some(format!(
                                "{element}.{} = expr({:?})",
                                key.name(),
                                expr.text()
                            )),
                            _ => None,
                        })
                        .collect();
                    let text = if expressions.is_empty() {
                        move_echo(&items, gesture.start, (x, y))
                    } else {
                        expressions.join("\n")
                    };
                    match self.commit(ops) {
                        Ok(()) => {
                            self.echo(text);
                            if let Some(ms) = moved_ms {
                                self.move_playhead_within_segment(ms);
                            }
                        }
                        Err(error) => self.refuse("pointer_up", error),
                    }
                } else {
                    self.request_frame();
                }
            }
            Kind::Resize(drag) => {
                self.send(ServerMessage::EditHint { text: None });
                if !gesture.active || gesture.ops.is_empty() {
                    return self.request_frame();
                }
                let delta = (x - gesture.start.0, y - gesture.start.1);
                // The final ops: a transition is made now, where the preview showed it in place.
                let Some(done) = self.resize_ops(&drag, delta, gesture.constrain, false) else {
                    return self.request_frame();
                };
                if done.edit.ops.is_empty() {
                    return self.request_frame();
                }
                let text = resize_echo(&drag, &done);
                let moved_ms = done.edit.moved_ms;
                match self.commit(done.edit.ops) {
                    Ok(()) => {
                        self.echo(text);
                        if let Some(ms) = moved_ms {
                            self.move_playhead_within_segment(ms);
                        }
                    }
                    // Resizing a component would break references: ask (FR-012).
                    Err(error) if error.to_string().contains("pass force=True") => {
                        self.offer_break(&error.to_string(), &text);
                    }
                    Err(error) => self.refuse("pointer_up", error),
                }
                self.request_frame();
            }
            Kind::Draw { shape } => {
                // A click makes the shape at its default size (FR-003), where the pointer was
                // released, as the rectangle tool always did.
                let (ops, call) = match (gesture.active, gesture.call) {
                    (true, Some(call)) => (gesture.ops, call),
                    _ => match self.insert_shape_op(&shape, (x, y), None, false) {
                        Some(edit) => (edit.ops, edit.call),
                        None => return,
                    },
                };
                let Some(Op::InsertElement { element, .. }) = ops.first() else {
                    return;
                };
                let id = *element.id();
                // The ops and their echo are committed together: a draw is never dropped.
                let text = crate::echo::render(&call);
                match self.commit(ops) {
                    Ok(()) => {
                        self.echo(text);
                        self.remember_element_id(&id);
                        self.tool_finished(&id, shape.tool());
                        self.selection = vec![id];
                        self.publish_state();
                        self.request_frame();
                    }
                    Err(error) => self.refuse("pointer_up", error),
                }
            }
        }
    }
}
