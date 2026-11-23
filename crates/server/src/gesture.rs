//! Pointer gestures. While a gesture runs, ops are applied to a copy of the
//! scene; only the final state is committed, as one undo step.

use crate::echo;
use crate::node_edit::{self, HandleSide, PenNode};
use crate::path_ends::{self, EndChoice, SNAP_PIXELS};
use crate::protocol::{ArrowSide, ElementBounds, OverlayAnchor, ServerMessage, Tool};
use crate::session::Session;
use ff2_core::eval::Affine;
use ff2_core::timeline::{Edit, EditContext, edit_properties, value_at};
use ff2_core::{
    Coord, Element, ElementId, ElementKind, Op, Placement, Property, Ratio, Rect, ResolvedScene,
    Scene, Stroke, Value,
};

/// A pointer movement under this many screen pixels is a click.
const CLICK_THRESHOLD: f64 = 4.0;
const CLICK_RECT: (Coord, Coord) = (Coord::from_pixels(200), Coord::from_pixels(100));

mod resize;

use resize::{ResizeDrag, resize_echo};

/// One element being dragged, as it was when the gesture began.
#[derive(Clone)]
struct MoveItem {
    id: ElementId,
    /// Its position in its parent.
    local: (f64, f64),
    /// Converts a distance on the slide to the parent's coordinates.
    to_parent: Affine,
    /// The placement's two numbers at the playhead.
    slot: (f64, f64),
    /// Whether its position goes through the rules for animated properties.
    animated: bool,
    /// A pinned path whose end is a fixed point, which moves with its start.
    arrow: Option<ff2_core::Path>,
    /// That end's two numbers at the playhead.
    end_slot: (f64, f64),
}

/// What a draw gesture makes (research R-05).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DrawShape {
    Rect,
    Ellipse,
    Line,
    /// An image at `path`, whose own size is `size`.
    Image {
        path: String,
        size: (f64, f64),
    },
}

impl DrawShape {
    fn tool(&self) -> Tool {
        match self {
            DrawShape::Rect => Tool::Rect,
            DrawShape::Ellipse => Tool::Ellipse,
            DrawShape::Line => Tool::Line,
            DrawShape::Image { .. } => Tool::Image,
        }
    }
}

/// Where a dragged element would go in a row or column (research R-11).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DropTarget {
    pub group: ElementId,
    /// The position among the group's children, counted without the dragged ones.
    pub index: usize,
    pub line: [[f64; 2]; 2],
}

enum Kind {
    Move {
        items: Vec<MoveItem>,
        /// The row or column the pointer is over, unless Shift is held.
        drop: Option<DropTarget>,
    },
    /// Dragging a child of a row or column: reordered inside it, taken out outside it.
    Child {
        id: ElementId,
        group: ElementId,
        /// Its box and the position `x`, `y` report, when the drag began.
        bounds: ff2_core::Bounds,
        slide: (f64, f64),
        /// Inside the group: where it goes. Outside: `None`.
        drop: Option<DropTarget>,
    },
    Draw {
        shape: DrawShape,
    },
    /// Drawing a new arrow from where the press began.
    DrawArrow {
        start: EndChoice,
        end: EndChoice,
    },
    /// Dragging a resize handle of the selected element (feature 022).
    Resize(Box<ResizeDrag>),
    /// Dragging one end of a selected arrow.
    DragEnd {
        id: ElementId,
        side: ArrowSide,
        /// The arrow as it was when the drag began.
        original: Box<Element>,
        to_parent: Affine,
        choice: EndChoice,
    },
    /// Bending one segment of a path with the node tool (feature 012, research R-06).
    Bend {
        id: ElementId,
        original: Box<Element>,
        /// The shape when the drag began, and the transform from its frame to the slide.
        body: ff2_core::Shape,
        to_slide: kurbo::Affine,
        /// The segment pressed and where on it, as a curve parameter.
        segment: usize,
        t: f64,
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
    /// Selecting elements with a box dragged from empty canvas (feature 015, R-16). `base` is the
    /// selection kept when extending, and restored on cancel.
    SelectBox {
        base: Vec<ElementId>,
        before: Vec<ElementId>,
    },
    /// Choosing where a new text or code element goes: a click, or a box whose top-left is used.
    Place {
        tool: Tool,
    },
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
    /// Shift is held (R-03).
    constrain: bool,
    /// Alt is held: a selection box takes only what it encloses.
    enclose: bool,
    /// The outline of a row or column child being dragged.
    pub(crate) ghost: Option<crate::protocol::ElementBounds>,
    /// A Ctrl or Shift press on a selected element: it leaves the selection on release if the
    /// pointer never moved, so a drag can still take the whole selection (feature 016, R-12).
    deselect_on_click: Option<ElementId>,
}

impl Gesture {
    /// Whether the drag is moving elements or path nodes, which may stretch relations.
    pub(crate) fn moves(&self) -> bool {
        self.active
            && matches!(
                self.kind,
                Kind::Move { .. } | Kind::DragEnd { .. } | Kind::NodeDrag { .. }
            )
    }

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
            constrain: false,
            enclose: false,
            ghost: None,
            deselect_on_click: None,
        }
    }
}

/// The box between two points, clipped to the slide.
fn clipped_box(a: (f64, f64), b: (f64, f64), (w, h): (f64, f64)) -> ElementBounds {
    let clamp = |(x, y): (f64, f64)| (x.clamp(0.0, w), y.clamp(0.0, h));
    node_edit::marquee_box(clamp(a), clamp(b))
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
        snap: bool,
        image: Option<String>,
    ) {
        self.cancel_gesture();
        self.commit_editor();
        if self.console_busy() {
            // While a command runs, a press can only select.
            if tool == Tool::Select {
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
            Tool::Select if self.shape_editing.node_edit.is_some() => {
                if self.press_node_edit(x, y, extend, snap) {
                    return;
                }
                // A press away from the shape leaves node editing, or starts a
                // marquee that selects nodes.
                self.gesture = Some(Gesture::new(Kind::Marquee, (x, y), false));
            }
            Tool::Text | Tool::Code => {
                // On an element of the same kind, the tool edits it instead (spec edge case).
                let hit = self.hit_at(x, y, true);
                let same = hit.as_ref().and_then(|id| {
                    let scene = self.document.scene(&self.current_scene)?;
                    let element = scene.element(id)?;
                    let matches = match element.kind() {
                        ElementKind::Text(_) => tool == Tool::Text,
                        ElementKind::Code(_) => tool == Tool::Code,
                        _ => false,
                    };
                    matches.then(|| id.clone())
                });
                match same {
                    Some(id) => self.open_editor(id),
                    None => self.gesture = Some(Gesture::new(Kind::Place { tool }, (x, y), false)),
                }
            }
            Tool::Image => {
                use ff2_core::eval::Measurer;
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
    fn press_node_tool(&mut self, x: f64, y: f64, extend: bool, snap: bool) {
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
    fn press_node_edit(&mut self, x: f64, y: f64, extend: bool, snap: bool) -> bool {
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
            let stored = node_edit::mapped(&slide, frame.inverse());
            if let Some(body) = stored {
                let kind = Kind::Bend {
                    id: element.id().clone(),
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
    fn snap_reach(&self) -> f64 {
        self.threshold() / CLICK_THRESHOLD * SNAP_PIXELS
    }

    /// Where an end goes for the pointer at `point`.
    fn end_choice(&self, point: (f64, f64)) -> EndChoice {
        EndChoice::Point(point)
    }

    /// Starts dragging an end of the one selected arrow if the press is on
    /// one of its handles.
    fn press_arrow_end(&mut self, x: f64, y: f64, snap: bool) -> bool {
        let [id] = self.selection.as_slice() else {
            return false;
        };
        let id = id.clone();
        let resolved = self.resolved();
        let Some(current) = resolved.get(&id) else {
            return false;
        };
        let ff2_core::ResolvedKind::Path {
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
            id: id.clone(),
            side,
            original: Box::new(element.clone()),
            to_parent,
            choice: EndChoice::Point((x, y)),
        };
        self.gesture = Some(Gesture::new(kind, (x, y), snap));
        true
    }

    fn select_at(&mut self, x: f64, y: f64, extend: bool) {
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
                let pressed = self.hit_at(x, y, true).unwrap_or_else(|| id.clone());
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
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let at = (self.timeline.index(), self.timeline.ms());
        let (items, stacked) =
            move_items(scene, &resolved, &self.selection, at, self.timeline.record);
        if stacked && items.is_empty() {
            // One child of a row or column: reordered or taken out (research R-11).
            if let [id] = self.selection.as_slice()
                && let Some((Some(parent), _)) = scene.locate(id)
                && parent.kind().lays_out()
                && let Some(current) = resolved.get(id)
            {
                let kind = Kind::Child {
                    id: id.clone(),
                    group: parent.id().clone(),
                    bounds: current.bounds,
                    slide: current.slide_position(),
                    drop: None,
                };
                let mut gesture = Gesture::new(kind, (x, y), false);
                gesture.deselect_on_click = deselect;
                self.gesture = Some(gesture);
                return;
            }
            return self.refuse("pointer_down", ff2_core::OpError::PlacementInStack);
        }
        if !items.is_empty() {
            let kind = Kind::Move { items, drop: None };
            let mut gesture = Gesture::new(kind, (x, y), false);
            gesture.deselect_on_click = deselect;
            self.gesture = Some(gesture);
        }
    }

    pub(crate) fn pointer_move(&mut self, x: f64, y: f64, snap: bool, constrain: bool, alt: bool) {
        if let Some(gesture) = self.gesture.as_mut() {
            gesture.snap = snap;
            gesture.constrain = constrain;
            gesture.enclose = alt;
        } else if let Some(pen) = self.shape_editing.pen.as_mut() {
            // Moving without a press previews the pen's next segment.
            pen.hover = Some((x, y));
            self.update_pen_preview();
            return;
        } else if self.shape_editing.node_edit.is_some() {
            // The node tool shows what a press would grab (design addendum).
            let reach = self.snap_reach();
            self.update_node_hover(x, y, reach);
            return;
        }
        self.update_gesture(x, y);
    }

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
                let id = element.id().clone();
                let text = format!("Arrow({}, {})", start.expression(), end.expression());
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
                let moved = if copying { "_c" } else { id.as_str() };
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
                    let ids = [id.clone()];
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
                let ids: Vec<ElementId> = items.iter().map(|i| i.id.clone()).collect();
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
                let ids: Vec<ElementId> = items.iter().map(|i| i.id.clone()).collect();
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
                    Err(error) => self.refuse("pointer_up", error),
                }
                self.request_frame();
            }
            Kind::Draw { shape } => {
                let ops = if gesture.active {
                    gesture.ops
                } else {
                    // A click makes the shape at its default size (FR-003).
                    // Where the pointer was released, as the rectangle tool always did.
                    self.insert_shape_op(&shape, (x, y), None, false)
                        .into_iter()
                        .collect()
                };
                let Some(Op::InsertElement {
                    element,
                    parent,
                    index,
                    ..
                }) = ops.first()
                else {
                    return;
                };
                let id = element.id().clone();
                let text = match parent {
                    Some(group) => echo::shape_in(group, *index, element),
                    None => echo::shape(element),
                };
                let Some(text) = text else {
                    return;
                };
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

    /// Opens a pending editor for a new text or code element at a point (research R-04).
    fn start_new_text(&mut self, tool: Tool, left: f64, top: f64) {
        let (Ok(x), Ok(y)) = (Coord::from_f64(left), Coord::from_f64(top)) else {
            return;
        };
        let defaults = &self.document.settings().defaults;
        // The pending element shows the style the created element will get from the defaults.
        let (kind, height) = if tool == Tool::Code {
            let (style, theme) = defaults.code_style();
            let height = style.size.to_f64();
            (
                ElementKind::Code(ff2_core::Code::new("", "text", theme, style)),
                height,
            )
        } else {
            let style = defaults.text_style();
            let height = style.size.to_f64();
            (ElementKind::Text(ff2_core::Text::new("", style)), height)
        };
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
            caret: [x.to_f64(), y.to_f64(), height],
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
        let is_run = |element: &Element| matches!(element.kind(), ElementKind::Group(g) if g.direction().is_some());
        let element = scene.element(selected)?;
        if is_run(element) {
            return Some((element.id().clone(), element.children().len()));
        }
        let (Some(parent), _) = scene.locate(selected)? else {
            return None;
        };
        let index = parent.children().iter().position(|c| c.id() == selected)?;
        is_run(parent).then(|| (parent.id().clone(), index + 1))
    }

    /// The row or column a new element made at `point` goes into, with its place among the
    /// children: the lone selected row or column, or the one holding the lone selected child.
    /// Only inside its outline (or the dashed box of an empty one).
    pub(crate) fn creation_target(&self, point: (f64, f64)) -> Option<DropTarget> {
        let [selected] = self.selection.as_slice() else {
            return None;
        };
        let scene = self.document.scene(&self.current_scene)?;
        let is_run = |element: &Element| matches!(element.kind(), ElementKind::Group(g) if g.direction().is_some());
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
        let b = crate::layout_overlay::placeholder_box(scene, &self.resolved(), id)?;
        let inside =
            point.0 >= b.x && point.0 <= b.x + b.w && point.1 >= b.y && point.1 <= b.y + b.h;
        inside.then(|| DropTarget {
            group: id.clone(),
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
        Some((target.group.clone(), target.line))
    }

    /// The innermost row or column under `point` that none of `dragged` is or holds, with the
    /// place among its children and the insertion line (FR-014, FR-018). With `only`, just
    /// that row or column counts.
    fn drop_target_at(
        &self,
        point: (f64, f64),
        dragged: &[ElementId],
        only: Option<&ElementId>,
    ) -> Option<DropTarget> {
        let scene = self.document.scene(&self.current_scene)?;
        let resolved = ff2_core::evaluate_with(
            scene,
            self.document.settings(),
            self.timeline.index(),
            self.timeline.ms(),
            &*self.context,
            &self.calls_for(&self.current_scene),
            &self.document.place_for(scene),
        );
        let inside = |b: &ff2_core::Bounds| {
            point.0 >= b.x && point.0 <= b.x + b.w && point.1 >= b.y && point.1 <= b.y + b.h
        };
        let mut candidates: Vec<ElementId> = Vec::new();
        scene.walk(&mut |element| {
            let is_run = matches!(element.kind(), ElementKind::Group(g) if g.direction().is_some());
            let id = element.id();
            let excluded = dragged.iter().any(|d| d == id || scene.is_within(id, d));
            let allowed = only.is_none_or(|o| o == id);
            if is_run && !excluded && allowed && resolved.bounds_of(id).is_some_and(|b| inside(&b))
            {
                candidates.push(id.clone());
            }
        });
        // The innermost: no other candidate inside it.
        let group = candidates
            .iter()
            .find(|c| !candidates.iter().any(|o| o != *c && scene.is_within(o, c)))?
            .clone();
        let element = scene.element(&group)?;
        let ElementKind::Group(run) = element.kind() else {
            return None;
        };
        let row = run.direction() == Some(ff2_core::Direction::Row);
        let outline = resolved.bounds_of(&group)?;
        let gap = run.gap().to_f64();
        let along = |b: &ff2_core::Bounds| if row { (b.x, b.w) } else { (b.y, b.h) };
        let pointer = if row { point.0 } else { point.1 };
        // Children that take up room, without the dragged ones, with their place in the list.
        let mut index = 0;
        let mut boxes: Vec<ff2_core::Bounds> = Vec::new();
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

    pub(crate) fn cancel_gesture(&mut self) {
        if let Some(gesture) = self.gesture.take() {
            // A cancelled selection box gives back the selection from before the press.
            if let Kind::SelectBox { before, .. } = gesture.kind {
                self.selection = before;
                self.publish_state();
            }
            self.send(ServerMessage::EditHint { text: None });
            self.request_frame();
        }
    }

    /// The selection a box gives: its base plus every top-level element it touches, or with
    /// `enclose` only those fully inside. A child counts for its top-level ancestor, as clicks do.
    fn box_selection(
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
            let Some(b) = crate::layout_overlay::placeholder_box(scene, &resolved, element.id())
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
                selection.push(element.id().clone());
            }
        }
        selection
    }

    fn start_draw(&mut self, shape: DrawShape, x: f64, y: f64) {
        self.gesture = Some(Gesture::new(Kind::Draw { shape }, (x, y), false));
    }

    /// The insert for a drawn shape: from `start` to `end`, or at its default size on a click
    /// (`end` is `None`). `constrain` makes squares, circles and 45° lines (FR-004).
    pub(crate) fn insert_shape_op(
        &self,
        shape: &DrawShape,
        start: (f64, f64),
        end: Option<(f64, f64)>,
        constrain: bool,
    ) -> Option<Op> {
        let defaults = &self.document.settings().defaults;
        let outline = defaults
            .stroke
            .clone()
            .filter(|_| defaults.stroke_width > Coord::ZERO)
            .map(|color| Stroke {
                color,
                width: defaults.stroke_width,
            });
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
        let (prefix, placement, kind) = match shape {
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
                let size = (c(w)?, c(h)?);
                let kind = if *shape == DrawShape::Rect {
                    ElementKind::Rect(Rect::new(
                        size,
                        Some(defaults.fill.clone()),
                        outline,
                        defaults.corner_radius,
                    ))
                } else {
                    ElementKind::Ellipse(ff2_core::Ellipse::new(
                        size,
                        Some(defaults.fill.clone()),
                        outline,
                    ))
                };
                let prefix = if *shape == DrawShape::Rect {
                    "rect"
                } else {
                    "ellipse"
                };
                (prefix, Placement::at(c(left)?, c(top)?), kind)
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
                let stroke = Stroke {
                    color: defaults.stroke.clone().unwrap_or(defaults.fill.clone()),
                    width: if defaults.stroke_width > Coord::ZERO {
                        defaults.stroke_width
                    } else {
                        Coord::from_pixels(2)
                    },
                };
                let kind = ElementKind::Path(ff2_core::Path::line((c(dx)?, c(dy)?), stroke));
                ("path", Placement::at(c(start.0)?, c(start.1)?), kind)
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
                let kind =
                    ElementKind::Image(ff2_core::Image::new(path.clone(), length(w)?, length(h)?));
                ("image", Placement::at(c(left)?, c(top)?), kind)
            }
        };
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        // Inside the selected row or column the run places it; a line keeps its own place.
        let target = if matches!(shape, DrawShape::Line) {
            None
        } else {
            self.creation_target(start)
        };
        let (parent, index, placement) = match target {
            Some(t) => (Some(t.group), t.index, Placement::Auto { align: None }),
            None => (None, scene.elements().len(), placement),
        };
        Some(Op::InsertElement {
            scene: self.current_scene.clone(),
            parent,
            index,
            element: Element::new(self.peek_element_id(prefix), placement, kind),
        })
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
        let anchors = Vec::new();
        let mut chosen = None;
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
                        .and_then(|slide| node_edit::mapped(&slide, frame.inverse()))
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
                    .and_then(|slide| node_edit::mapped(&slide, frame.inverse()))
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
                self.insert_shape_op(shape, start, Some((x, y)), constrain)
                    .into_iter()
                    .collect()
            }
        };
        // A component being resized shows its regenerated children as it goes (feature 023).
        let ops = if matches!(
            self.gesture.as_ref().map(|g| &g.kind),
            Some(Kind::Resize(_))
        ) {
            self.with_regenerated_components(ops)
        } else {
            ops
        };
        let preview = self.document.preview_scene(&scene_id, &ops).ok();
        let (slide_w, slide_h) = self.document.settings().resolution;
        let slide = (f64::from(slide_w), f64::from(slide_h));
        if let Some(gesture) = self.gesture.as_mut() {
            gesture.ops = ops;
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
        let slot_of = |property| {
            value_at(scene, element, property, at, &[])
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
            ElementKind::Path(arrow) if arrow.end().is_some() => Some(arrow.clone()),
            _ => None,
        };
        items.push(MoveItem {
            arrow,
            end_slot: (slot_of(Property::EndX), slot_of(Property::EndY)),
            slot,
            animated: record || has_track,
            id: id.clone(),
            local: (current.local.x, current.local.y),
            to_parent,
        });
    }
    (items, stacked)
}

/// The op with its element ID replaced, for the ops a move makes.
fn with_id_of(op: Op, ids: &std::collections::HashMap<ElementId, ElementId>) -> Op {
    let map = |id: ElementId| ids.get(&id).cloned().unwrap_or(id);
    match op {
        Op::SetPlacement {
            scene,
            id,
            placement,
        } => Op::SetPlacement {
            scene,
            id: map(id),
            placement,
        },
        Op::SetElementKind { scene, id, kind } => Op::SetElementKind {
            scene,
            id: map(id),
            kind,
        },
        Op::SetTrack {
            scene,
            id,
            property,
            track,
        } => Op::SetTrack {
            scene,
            id: map(id),
            property,
            track,
        },
        other => other,
    }
}

impl Session {
    /// The preview ops of a Ctrl+drag: copies of the items, each right after its original, moved
    /// by the drag. The originals get no ops (feature 016, R-12).
    fn copy_drag_ops(&self, items: &[MoveItem], dx: f64, dy: f64) -> Option<Edit> {
        let scene = self.document.scene(&self.current_scene)?;
        let ids: Vec<ElementId> = items.iter().map(|i| i.id.clone()).collect();
        let resolved = self.resolved_document();
        let clip = ff2_core::copy::snapshot(scene, &ids, &resolved).ok()?;
        let mut allocator = self.id_allocator.clone();
        let mut next = |prefix: &str| {
            let id = allocator.peek(scene, prefix);
            allocator.remember(scene.id(), &id);
            Ok(id)
        };
        let mut options = ff2_core::copy::CopyOptions::new(self.current_scene.clone());
        options.keep_names = false;
        options.drawings = ff2_core::copy::DrawingsChoice::Share;
        options.in_place = true;
        let made = ff2_core::copy::instantiate(&clip, scene, &mut next, &options).ok()?;
        let mut edit = Edit::default();
        // Later copies first, so the indices of earlier ones stay valid.
        for (root, source) in made.roots.iter().zip(&clip.roots).rev() {
            let (parent, index) = scene.locate(source.element.id())?;
            edit.ops.push(Op::InsertElement {
                scene: self.current_scene.clone(),
                parent: parent.map(|p| p.id().clone()),
                index: index + 1,
                element: root.clone(),
            });
        }
        let moved = self.move_ops(items, dx, dy, true)?;
        edit.hint = moved.hint;
        edit.moved_ms = moved.moved_ms;
        edit.ops
            .extend(moved.ops.into_iter().map(|op| with_id_of(op, &made.id_map)));
        Some(edit)
    }

    /// The ops for moving items by a distance on the slide. Animated positions
    /// follow the editing rules, and the rest change their placement.
    fn move_ops(&self, items: &[MoveItem], dx: f64, dy: f64, preview: bool) -> Option<Edit> {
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
                let (local_dx, local_dy) = local_delta(item, dx, dy);
                let mut placement_dx = local_dx;
                let mut placement_dy = local_dy;
                let mut driven: Vec<&str> = Vec::new();
                if let Some(element) = self
                    .document
                    .scene(&self.current_scene)
                    .and_then(|scene| scene.element(&item.id))
                {
                    use ff2_core::PropKey;
                    use ff2_core::expr::edit::{DragOffset, drag_offset};
                    let handled = |key: PropKey, delta: (f64, f64), ops: &mut Vec<Op>| {
                        let expr = element.expr(key)?;
                        match drag_offset(expr, key, delta) {
                            DragOffset::Rewritten(next) => ops.push(Op::SetExpression {
                                scene: self.current_scene.clone(),
                                element: item.id.clone(),
                                key,
                                expr: Some(next),
                            }),
                            DragOffset::Driven => {}
                        }
                        Some(matches!(drag_offset(expr, key, delta), DragOffset::Driven))
                    };
                    if element.expr(PropKey::Pos).is_some() {
                        if handled(PropKey::Pos, (local_dx, local_dy), &mut edit.ops) == Some(true)
                        {
                            driven.extend(["x", "y"]);
                        }
                        placement_dx = 0.0;
                        placement_dy = 0.0;
                    } else {
                        if element.expr(PropKey::X).is_some() {
                            if handled(PropKey::X, (local_dx, 0.0), &mut edit.ops) == Some(true) {
                                driven.push("x");
                            }
                            placement_dx = 0.0;
                        }
                        if element.expr(PropKey::Y).is_some() {
                            if handled(PropKey::Y, (local_dy, 0.0), &mut edit.ops) == Some(true) {
                                driven.push("y");
                            }
                            placement_dy = 0.0;
                        }
                    }
                }
                if !driven.is_empty() {
                    edit.hint = Some(format!(
                        "{} {} driven by an expression",
                        driven.join(" and "),
                        if driven.len() == 1 { "is" } else { "are" }
                    ));
                }
                if placement_dx != 0.0 || placement_dy != 0.0 {
                    edit.ops.push(Op::SetPlacement {
                        scene: self.current_scene.clone(),
                        id: item.id.clone(),
                        placement: Placement::at(
                            Coord::from_f64(item.local.0 + placement_dx).ok()?,
                            Coord::from_f64(item.local.1 + placement_dy).ok()?,
                        ),
                    });
                }
                if let Some(arrow) = &item.arrow
                    && let Some(end) = arrow.end()
                {
                    let (x, y) = (end.x, end.y);
                    let (local_dx, local_dy) = local_delta(item, dx, dy);
                    let mut moved = arrow.clone();
                    moved.set_end(Some(ff2_core::PathEnd::at(
                        Coord::from_f64(x.to_f64() + local_dx).ok()?,
                        Coord::from_f64(y.to_f64() + local_dy).ok()?,
                    )));
                    edit.ops.push(Op::SetElementKind {
                        scene: self.current_scene.clone(),
                        id: item.id.clone(),
                        kind: ElementKind::Path(moved),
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
                colors: &self.document.settings().colors,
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
        to_parent: Affine,
        (dx, dy): (f64, f64),
        hint: &mut Option<String>,
    ) -> Option<Vec<Op>> {
        // A free path: a plain drag moves its first or last node.
        if let Some(index) = free_end_node(original, side) {
            let scene = self.document.scene(&self.current_scene)?;
            let at = (self.timeline.index(), self.timeline.ms());
            let stored = node_edit::current_shape(scene, original, at)?;
            let resolved = self.resolved_document();
            let frame = node_edit::shape_frame(&resolved, original.id(), &stored)?;
            let slide = node_edit::mapped(&stored, frame)?;
            let moved = node_edit::moved_nodes(&slide, &[index], kurbo::Vec2::new(dx, dy))?;
            let back = node_edit::mapped(&moved, frame.inverse())?;
            return self.shape_ops(original, &back, hint);
        }
        let (px, py) = match side {
            ArrowSide::Start => (Property::X, Property::Y),
            ArrowSide::End => (Property::EndX, Property::EndY),
        };
        let scene = self.document.scene(&self.current_scene)?;
        let at = (self.timeline.index(), self.timeline.ms());
        let animated =
            self.timeline.record || original.track(px).is_some() || original.track(py).is_some();
        // The placement's two numbers: a fixed point.
        let EndChoice::Point(p) = choice;
        let numbers = Some(to_parent.apply(p.0, p.1));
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
                colors: &self.document.settings().colors,
                preview: true,
                resolved: None,
            };
            let edit = edit_properties(scene, &edits, context).ok()?;
            *hint = edit.hint;
            return Some(edit.ops);
        }
        let (x, y) = numbers?;
        path_ends::set_end_op(
            &self.current_scene,
            original,
            side,
            (Coord::from_f64(x).ok()?, Coord::from_f64(y).ok()?),
        )
        .map(|op| vec![op])
    }
}

fn local_delta(item: &MoveItem, dx: f64, dy: f64) -> (f64, f64) {
    let matrix = item.to_parent;
    (matrix.a * dx + matrix.c * dy, matrix.b * dx + matrix.d * dy)
}

/// The echo of a committed move: every element moved by the same distance on the slide.
fn move_echo(items: &[MoveItem], start: (f64, f64), end: (f64, f64)) -> String {
    let coord = |value: f64| Coord::from_f64(value).unwrap_or(Coord::ZERO);
    let ids: Vec<ElementId> = items.iter().map(|item| item.id.clone()).collect();
    echo::move_elements(&ids, coord(end.0 - start.0), coord(end.1 - start.1))
}

impl Session {
    /// The console command that attaches `side` of the arrow `id` to the element under `point`,
    /// if there is one that is not the arrow, one of its ancestors or a group.
    fn attach_command(&self, id: &ElementId, side: ArrowSide, point: (f64, f64)) -> Option<String> {
        let scene = self.document.scene(&self.current_scene)?;
        let resolved = self.resolved_document();
        let mut found: Option<ElementId> = None;
        scene.walk(&mut |e| {
            if e.id() != id
                && !matches!(e.kind(), ElementKind::Group(_))
                && !scene.is_within(id, e.id())
                && resolved.get(e.id()).is_some_and(|r| {
                    r.alive
                        && point.0 >= r.bounds.x
                        && point.0 <= r.bounds.x + r.bounds.w
                        && point.1 >= r.bounds.y
                        && point.1 <= r.bounds.y + r.bounds.h
                })
            {
                found = Some(e.id().clone());
            }
        });
        let target = found?;
        let arrow = scene.element(id)?;
        let ElementKind::Path(path) = arrow.kind() else {
            return None;
        };
        if path.shape().is_closed() {
            return None;
        }
        let mine = path_ends::reference_path(scene, id);
        let them = path_ends::reference_path(scene, &target);
        let (this, other, other_key) = match side {
            ArrowSide::Start => ("start", "end", ff2_core::PropKey::End),
            ArrowSide::End => ("end", "start", ff2_core::PropKey::Pos),
        };
        // Toward the center of what the other end is attached to, else toward that end.
        let toward = arrow
            .expr(other_key)
            .and_then(|e| e.text().split_once(".edge_toward("))
            .map(|(whom, _)| format!("{whom}.center"))
            .unwrap_or_else(|| format!("{mine}.{other}"));
        Some(format!(
            "{mine}.{this} = expr(\"{them}.edge_toward({toward}, 8)\")"
        ))
    }
}

/// The node a free open path's `side` is: its first or last. `None` for a pinned path, whose
/// ends are its placement and its `end`.
fn free_end_node(element: &Element, side: ArrowSide) -> Option<usize> {
    let ElementKind::Path(path) = element.kind() else {
        return None;
    };
    if path.is_pinned() || path.shape().is_closed() {
        return None;
    }
    Some(match side {
        ArrowSide::Start => 0,
        ArrowSide::End => path.shape().nodes().len() - 1,
    })
}
