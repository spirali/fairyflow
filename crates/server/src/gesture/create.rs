//! Create of the console document.

use super::*;

impl Session {
    /// Opens a pending editor for a new text, code or math element at a point (research R-04).
    pub(super) fn start_new_text(&mut self, tool: Tool, left: f64, top: f64) {
        // Placed in slide content coordinates, under the click on a zoomed slide (feature 036);
        // the caret stays where it is drawn.
        let (content_x, content_y) = self.resolved().to_content(left, top);
        let (Ok(x), Ok(y)) = (Coord::from_f64(content_x), Coord::from_f64(content_y)) else {
            return;
        };
        // The pending element shows the look the created element will get from its style.
        let settings = self.document.settings();
        let blank = match tool {
            Tool::Code => {
                let (theme, style) = ("", fairyflow_core::style::code_text_style());
                ElementKind::Code(fairyflow_core::Code::new("", "text", theme, style))
            }
            Tool::Math => ElementKind::Math(fairyflow_core::Math::new("", Default::default())),
            _ => ElementKind::Text(fairyflow_core::Text::new("", Default::default())),
        };
        let shown = fairyflow_core::edit::new_element(
            settings,
            self.peek_element_id(blank.id_prefix()),
            Placement::at(x, y),
            blank,
            self.tool_style(tool),
        );
        let kind = shown.kind().clone();
        let height = kind.text_style().map_or(0.0, |style| style.size.to_f64());
        // Inside the selected row or column the run places it.
        let target = self.creation_target((left, top));
        let index = target.as_ref().map_or_else(
            || {
                self.document
                    .scene(&self.current_scene)
                    .expect("the current scene exists")
                    .elements()
                    .len()
            },
            |t| t.index,
        );
        let pending = crate::editor::PendingElement {
            placement: if target.is_some() {
                Placement::Auto { align: None }
            } else {
                Placement::at(x, y)
            },
            parent: target.map(|t| t.group),
            index,
            commit: crate::editor::PendingCommit::Ops { tool },
            caret: [left, top, height],
        };
        self.open_pending_editor(kind, pending);
    }

    /// Where an element made without a click goes: the end of the lone selected row or column,
    /// or right after the lone selected child of one. `None` puts it on the slide.
    pub(crate) fn creation_slot(&self) -> Option<(ElementId, usize)> {
        let [selected] = self.selection.as_slice() else {
            return None;
        };
        let scene = self.document.scene(&self.current_scene)?;
        let is_run = |element: &Element| element.kind().lays_out();
        let element = scene.element(selected)?;
        if is_run(element) {
            return Some((*element.id(), element.children().len()));
        }
        let (Some(parent), _) = scene.locate(selected)? else {
            return None;
        };
        let index = parent.children().iter().position(|c| c.id() == selected)?;
        is_run(parent).then(|| (*parent.id(), index + 1))
    }

    /// The row or column a new element made at `point` goes into, with its place among the
    /// children: the lone selected row or column, or the one holding the lone selected child.
    /// Only inside its outline (or the dashed box of an empty one).
    pub(crate) fn creation_target(&self, point: (f64, f64)) -> Option<DropTarget> {
        let [selected] = self.selection.as_slice() else {
            return None;
        };
        let scene = self.document.scene(&self.current_scene)?;
        let is_run = |element: &Element| element.kind().lays_out();
        let selected_element = scene.element(selected)?;
        let element = if is_run(selected_element) {
            selected_element
        } else {
            match scene.locate(selected)? {
                (Some(parent), _) if is_run(parent) => parent,
                _ => return None,
            }
        };
        let id = element.id();
        if !element.children().is_empty() {
            return self.drop_target_at(point, &[], Some(id));
        }
        let b = crate::layout_overlay::placeholder_box(element, &self.resolved())?;
        let inside =
            point.0 >= b.x && point.0 <= b.x + b.w && point.1 >= b.y && point.1 <= b.y + b.h;
        inside.then_some(DropTarget {
            group: *id,
            index: 0,
            line: [[b.x, b.y], [b.x, b.y]],
        })
    }

    /// The row or column a drag would drop into, with its insertion line (research R-11).
    pub(crate) fn drop_target(&self) -> Option<(ElementId, [[f64; 2]; 2])> {
        let target = match &self.gesture.as_ref()?.kind {
            Kind::Move { drop, .. } | Kind::Child { drop, .. } => drop.as_ref()?,
            _ => return None,
        };
        Some((target.group, target.line))
    }

    /// The innermost row or column under `point` that none of `dragged` is or holds, with the
    /// place among its children and the insertion line (FR-014, FR-018). With `only`, just
    /// that row or column counts.
    pub(super) fn drop_target_at(
        &self,
        point: (f64, f64),
        dragged: &[ElementId],
        only: Option<&ElementId>,
    ) -> Option<DropTarget> {
        let scene = self.document.scene(&self.current_scene)?;
        // The committed scene doesn't change during a drag, so this is evaluated once (FR-006).
        let resolved = self.resolved_document();
        let inside = |b: &fairyflow_core::Bounds| {
            point.0 >= b.x && point.0 <= b.x + b.w && point.1 >= b.y && point.1 <= b.y + b.h
        };
        // Everything inside a dragged element, found once (FR-006).
        let mut excluded_ids: std::collections::HashSet<&ElementId> = Default::default();
        for id in dragged {
            if let Some(element) = scene.element(id) {
                let mut stack = vec![element];
                while let Some(e) = stack.pop() {
                    excluded_ids.insert(e.id());
                    stack.extend(e.children());
                }
            }
        }
        let mut candidates: Vec<ElementId> = Vec::new();
        scene.walk(&mut |element| {
            let is_run = element.kind().lays_out();
            let id = element.id();
            let excluded = excluded_ids.contains(id);
            let allowed = only.is_none_or(|o| o == id);
            if is_run && !excluded && allowed && resolved.bounds_of(id).is_some_and(|b| inside(&b))
            {
                candidates.push(*id);
            }
        });
        // The innermost: no other candidate inside it.
        let group = *candidates
            .iter()
            .find(|c| !candidates.iter().any(|o| o != *c && scene.is_within(o, c)))?;
        let element = scene.element(&group)?;
        let ElementKind::Group(run) = element.kind() else {
            return None;
        };
        let row = run.direction() == Some(fairyflow_core::Direction::Row);
        let outline = resolved.bounds_of(&group)?;
        let gap = run.gap().to_f64();
        let along = |b: &fairyflow_core::Bounds| if row { (b.x, b.w) } else { (b.y, b.h) };
        let pointer = if row { point.0 } else { point.1 };
        // Children that take up room, without the dragged ones, with their place in the list.
        let mut index = 0;
        let mut boxes: Vec<fairyflow_core::Bounds> = Vec::new();
        let mut found = None;
        for child in element.children() {
            if dragged.contains(child.id()) {
                continue;
            }
            let Some(rc) = resolved.get(child.id()) else {
                index += 1;
                continue;
            };
            if !rc.alive && !run.reserve() {
                index += 1;
                continue;
            }
            let (start, size) = along(&rc.bounds);
            if found.is_none() && pointer < start + size / 2.0 {
                found = Some((index, boxes.len()));
            }
            boxes.push(rc.bounds);
            index += 1;
        }
        let (index, before) = found.unwrap_or((index, boxes.len()));
        // The line sits halfway between the neighbours, or half a gap outside the ends.
        let position = match (before.checked_sub(1).map(|i| boxes[i]), boxes.get(before)) {
            (Some(a), Some(b)) => {
                let (sa, wa) = along(&a);
                (sa + wa + along(b).0) / 2.0
            }
            (Some(a), None) => {
                let (sa, wa) = along(&a);
                sa + wa + gap / 2.0
            }
            (None, Some(b)) => along(b).0 - gap / 2.0,
            (None, None) => {
                if row {
                    outline.x
                } else {
                    outline.y
                }
            }
        };
        let line = if row {
            [[position, outline.y], [position, outline.y + outline.h]]
        } else {
            [[outline.x, position], [outline.x + outline.w, position]]
        };
        Some(DropTarget { group, index, line })
    }

    /// Tells the browser a tool's element was committed, so it can go back to select (R-02).
    pub(crate) fn tool_finished(&mut self, id: &ElementId, tool: Tool) {
        self.send(ServerMessage::ToolFinished {
            id: id.to_string(),
            tool,
            session: self.tool_session,
        });
    }
}
