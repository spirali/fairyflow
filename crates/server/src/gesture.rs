//! Pointer gestures. While a gesture runs, ops are applied to a copy of the
//! scene; only the final state is committed, as one undo step.

use crate::arrow_edit::{self, AnchorTarget, EndChoice, SNAP_PIXELS};
use crate::echo;
use crate::node_edit::{self, HandleSide, PenNode};
use crate::protocol::NoticeAction;
use crate::protocol::{ArrowSide, NoticeLevel, OverlayAnchor, ServerMessage, Tool};
use crate::session::Session;
use ff2_core::eval::Affine;
use ff2_core::timeline::{Edit, EditContext, edit_properties, value_at};
use ff2_core::{
    Coord, Element, ElementId, ElementKind, Op, Placement, Property, Ratio, Rect, Relative,
    ResolvedScene, Scene, Stroke, Value,
};

/// A pointer movement under this many screen pixels is a click.
const CLICK_THRESHOLD: f64 = 4.0;
const CLICK_RECT: (Coord, Coord) = (Coord::from_pixels(200), Coord::from_pixels(100));

/// One element being dragged, as it was when the gesture began.
struct MoveItem {
    id: ElementId,
    /// Its position in its parent.
    local: (f64, f64),
    /// The position `x` and `y` report on the slide.
    slide: (f64, f64),
    /// Its relation, if it has one.
    relation: Option<Relative>,
    /// Converts a distance on the slide to the parent's coordinates.
    to_parent: Affine,
    /// The placement's two numbers at the playhead.
    slot: (f64, f64),
    /// Whether its position goes through the rules for animated properties.
    animated: bool,
    /// An arrow whose end is a fixed point, which moves with its start.
    arrow: Option<ff2_core::arrow::Arrow>,
    /// That end's two numbers at the playhead.
    end_slot: (f64, f64),
}

enum Kind {
    Move {
        items: Vec<MoveItem>,
        keep_relation: bool,
    },
    Draw,
    /// Drawing a new arrow from where the press began.
    DrawArrow {
        start: EndChoice,
        end: EndChoice,
    },
    /// Dragging one end of a selected arrow.
    DragEnd {
        id: ElementId,
        side: ArrowSide,
        /// The arrow as it was when the drag began.
        original: Box<Element>,
        keep_relation: bool,
        to_parent: Affine,
        choice: EndChoice,
        /// Whether the end keeps its relation with a new offset (Alt).
        offset_kept: bool,
    },
    /// Bending a selected arrow's two-node body by its middle.
    Bend {
        id: ElementId,
        original: Box<Element>,
        /// The body when the drag began, and the transform from its chord
        /// frame to the slide.
        body: ff2_core::Shape,
        to_slide: kurbo::Affine,
        bent: Option<ff2_core::Shape>,
    },
    /// Placing a pen node: a click makes a corner, a drag a smooth node.
    PenNode,
    /// Dragging the selected nodes of the shape in node editing.
    NodeDrag {
        original: Box<Element>,
        /// The shape on the slide when the drag began, and its frame.
        base: ff2_core::Shape,
        frame: kurbo::Affine,
        indexes: Vec<usize>,
    },
    /// Dragging one handle of a selected node.
    HandleDrag {
        original: Box<Element>,
        base: ff2_core::Shape,
        frame: kurbo::Affine,
        index: usize,
        side: HandleSide,
    },
    /// Selecting nodes inside a box.
    Marquee,
}

pub(crate) struct Gesture {
    kind: Kind,
    start: (f64, f64),
    active: bool,
    pub(crate) preview: Option<Scene>,
    ops: Vec<Op>,
    /// Ctrl is held: anchor dots show and the nearest one attaches.
    snap: bool,
    /// The anchor dots to show, the hot one first if any.
    pub(crate) anchors: Vec<OverlayAnchor>,
    /// The node marquee's box, while one is dragged.
    pub(crate) marquee: Option<crate::protocol::ElementBounds>,
}

impl Gesture {
    fn new(kind: Kind, start: (f64, f64), snap: bool) -> Gesture {
        Gesture {
            kind,
            start,
            active: false,
            preview: None,
            ops: Vec::new(),
            snap,
            anchors: Vec::new(),
            marquee: None,
        }
    }
}

impl Session {
    pub(crate) fn threshold(&self) -> f64 {
        let width = f64::from(self.document.settings().resolution.0);
        let css_width = self.viewport.as_ref().map_or(width, |v| v.css_width);
        CLICK_THRESHOLD * width / css_width
    }

    pub(crate) fn pointer_down(
        &mut self,
        x: f64,
        y: f64,
        tool: Tool,
        extend: bool,
        keep_relation: bool,
        snap: bool,
    ) {
        self.cancel_gesture();
        self.commit_editor();
        if self.console_busy() {
            // While a command runs, a press can only select.
            if tool == Tool::Select {
                self.select_at(x, y, extend, keep_relation);
                self.gesture = None;
            }
            return;
        }
        match tool {
            Tool::Rect => self.gesture = Some(Gesture::new(Kind::Draw, (x, y), snap)),
            Tool::Arrow => {
                let start = self.end_choice((x, y), snap, None);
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
            Tool::Select if self.shape_editing.node_edit.is_some() => {
                if self.press_node_edit(x, y, extend, keep_relation, snap) {
                    return;
                }
                // A press away from the shape leaves node editing, or starts a
                // marquee that selects nodes.
                self.gesture = Some(Gesture::new(Kind::Marquee, (x, y), false));
            }
            Tool::Select => {
                // Ctrl also extends a selection, but on a handle it snaps the end.
                if (snap || !extend) && self.press_arrow_end(x, y, keep_relation, snap) {
                    return;
                }
                self.select_at(x, y, extend, keep_relation);
            }
        }
    }

    /// Handles a press in node editing: on a selected node's handle, on a
    /// node, on an arrow's end, or on the shape itself.
    fn press_node_edit(
        &mut self,
        x: f64,
        y: f64,
        extend: bool,
        keep_relation: bool,
        snap: bool,
    ) -> bool {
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
        // An arrow's ends keep their own handles in node editing.
        if matches!(element.kind(), ElementKind::Arrow(_))
            && self.press_arrow_end(x, y, keep_relation, snap)
        {
            return true;
        }
        let on_shape = slide
            .nearest(kurbo::Point::new(x, y))
            .is_some_and(|n| n.distance <= reach);
        if on_shape {
            if let Some(editing) = self.shape_editing.node_edit.as_mut() {
                editing.selected.clear();
            }
            self.request_frame();
            return true;
        }
        false
    }

    /// How near a dot or handle the pointer must be, in slide units.
    fn snap_reach(&self) -> f64 {
        self.threshold() / CLICK_THRESHOLD * SNAP_PIXELS
    }

    /// Anchors near a point that an end may attach to.
    fn anchor_candidates(&self, point: (f64, f64), arrow: Option<&ElementId>) -> Vec<AnchorTarget> {
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        arrow_edit::candidates(scene, &self.resolved(), point, arrow)
    }

    /// Where an end goes for the pointer at `point`: the nearest anchor with
    /// Ctrl held, otherwise the point itself.
    fn end_choice(&self, point: (f64, f64), snap: bool, arrow: Option<&ElementId>) -> EndChoice {
        if !snap {
            return EndChoice::Point(point);
        }
        let candidates = self.anchor_candidates(point, arrow);
        match arrow_edit::nearest(&candidates, point, self.snap_reach()) {
            Some(target) => EndChoice::Attached(target.clone()),
            None => EndChoice::Point(point),
        }
    }

    /// The anchor dots near a point, marking the one an end would attach to.
    fn anchor_dots(
        &self,
        point: (f64, f64),
        arrow: Option<&ElementId>,
        chosen: &EndChoice,
    ) -> Vec<OverlayAnchor> {
        let hot = match chosen {
            EndChoice::Attached(t) => Some(t.point),
            EndChoice::Point(_) => None,
        };
        self.anchor_candidates(point, arrow)
            .into_iter()
            .map(|c| OverlayAnchor {
                x: c.point.0,
                y: c.point.1,
                hot: hot == Some(c.point),
            })
            .collect()
    }

    /// Starts bending the selected arrow if the press is on its middle handle.
    fn press_bend_handle(
        &mut self,
        id: &ElementId,
        resolved: &ResolvedScene,
        (x, y): (f64, f64),
        reach: f64,
    ) -> bool {
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let Some(mid) = arrow_edit::bend_handle(scene, resolved, id) else {
            return false;
        };
        if (mid.0 - x).hypot(mid.1 - y) > reach {
            return false;
        }
        let (Some(element), Some((to_slide, body))) = (
            scene.element(id),
            arrow_edit::body_frame(scene, resolved, id),
        ) else {
            return false;
        };
        let kind = Kind::Bend {
            id: id.clone(),
            original: Box::new(element.clone()),
            body,
            to_slide,
            bent: None,
        };
        self.gesture = Some(Gesture::new(kind, (x, y), false));
        true
    }

    /// Starts dragging an end of the one selected arrow if the press is on
    /// one of its handles.
    fn press_arrow_end(&mut self, x: f64, y: f64, keep_relation: bool, snap: bool) -> bool {
        let [id] = self.selection.as_slice() else {
            return false;
        };
        let id = id.clone();
        let resolved = self.resolved();
        let Some(current) = resolved.get(&id) else {
            return false;
        };
        let ff2_core::ResolvedKind::Arrow { start, end, .. } = &current.kind else {
            return false;
        };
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
            return self.press_bend_handle(&id, &resolved, (x, y), reach);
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
            id: id.clone(),
            side,
            original: Box::new(element.clone()),
            keep_relation,
            to_parent,
            choice: EndChoice::Point((x, y)),
            offset_kept: false,
        };
        self.gesture = Some(Gesture::new(kind, (x, y), snap));
        true
    }

    fn select_at(&mut self, x: f64, y: f64, extend: bool, keep_relation: bool) {
        let resolved = self.resolved();
        let hit = resolved.hit_test(x, y, &*self.context).cloned();
        match hit {
            None => {
                if !extend && !self.selection.is_empty() {
                    self.selection.clear();
                    self.publish_state();
                    self.request_frame();
                }
                return;
            }
            Some(id) => {
                // A child picked from the tree can be pressed on directly.
                let pressed = resolved
                    .hit_leaf(x, y, &*self.context)
                    .cloned()
                    .unwrap_or_else(|| id.clone());
                let inside_selection = {
                    let scene = self
                        .document
                        .scene(&self.current_scene)
                        .expect("the current scene exists");
                    self.selection
                        .iter()
                        .any(|selected| scene.is_within(&pressed, selected))
                };
                let selected = inside_selection || self.selection.contains(&id);
                if extend && selected {
                    self.selection.retain(|s| s != &id);
                } else if extend {
                    self.selection.push(id);
                } else if !selected {
                    self.selection = vec![id];
                }
                self.publish_state();
                self.request_frame();
            }
        }
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let at = (self.timeline.index(), self.timeline.ms());
        let (items, stacked) =
            move_items(scene, &resolved, &self.selection, at, self.timeline.record);
        if stacked && items.is_empty() {
            return self.refuse("pointer_down", ff2_core::OpError::PlacementInStack);
        }
        if !items.is_empty() {
            let kind = Kind::Move {
                items,
                keep_relation,
            };
            self.gesture = Some(Gesture::new(kind, (x, y), false));
        }
    }

    pub(crate) fn pointer_move(&mut self, x: f64, y: f64, snap: bool) {
        if let Some(gesture) = self.gesture.as_mut() {
            gesture.snap = snap;
        } else if let Some(pen) = self.shape_editing.pen.as_mut() {
            // Moving without a press previews the pen's next segment.
            pen.hover = Some((x, y));
            self.update_pen_preview();
            return;
        }
        self.update_gesture(x, y);
    }

    pub(crate) fn pointer_up(&mut self, x: f64, y: f64, snap: bool) {
        if let Some(gesture) = self.gesture.as_mut() {
            gesture.snap = snap;
        }
        self.update_gesture(x, y);
        let Some(gesture) = self.gesture.take() else {
            return;
        };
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
                let id = element.id().clone();
                let text = format!("Arrow({}, {})", start.expression(), end.expression());
                match self.commit(gesture.ops) {
                    Ok(()) => {
                        self.echo(text);
                        self.remember_element_id(&id);
                        self.selection = vec![id];
                        self.publish_state();
                        self.request_frame();
                    }
                    Err(error) => self.refuse("pointer_up", error),
                }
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
                bent: Some(bent),
                ..
            } => {
                if !gesture.active || gesture.ops.is_empty() {
                    self.request_frame();
                    return;
                }
                // Handles are echoed in slide units, as the console shows them.
                let slide = |handle: Option<(Coord, Coord)>| {
                    let (hx, hy) = handle.map_or((0.0, 0.0), |(x, y)| (x.to_f64(), y.to_f64()));
                    let v = to_slide * kurbo::Vec2::new(hx, hy).to_point()
                        - to_slide * kurbo::Point::ORIGIN;
                    arrow_edit::point_expression((v.x, v.y))
                };
                let nodes = bent.nodes();
                let text = format!(
                    "{id}.nodes[0].out = {}\n{id}.nodes[-1].in_ = {}",
                    slide(nodes[0].out_handle()),
                    slide(nodes[1].in_handle())
                );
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
                keep_relation,
                choice,
                offset_kept,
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
                let had_relation = arrow_edit::end_relation(&original, side).is_some();
                let value = match (&choice, offset_kept) {
                    (EndChoice::Point(p), true) => {
                        // Alt kept the relation; echo it with its new offset.
                        gesture
                            .preview
                            .as_ref()
                            .and_then(|scene| scene.element(&id))
                            .and_then(|e| arrow_edit::end_relation(e, side).cloned())
                            .map_or_else(
                                || arrow_edit::point_expression(*p),
                                |r| {
                                    arrow_edit::anchor_expression(
                                        &r.reference,
                                        r.anchor,
                                        r.dx,
                                        r.dy,
                                    )
                                },
                            )
                    }
                    _ => choice.expression(),
                };
                let detached =
                    had_relation && !keep_relation && matches!(choice, EndChoice::Point(_));
                match self.commit(gesture.ops) {
                    Ok(()) => {
                        self.echo(format!("{id}.{name} = {value}"));
                        if detached {
                            self.notice(
                                NoticeLevel::Info,
                                "Dragging replaced a relation with a fixed position. Hold Alt to keep it.",
                                Some(NoticeAction::Undo),
                            );
                        }
                        self.request_frame();
                    }
                    Err(error) => self.refuse("pointer_up", error),
                }
            }
            Kind::Move {
                items,
                keep_relation,
            } => {
                if gesture.active && !gesture.ops.is_empty() {
                    self.send(ServerMessage::EditHint { text: None });
                    let (dx, dy) = (x - gesture.start.0, y - gesture.start.1);
                    let mut ops = gesture.ops;
                    let mut moved_ms = None;
                    // While dragging, a transition is shown in place. Now it is made.
                    if items.iter().any(|item| item.animated) {
                        let Some(edit) = self.move_ops(&items, keep_relation, dx, dy, false) else {
                            return;
                        };
                        ops = edit.ops;
                        moved_ms = edit.moved_ms;
                    }
                    let detached =
                        !keep_relation && items.iter().any(|i| i.relation.is_some() && !i.animated);
                    let text = move_echo(&items, keep_relation, gesture.start, (x, y));
                    match self.commit(ops) {
                        Ok(()) => {
                            self.echo(text);
                            if let Some(ms) = moved_ms {
                                self.move_playhead_within_segment(ms);
                            }
                            if detached {
                                self.notice(
                                    NoticeLevel::Info,
                                    "Dragging replaced a relation with a fixed position. Hold Alt to keep it.",
                                    Some(NoticeAction::Undo),
                                );
                            }
                        }
                        Err(error) => self.refuse("pointer_up", error),
                    }
                } else {
                    self.request_frame();
                }
            }
            Kind::Draw => {
                let ops = if gesture.active {
                    gesture.ops
                } else {
                    let (w, h) = CLICK_RECT;
                    match (Coord::from_f64(x), Coord::from_f64(y)) {
                        (Ok(left), Ok(top)) => vec![self.insert_rect_op((left, top), (w, h))],
                        _ => return,
                    }
                };
                let Some(Op::InsertElement { element, .. }) = ops.first() else {
                    return;
                };
                let id = element.id().clone();
                let (ElementKind::Rect(rect), Placement::Absolute { x: left, y: top }) =
                    (element.kind(), element.placement())
                else {
                    return;
                };
                let text = echo::draw(*left, *top, rect);
                match self.commit(ops) {
                    Ok(()) => {
                        self.echo(text);
                        self.remember_element_id(&id);
                        self.selection = vec![id];
                        self.publish_state();
                        self.request_frame();
                    }
                    Err(error) => self.refuse("pointer_up", error),
                }
            }
        }
    }

    pub(crate) fn cancel_gesture(&mut self) {
        if self.gesture.take().is_some() {
            self.send(ServerMessage::EditHint { text: None });
            self.request_frame();
        }
    }

    fn insert_rect_op(&self, position: (Coord, Coord), size: (Coord, Coord)) -> Op {
        let defaults = &self.document.settings().defaults;
        let stroke = defaults
            .stroke
            .filter(|_| defaults.stroke_width > Coord::ZERO)
            .map(|color| Stroke {
                color,
                width: defaults.stroke_width,
            });
        let rect = Rect::new(size, defaults.fill, stroke, defaults.corner_radius);
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        Op::InsertElement {
            scene: self.current_scene.clone(),
            parent: None,
            index: scene.elements().len(),
            element: Element::new(
                self.peek_element_id("rect"),
                Placement::at(position.0, position.1),
                ElementKind::Rect(rect),
            ),
        }
    }

    fn update_gesture(&mut self, x: f64, y: f64) {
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
        let mut anchors = Vec::new();
        let mut chosen = None;
        let gesture = self.gesture.as_ref().expect("checked above");
        let ops = match &gesture.kind {
            Kind::DrawArrow { start: from, .. } => {
                let end = self.end_choice((x, y), snap, None);
                if snap {
                    anchors = self.anchor_dots((x, y), None, &end);
                }
                let defaults = &self.document.settings().defaults;
                let stroke = Stroke {
                    color: defaults.stroke.unwrap_or(defaults.fill),
                    width: if defaults.stroke_width > Coord::ZERO {
                        defaults.stroke_width
                    } else {
                        Coord::from_pixels(2)
                    },
                };
                let id = self.peek_element_id("arrow");
                let scene = self
                    .document
                    .scene(&scene_id)
                    .expect("the current scene exists");
                let ops = arrow_edit::new_arrow(id, from, &end, stroke)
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
            Kind::PenNode | Kind::Marquee => Vec::new(),
            Kind::NodeDrag {
                original,
                base,
                frame,
                indexes,
            } => {
                let moved = node_edit::moved_nodes(base, indexes, kurbo::Vec2::new(dx, dy));
                moved
                    .and_then(|slide| node_edit::mapped(&slide, frame.inverse()))
                    .and_then(|local| self.shape_ops(original, &local, &mut hint))
                    .unwrap_or_default()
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
                    .and_then(|slide| node_edit::mapped(&slide, frame.inverse()))
                    .and_then(|local| self.shape_ops(original, &local, &mut hint))
                    .unwrap_or_default()
            }
            Kind::Bend {
                original,
                body,
                to_slide,
                ..
            } => {
                // The drag on the slide, in the body's chord frame.
                let delta = to_slide.inverse() * kurbo::Point::new(dx, dy)
                    - to_slide.inverse() * kurbo::Point::ORIGIN;
                let Some(bent) = arrow_edit::bent_body(body, delta) else {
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
                id,
                side,
                original,
                keep_relation,
                to_parent,
                ..
            } => {
                let choice = self.end_choice((x, y), snap, Some(id));
                if snap {
                    anchors = self.anchor_dots((x, y), Some(id), &choice);
                }
                let relation = arrow_edit::end_relation(original, *side);
                let offset_kept =
                    *keep_relation && relation.is_some() && matches!(choice, EndChoice::Point(_));
                let ops = self
                    .end_ops(
                        original,
                        *side,
                        &choice,
                        offset_kept,
                        *to_parent,
                        (dx, dy),
                        &mut hint,
                    )
                    .unwrap_or_default();
                chosen = Some(choice);
                if let Some(Gesture {
                    kind:
                        Kind::DragEnd {
                            offset_kept: kept, ..
                        },
                    ..
                }) = self.gesture.as_mut()
                {
                    *kept = offset_kept;
                }
                ops
            }
            Kind::Move {
                items,
                keep_relation,
            } => {
                if dx == 0.0 && dy == 0.0 {
                    Vec::new()
                } else {
                    let Some(edit) = self.move_ops(items, *keep_relation, dx, dy, true) else {
                        return;
                    };
                    hint = edit.hint;
                    edit.ops
                }
            }
            Kind::Draw => {
                let positive = |value: Coord| value.max(Coord::from_hundredths(1));
                let (Ok(left), Ok(top), Ok(w), Ok(h)) = (
                    Coord::from_f64(start.0.min(x)),
                    Coord::from_f64(start.1.min(y)),
                    Coord::from_f64(dx.abs()),
                    Coord::from_f64(dy.abs()),
                ) else {
                    return;
                };
                vec![self.insert_rect_op((left, top), (positive(w), positive(h)))]
            }
        };
        let preview = self.document.preview_scene(&scene_id, &ops).ok();
        if let Some(gesture) = self.gesture.as_mut() {
            gesture.ops = ops;
            gesture.preview = preview;
            gesture.anchors = anchors;
            if matches!(gesture.kind, Kind::Marquee) {
                gesture.marquee = Some(node_edit::marquee_box(start, (x, y)));
            }
            if let Some(choice) = chosen {
                match &mut gesture.kind {
                    Kind::DrawArrow { end, .. } => *end = choice,
                    Kind::DragEnd { choice: c, .. } => *c = choice,
                    _ => {}
                }
            }
        }
        self.send(ServerMessage::EditHint { text: hint });
        self.request_frame();
    }
}

/// The elements a drag moves. An element inside another selected one moves
/// with it, and a stack's child cannot be moved. Also says if any were in a stack.
fn move_items(
    scene: &Scene,
    resolved: &ResolvedScene,
    selection: &[ElementId],
    at: (usize, f64),
    record: bool,
) -> (Vec<MoveItem>, bool) {
    let mut stacked = false;
    let mut items = Vec::new();
    for id in selection {
        if selection
            .iter()
            .any(|other| other != id && scene.is_within(id, other))
        {
            continue;
        }
        let (Some((parent, _)), Some(element), Some(current)) =
            (scene.locate(id), scene.element(id), resolved.get(id))
        else {
            continue;
        };
        if parent.is_some_and(|p| p.kind().lays_out()) {
            stacked = true;
            continue;
        }
        let Some(to_parent) = resolved.parent_transform(current).inverse() else {
            continue;
        };
        let relation = match element.placement() {
            Placement::Relative(relative) => Some(relative.clone()),
            Placement::Absolute { .. } | Placement::Auto { .. } => None,
        };
        let slot_of = |property| {
            value_at(scene, element, property, at)
                .as_number()
                .unwrap_or_default()
        };
        let has_track =
            element.track(Property::X).is_some() || element.track(Property::Y).is_some();
        // An automatically placed element has no stored position: it is where it is shown.
        let shown = matches!(element.placement(), Placement::Auto { .. }) && !has_track;
        let slot = if shown {
            (current.local.x, current.local.y)
        } else {
            (slot_of(Property::X), slot_of(Property::Y))
        };
        let arrow = match element.kind() {
            ElementKind::Arrow(arrow) if !arrow.end().placement.is_relative() => {
                Some(arrow.clone())
            }
            _ => None,
        };
        items.push(MoveItem {
            arrow,
            end_slot: (slot_of(Property::EndX), slot_of(Property::EndY)),
            slot,
            animated: record || has_track,
            id: id.clone(),
            local: (current.local.x, current.local.y),
            slide: current.slide_position(),
            relation,
            to_parent,
        });
    }
    (items, stacked)
}

impl Session {
    /// The ops for moving items by a distance on the slide. Animated positions
    /// follow the editing rules, and the rest change their placement.
    fn move_ops(
        &self,
        items: &[MoveItem],
        keep_relation: bool,
        dx: f64,
        dy: f64,
        preview: bool,
    ) -> Option<Edit> {
        let mut edit = Edit::default();
        let mut edits = Vec::new();
        for item in items {
            if item.animated {
                let (local_dx, local_dy) = local_delta(item, dx, dy);
                let mut axis = |property, value: f64, delta: f64| {
                    if delta != 0.0 {
                        let number = Ratio::from_f64(value).ok()?;
                        edits.push((item.id.clone(), property, Value::Number(number)));
                    }
                    Some(())
                };
                axis(Property::X, item.slot.0 + local_dx, local_dx)?;
                axis(Property::Y, item.slot.1 + local_dy, local_dy)?;
                if item.arrow.is_some() {
                    axis(Property::EndX, item.end_slot.0 + local_dx, local_dx)?;
                    axis(Property::EndY, item.end_slot.1 + local_dy, local_dy)?;
                }
            } else {
                edit.ops.push(Op::SetPlacement {
                    scene: self.current_scene.clone(),
                    id: item.id.clone(),
                    placement: moved_placement(item, keep_relation, dx, dy)?,
                });
                if let Some(arrow) = &item.arrow
                    && let Placement::Absolute { x, y } = arrow.end().placement
                {
                    let (local_dx, local_dy) = local_delta(item, dx, dy);
                    let mut moved = arrow.clone();
                    moved.set_end(ff2_core::arrow::ArrowEnd {
                        placement: Placement::at(
                            Coord::from_f64(x.to_f64() + local_dx).ok()?,
                            Coord::from_f64(y.to_f64() + local_dy).ok()?,
                        ),
                        gap: arrow.end().gap,
                    });
                    edit.ops.push(Op::SetElementKind {
                        scene: self.current_scene.clone(),
                        id: item.id.clone(),
                        kind: ElementKind::Arrow(moved),
                    });
                }
            }
        }
        if !edits.is_empty() {
            let scene = self.document.scene(&self.current_scene)?;
            let resolved = self.resolved();
            let context = EditContext {
                playhead: (self.timeline.index(), self.timeline.ms()),
                record: self.timeline.record,
                defaults: &self.document.settings().defaults,
                preview,
                resolved: Some(&resolved),
            };
            let animated = edit_properties(scene, &edits, context).ok()?;
            edit.ops.extend(animated.ops);
            edit.hint = animated.hint;
            edit.moved_ms = animated.moved_ms;
        }
        Some(edit)
    }
}

impl Session {
    /// The ops putting one end of an arrow where the drag has taken it. With
    /// record on, or an end already animated, a fixed end or a kept offset
    /// goes through the editing rules for animated properties (FR-021).
    #[allow(clippy::too_many_arguments)]
    fn end_ops(
        &self,
        original: &Element,
        side: ArrowSide,
        choice: &EndChoice,
        offset_kept: bool,
        to_parent: Affine,
        (dx, dy): (f64, f64),
        hint: &mut Option<String>,
    ) -> Option<Vec<Op>> {
        let local = (
            to_parent.a * dx + to_parent.c * dy,
            to_parent.b * dx + to_parent.d * dy,
        );
        let relation = arrow_edit::end_relation(original, side);
        let (px, py) = match side {
            ArrowSide::Start => (Property::X, Property::Y),
            ArrowSide::End => (Property::EndX, Property::EndY),
        };
        let scene = self.document.scene(&self.current_scene)?;
        let at = (self.timeline.index(), self.timeline.ms());
        let animated =
            self.timeline.record || original.track(px).is_some() || original.track(py).is_some();
        // The placement's two numbers: a fixed point, or a kept offset.
        let numbers = match (choice, offset_kept, relation) {
            (EndChoice::Point(_), true, Some(_)) => {
                let slot = |p| {
                    value_at(scene, original, p, at)
                        .as_number()
                        .unwrap_or_default()
                };
                Some((slot(px) + local.0, slot(py) + local.1))
            }
            (EndChoice::Point(p), false, None) => Some(to_parent.apply(p.0, p.1)),
            _ => None,
        };
        if animated && let Some((nx, ny)) = numbers {
            let edits = vec![
                (
                    original.id().clone(),
                    px,
                    Value::Number(Ratio::from_f64(nx).ok()?),
                ),
                (
                    original.id().clone(),
                    py,
                    Value::Number(Ratio::from_f64(ny).ok()?),
                ),
            ];
            let context = EditContext {
                playhead: at,
                record: self.timeline.record,
                defaults: &self.document.settings().defaults,
                preview: true,
                resolved: None,
            };
            let edit = edit_properties(scene, &edits, context).ok()?;
            *hint = edit.hint;
            return Some(edit.ops);
        }
        let placement = match (choice, offset_kept, relation) {
            (EndChoice::Point(_), true, Some(relation)) => Placement::Relative(Relative {
                dx: Coord::from_f64(relation.dx.to_f64() + local.0).ok()?,
                dy: Coord::from_f64(relation.dy.to_f64() + local.1).ok()?,
                ..relation.clone()
            }),
            _ => choice.placement(side, |p| to_parent.apply(p.0, p.1))?,
        };
        arrow_edit::set_end_op(&self.current_scene, original, side, placement).map(|op| vec![op])
    }
}

fn local_delta(item: &MoveItem, dx: f64, dy: f64) -> (f64, f64) {
    let matrix = item.to_parent;
    (matrix.a * dx + matrix.c * dy, matrix.b * dx + matrix.d * dy)
}

fn moved_placement(item: &MoveItem, keep_relation: bool, dx: f64, dy: f64) -> Option<Placement> {
    let matrix = item.to_parent;
    let (local_dx, local_dy) = (matrix.a * dx + matrix.c * dy, matrix.b * dx + matrix.d * dy);
    if let (Some(relation), true) = (&item.relation, keep_relation) {
        return Some(Placement::Relative(Relative {
            dx: Coord::from_f64(relation.dx.to_f64() + local_dx).ok()?,
            dy: Coord::from_f64(relation.dy.to_f64() + local_dy).ok()?,
            ..relation.clone()
        }));
    }
    Some(Placement::at(
        Coord::from_f64(item.local.0 + local_dx).ok()?,
        Coord::from_f64(item.local.1 + local_dy).ok()?,
    ))
}

/// The echo of a committed move. Elements that lost a relation are fixed in
/// place; everything else moved by the same distance on the slide.
fn move_echo(
    items: &[MoveItem],
    keep_relation: bool,
    start: (f64, f64),
    end: (f64, f64),
) -> String {
    let (dx, dy) = (end.0 - start.0, end.1 - start.1);
    let coord = |value: f64| Coord::from_f64(value).unwrap_or(Coord::ZERO);
    let (detached, moved): (Vec<&MoveItem>, Vec<&MoveItem>) = items
        .iter()
        .partition(|item| item.relation.is_some() && !keep_relation && !item.animated);
    let mut lines: Vec<String> = detached
        .iter()
        .map(|item| echo::place(&item.id, coord(item.slide.0 + dx), coord(item.slide.1 + dy)))
        .collect();
    if !moved.is_empty() {
        let ids: Vec<ElementId> = moved.iter().map(|item| item.id.clone()).collect();
        lines.push(echo::move_elements(&ids, coord(dx), coord(dy)));
    }
    lines.join("\n")
}
