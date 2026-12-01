//! Press of the console document.

use super::*;

impl Session {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn pointer_down(
        &mut self,
        x: f64,
        y: f64,
        tool: Tool,
        extend: bool,
        snap: bool,
        alt: bool,
        image: Option<String>,
    ) {
        self.cancel_gesture();
        self.commit_editor();
        // Alt drags what is selected, whatever is under the pointer, so that an element that is
        // see-through or covered can still be moved.
        let moves_selection = alt
            && tool == Tool::Select
            && !self.selection.is_empty()
            && self.shape_editing.node_edit.is_none();
        if self.console_busy() {
            // While a command runs, a press can only select.
            if tool == Tool::Select && !moves_selection {
                self.select_at(x, y, extend);
                self.gesture = None;
            }
            return;
        }
        match tool {
            Tool::Rect => self.start_draw(DrawShape::Rect, x, y),
            Tool::Ellipse => self.start_draw(DrawShape::Ellipse, x, y),
            Tool::Line => self.start_draw(DrawShape::Line, x, y),
            Tool::Arrow => {
                let start = self.end_choice((x, y));
                let kind = Kind::DrawArrow {
                    end: start.clone(),
                    start,
                };
                self.gesture = Some(Gesture::new(kind, (x, y), snap));
            }
            Tool::Pen => {
                self.shape_editing.node_edit = None;
                let pen = self.shape_editing.pen.get_or_insert_with(Default::default);
                pen.hover = None;
                // A press on the first node closes the path.
                let reach = self.snap_reach();
                let closes = self.shape_editing.pen.as_ref().is_some_and(|pen| {
                    pen.nodes.len() >= 2
                        && pen
                            .nodes
                            .first()
                            .is_some_and(|n| (n.point.0 - x).hypot(n.point.1 - y) <= reach)
                });
                if closes {
                    return self.pen_finish(true);
                }
                self.gesture = Some(Gesture::new(Kind::PenNode, (x, y), false));
            }
            Tool::Node => self.press_node_tool(x, y, extend, snap),
            Tool::Select if moves_selection => {
                let resolved = self.resolved();
                self.start_move(&resolved, x, y, None);
            }
            Tool::Select if self.shape_editing.node_edit.is_some() => {
                if self.press_node_edit(x, y, extend, snap) {
                    return;
                }
                // A press away from the shape leaves node editing, or starts a
                // marquee that selects nodes.
                self.gesture = Some(Gesture::new(Kind::Marquee, (x, y), false));
            }
            Tool::Text | Tool::Code | Tool::Math => {
                // On an element of the same kind, the tool edits it instead (spec edge case).
                let hit = self.hit_at(x, y, true);
                let same = hit.as_ref().and_then(|id| {
                    let scene = self.document.scene(&self.current_scene)?;
                    let element = scene.element(id)?;
                    let matches = match element.kind() {
                        ElementKind::Text(_) => tool == Tool::Text,
                        ElementKind::Code(_) => tool == Tool::Code,
                        ElementKind::Math(_) => tool == Tool::Math,
                        _ => false,
                    };
                    matches.then_some(*id)
                });
                match same {
                    Some(id) => self.open_editor(id),
                    None => self.gesture = Some(Gesture::new(Kind::Place { tool }, (x, y), false)),
                }
            }
            Tool::Image => {
                use fairyflow_core::eval::Measurer;
                let Some(path) = image else {
                    return self.refuse("pointer_down", "Choose an image first.");
                };
                match self.context.image_size(&path) {
                    Ok(size) => self.start_draw(DrawShape::Image { path, size }, x, y),
                    Err(error) => self.refuse("pointer_down", format!("{path}: {error}")),
                }
            }
            Tool::Select => {
                if !extend && let Some(drag) = self.press_resize_handle(x, y) {
                    self.gesture = Some(Gesture::new(Kind::Resize(Box::new(drag)), (x, y), false));
                    return;
                }
                // Ctrl also extends a selection, but on a handle it snaps the end.
                if (snap || !extend) && self.press_arrow_end(x, y, snap) {
                    return;
                }
                self.select_at(x, y, extend);
            }
        }
    }

    /// A press with the node tool (feature 012, FR-006): on the shown path's handles, nodes or
    /// segments, or else on another element, which it selects: a path shows its nodes at once.
    pub(super) fn press_node_tool(&mut self, x: f64, y: f64, extend: bool, snap: bool) {
        if self.shape_editing.node_edit.is_some() && self.press_node_edit(x, y, extend, snap) {
            return;
        }
        let hit = self.hit_at(x, y, false);
        let is_path = hit.as_ref().is_some_and(|id| {
            self.document
                .scene(&self.current_scene)
                .and_then(|scene| scene.element(id))
                .is_some_and(|e| matches!(e.kind(), ElementKind::Path(_)))
        });
        match hit {
            Some(id) if is_path => {
                self.set_node_edit(Some(id));
                // The same press may already grab a node or bend a segment.
                self.press_node_edit(x, y, extend, snap);
            }
            Some(_) => {
                self.set_node_edit(None);
                self.select_at(x, y, extend);
            }
            None if self.shape_editing.node_edit.is_some() => {
                // Away from the path: a marquee selects nodes, a click lets the path go.
                self.gesture = Some(Gesture::new(Kind::Marquee, (x, y), false));
            }
            None => self.select_at(x, y, extend),
        }
    }

    /// Handles a press in node editing: on a selected node's handle, on a
    /// node, on a path's end with Ctrl, or on a segment, which it bends.
    pub(super) fn press_node_edit(&mut self, x: f64, y: f64, extend: bool, snap: bool) -> bool {
        let Some((element, slide, frame)) = self.editing_shape() else {
            self.shape_editing.node_edit = None;
            return false;
        };
        let reach = self.snap_reach();
        let selected = self
            .shape_editing
            .node_edit
            .as_ref()
            .map(|n| n.selected.clone())
            .unwrap_or_default();
        let near = |p: (f64, f64)| (p.0 - x).hypot(p.1 - y) <= reach;
        // Ctrl attaches an end, as with the select tool.
        if snap && !slide.is_closed() {
            let count = slide.nodes().len();
            let on_end = [0, count - 1].iter().any(|&i| {
                let n = &slide.nodes()[i];
                near((n.x().to_f64(), n.y().to_f64()))
            });
            if on_end && self.press_arrow_end(x, y, snap) {
                return true;
            }
        }
        // Handles of selected nodes come first: they sit on top.
        for &index in &selected {
            let Some(n) = slide.nodes().get(index) else {
                continue;
            };
            for (side, handle) in [
                (HandleSide::Out, n.out_handle()),
                (HandleSide::In, n.in_handle()),
            ] {
                if let Some((dx, dy)) = handle
                    && near((n.x().to_f64() + dx.to_f64(), n.y().to_f64() + dy.to_f64()))
                {
                    let kind = Kind::HandleDrag {
                        original: Box::new(element.clone()),
                        base: slide.clone(),
                        frame,
                        index,
                        side,
                    };
                    self.gesture = Some(Gesture::new(kind, (x, y), false));
                    return true;
                }
            }
        }
        let count = slide.nodes().len();
        let pressed = slide.nodes().iter().enumerate().find(|(i, n)| {
            node_edit::selectable(&element, *i, count) && near((n.x().to_f64(), n.y().to_f64()))
        });
        if let Some((index, _)) = pressed {
            let editing = self
                .shape_editing
                .node_edit
                .as_mut()
                .expect("checked above");
            if extend {
                if let Some(at) = editing.selected.iter().position(|i| *i == index) {
                    editing.selected.remove(at);
                } else {
                    editing.selected.push(index);
                }
            } else if !editing.selected.contains(&index) {
                editing.selected = vec![index];
            }
            let indexes = editing.selected.clone();
            self.request_frame();
            if !indexes.is_empty() {
                let kind = Kind::NodeDrag {
                    original: Box::new(element),
                    base: slide,
                    frame,
                    indexes,
                };
                self.gesture = Some(Gesture::new(kind, (x, y), false));
            }
            return true;
        }
        let nearest = slide
            .nearest(kurbo::Point::new(x, y))
            .filter(|n| n.distance <= reach);
        if let Some(nearest) = nearest {
            if let Some(editing) = self.shape_editing.node_edit.as_mut() {
                editing.selected.clear();
            }
            // A drag on a segment bends it (FR-007): its handles move, in the shape's frame.
            let stored = slide.mapped(frame.inverse());
            if let Some(body) = stored {
                let kind = Kind::Bend {
                    id: *element.id(),
                    original: Box::new(element.clone()),
                    body,
                    to_slide: frame,
                    segment: nearest.segment,
                    t: nearest.t,
                    bent: None,
                };
                self.gesture = Some(Gesture::new(kind, (x, y), false));
            }
            self.request_frame();
            return true;
        }
        false
    }

    /// How near a dot or handle the pointer must be, in slide units.
    pub(super) fn snap_reach(&self) -> f64 {
        self.threshold() / CLICK_THRESHOLD * SNAP_PIXELS
    }

    /// Where an end goes for the pointer at `point`.
    pub(super) fn end_choice(&self, point: (f64, f64)) -> EndChoice {
        EndChoice::Point(point)
    }

    /// Starts dragging an end of the one selected arrow if the press is on
    /// one of its handles.
    pub(super) fn press_arrow_end(&mut self, x: f64, y: f64, snap: bool) -> bool {
        let [id] = self.selection.as_slice() else {
            return false;
        };
        let id = *id;
        let resolved = self.resolved();
        let Some(current) = resolved.get(&id) else {
            return false;
        };
        let fairyflow_core::ResolvedKind::Path {
            ends: Some(ends), ..
        } = &current.kind
        else {
            return false;
        };
        let (start, end) = (&ends.start, &ends.end);
        let reach = self.snap_reach();
        let near = |p: &(f64, f64)| {
            let (px, py) = current.transform.apply(p.0, p.1);
            (px - x).hypot(py - y) <= reach
        };
        // The end wins when both are under the pointer.
        let side = if near(end) {
            ArrowSide::End
        } else if near(start) {
            ArrowSide::Start
        } else {
            return false;
        };
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let (Some(element), Some(to_parent)) = (
            scene.element(&id),
            resolved.parent_transform(current).inverse(),
        ) else {
            return false;
        };
        let kind = Kind::DragEnd {
            id,
            side,
            original: Box::new(element.clone()),
            to_parent,
            choice: EndChoice::Point((x, y)),
        };
        self.gesture = Some(Gesture::new(kind, (x, y), snap));
        true
    }

    pub(super) fn select_at(&mut self, x: f64, y: f64, extend: bool) {
        let mut deselect: Option<ElementId> = None;
        let resolved = self.resolved();
        let hit = self.hit_at(x, y, false);
        match hit {
            None => {
                let before = self.selection.clone();
                if !extend && !self.selection.is_empty() {
                    self.selection.clear();
                    self.publish_state();
                    self.request_frame();
                }
                // A drag from here selects with a box (feature 015, R-16).
                let kind = Kind::SelectBox {
                    base: self.selection.clone(),
                    before,
                };
                self.gesture = Some(Gesture::new(kind, (x, y), false));
                return;
            }
            Some(id) => {
                // A child picked from the tree can be pressed on directly.
                let pressed = self.hit_at(x, y, true).unwrap_or(id);
                let inside_selection = {
                    let scene = self
                        .document
                        .scene(&self.current_scene)
                        .expect("the current scene exists");
                    self.selection
                        .iter()
                        .any(|selected| scene.is_within(&pressed, selected))
                };
                let sibling = (!extend && !inside_selection)
                    .then(|| {
                        let scene = self
                            .document
                            .scene(&self.current_scene)
                            .expect("the current scene exists");
                        crate::layout_overlay::sibling_target(scene, &self.selection, &pressed)
                    })
                    .flatten();
                let selected = inside_selection || self.selection.contains(&id);
                if let Some(sibling) = sibling {
                    // A plain click in a sibling of the selection selects it (feature 020).
                    self.selection = vec![sibling];
                } else if extend && selected {
                    // Removed on release, if the pointer did not move (feature 016, R-12).
                    deselect = Some(id);
                } else if extend {
                    self.selection.push(id);
                } else if !selected {
                    self.selection = vec![id];
                }
                self.publish_state();
                self.request_frame();
            }
        }
        self.start_move(&resolved, x, y, deselect);
    }

    /// Starts dragging the selection from `(x, y)`: a move, or for one child of a row or column
    /// its reordering. `deselect` is removed from the selection if the pointer does not move.
    fn start_move(
        &mut self,
        resolved: &ResolvedScene,
        x: f64,
        y: f64,
        deselect: Option<ElementId>,
    ) {
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let (items, stacked) = move_items(scene, resolved, &self.selection, self.timeline.record);
        if stacked && items.is_empty() {
            // One child of a row or column: reordered or taken out (research R-11).
            if let [id] = self.selection.as_slice()
                && let Some((Some(parent), _)) = scene.locate(id)
                && parent.kind().lays_out()
                && let Some(current) = resolved.get(id)
            {
                let kind = Kind::Child {
                    id: *id,
                    group: *parent.id(),
                    bounds: current.bounds,
                    slide: current.slide_position(),
                    drop: None,
                };
                let mut gesture = Gesture::new(kind, (x, y), false);
                gesture.deselect_on_click = deselect;
                self.gesture = Some(gesture);
                return;
            }
            return self.refuse("pointer_down", fairyflow_core::OpError::PlacementInStack);
        }
        if !items.is_empty() {
            let kind = Kind::Move { items, drop: None };
            let mut gesture = Gesture::new(kind, (x, y), false);
            gesture.deselect_on_click = deselect;
            self.gesture = Some(gesture);
        }
    }
}
