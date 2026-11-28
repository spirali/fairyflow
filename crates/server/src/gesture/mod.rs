//! Pointer gestures. While a gesture runs, ops are applied to a copy of the
//! scene; only the final state is committed, as one undo step.

mod create;
mod draw;
mod press;
mod release;
mod update;

use crate::echo;
use crate::node_edit::{self, HandleSide, PenNode};
use crate::path_ends::{self, EndChoice, SNAP_PIXELS};
use crate::protocol::{ArrowSide, ElementBounds, OverlayAnchor, ServerMessage, Tool};
use crate::session::Session;
use fairyflow_core::eval::Affine;
use fairyflow_core::timeline::{Edit, EditContext, edit_properties, value_at};
use fairyflow_core::{
    Coord, Element, ElementId, ElementKind, Op, Placement, Property, Ratio, ResolvedScene, Scene,
    Value,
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
    arrow: Option<fairyflow_core::Path>,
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
        bounds: fairyflow_core::Bounds,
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
        body: fairyflow_core::Shape,
        to_slide: kurbo::Affine,
        /// The segment pressed and where on it, as a curve parameter.
        segment: usize,
        t: f64,
        bent: Option<fairyflow_core::Shape>,
    },
    /// Placing a pen node: a click makes a corner, a drag a smooth node.
    PenNode,
    /// Dragging the selected nodes of the shape in node editing.
    NodeDrag {
        original: Box<Element>,
        /// The shape on the slide when the drag began, and its frame.
        base: fairyflow_core::Shape,
        frame: kurbo::Affine,
        indexes: Vec<usize>,
    },
    /// Dragging one handle of a selected node.
    HandleDrag {
        original: Box<Element>,
        base: fairyflow_core::Shape,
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

impl Gesture {
    pub(crate) fn is_resize(&self) -> bool {
        matches!(self.kind, Kind::Resize(_))
    }

    pub(crate) fn ops(&self) -> &[Op] {
        &self.ops
    }
}

pub(crate) struct Gesture {
    kind: Kind,
    start: (f64, f64),
    active: bool,
    pub(crate) preview: Option<Scene>,
    ops: Vec<Op>,
    /// For a draw gesture: the console call that does what `ops` does, as its echo.
    call: Option<fairyflow_core::edit::ConsoleCall>,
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
            call: None,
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

    pub(crate) fn cancel_gesture(&mut self) {
        if let Some(gesture) = self.gesture.take() {
            let _ = self.end_live_drag();
            // A cancelled selection box gives back the selection from before the press.
            if let Kind::SelectBox { before, .. } = gesture.kind {
                self.selection = before;
                self.publish_state();
            }
            self.send(ServerMessage::EditHint { text: None });
            self.request_frame();
        }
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
        let has_track = element.has_position_track();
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
            id: *id,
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
        let ids: Vec<ElementId> = items.iter().map(|i| i.id).collect();
        let resolved = self.resolved_document();
        let clip = fairyflow_core::copy::snapshot(scene, &ids, &*resolved).ok()?;
        let mut allocator = self.id_allocator.clone();
        let mut next = |prefix: &str| {
            let id = allocator.peek(scene, prefix);
            allocator.remember(scene.id(), &id);
            Ok(id)
        };
        let mut options = fairyflow_core::copy::CopyOptions::new(self.current_scene.clone());
        options.keep_names = false;
        options.drawings = fairyflow_core::copy::DrawingsChoice::Share;
        options.in_place = true;
        let made = fairyflow_core::copy::instantiate(&clip, scene, &mut next, &options).ok()?;
        let mut edit = Edit::default();
        // Later copies first, so the indices of earlier ones stay valid.
        for (root, source) in made.roots.iter().zip(&clip.roots).rev() {
            let (parent, index) = scene.locate(source.element.id())?;
            edit.ops.push(Op::InsertElement {
                scene: self.current_scene.clone(),
                parent: parent.map(|p| *p.id()),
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
                        edits.push((item.id, property, Value::Number(number)));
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
                    use fairyflow_core::PropKey;
                    use fairyflow_core::expr::edit::{DragOffset, drag_offset};
                    let handled = |key: PropKey, delta: (f64, f64), ops: &mut Vec<Op>| {
                        let expr = element.expr(key)?;
                        match drag_offset(expr, key, delta) {
                            DragOffset::Rewritten(next) => ops.push(Op::SetExpression {
                                scene: self.current_scene.clone(),
                                element: item.id,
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
                        id: item.id,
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
                    moved.set_end(Some(fairyflow_core::PathEnd::at(
                        Coord::from_f64(x.to_f64() + local_dx).ok()?,
                        Coord::from_f64(y.to_f64() + local_dy).ok()?,
                    )));
                    edit.ops.push(Op::SetElementKind {
                        scene: self.current_scene.clone(),
                        id: item.id,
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
                settings: self.document.settings(),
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
            let slide = stored.mapped(frame)?;
            let moved = node_edit::moved_nodes(&slide, &[index], kurbo::Vec2::new(dx, dy))?;
            let back = moved.mapped(frame.inverse())?;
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
                (*original.id(), px, Value::Number(Ratio::from_f64(nx).ok()?)),
                (*original.id(), py, Value::Number(Ratio::from_f64(ny).ok()?)),
            ];
            let context = EditContext {
                playhead: at,
                record: self.timeline.record,
                settings: self.document.settings(),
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
    let ids: Vec<ElementId> = items.iter().map(|item| item.id).collect();
    echo::move_elements(&ids, coord(end.0 - start.0), coord(end.1 - start.1))
}

impl Session {
    /// The console command that attaches `side` of the open path `id` to the element under
    /// `point`, if there is one that is not the path, one of its ancestors or a group.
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
                found = Some(*e.id());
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
        let handle = path_ends::console_path(scene, id);
        let mine = path_ends::reference_path(scene, id);
        let them = path_ends::reference_path(scene, &target);
        let (this, other, other_key) = match side {
            ArrowSide::Start => ("start", "end", fairyflow_core::PropKey::End),
            ArrowSide::End => ("end", "start", fairyflow_core::PropKey::Pos),
        };
        // Toward the center of what the other end is attached to, else toward that end.
        let toward = arrow
            .expr(other_key)
            .and_then(|e| e.text().split_once(".edge_toward("))
            .map(|(whom, _)| format!("{whom}.center"))
            .unwrap_or_else(|| format!("{mine}.{other}"));
        let attach = format!("{handle}.{this} = expr(\"{them}.edge_toward({toward}, 8)\")");
        // A free path has no end to bind, and moves as one piece, so neither end can aim at the
        // other: its end is fixed where it is first.
        Some(if path.is_pinned() {
            attach
        } else {
            format!("{handle}.end = {handle}.end\n{attach}")
        })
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
