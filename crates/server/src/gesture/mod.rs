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
use fairyflow_core::moving::{Mover, move_elements};
use fairyflow_core::timeline::{Edit, EditContext, edit_properties};
use fairyflow_core::{
    Coord, Element, ElementId, ElementKind, Expr, Op, Placement, PropKey, Property, Ratio,
    ResolvedScene, Scene, Value,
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
    /// Whether its position goes through the rules for animated properties.
    animated: bool,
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

/// A move's delta with Shift held: only the axis the pointer has moved further along (R-03).
pub(crate) fn axis_locked((dx, dy): (f64, f64), constrain: bool) -> (f64, f64) {
    if !constrain {
        (dx, dy)
    } else if dx.abs() >= dy.abs() {
        (dx, 0.0)
    } else {
        (0.0, dy)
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
        items.push(MoveItem {
            animated: record || element.has_position_track(),
            id: *id,
            local: (current.local.x, current.local.y),
            to_parent,
        });
    }
    (items, stacked)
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
        // The copies move as `duplicate().move()` moves them, from what they hold themselves.
        let copied = self
            .document
            .preview_scene(&self.current_scene, &edit.ops)
            .ok()?;
        let copies: Vec<MoveItem> = items
            .iter()
            .filter_map(|item| {
                let id = *made.id_map.get(&item.id)?;
                Some(MoveItem { id, ..item.clone() })
            })
            .collect();
        let moved = self.move_ops(&copied, &copies, (dx, dy), true)?;
        edit.hint = moved.hint;
        edit.moved_ms = moved.moved_ms;
        edit.ops.extend(moved.ops);
        Some(edit)
    }

    /// The ops for moving items of `scene` by a distance on the slide, as the console's `move`
    /// moves them.
    fn move_ops(
        &self,
        scene: &Scene,
        items: &[MoveItem],
        (dx, dy): (f64, f64),
        preview: bool,
    ) -> Option<Edit> {
        let movers: Vec<Mover> = items
            .iter()
            .map(|item| Mover {
                id: item.id,
                delta: local_delta(item, dx, dy),
                shown: item.local,
            })
            .collect();
        let at = (self.timeline.index(), self.timeline.ms());
        let moved = move_elements(scene, &movers, at, self.timeline.record).ok()?;
        let mut edit = Edit {
            ops: moved.ops,
            ..Edit::default()
        };
        if !moved.driven.is_empty() {
            edit.hint = Some(format!(
                "{} {} driven by an expression",
                moved.driven.join(" and "),
                if moved.driven.len() == 1 { "is" } else { "are" }
            ));
        }
        if !moved.keys.is_empty() {
            let resolved = self.resolved();
            let context = EditContext {
                playhead: at,
                record: self.timeline.record,
                settings: self.document.settings(),
                preview,
                resolved: Some(&resolved),
            };
            let animated = edit_properties(scene, &moved.keys, context).ok()?;
            edit.ops.extend(animated.ops);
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
            return self.shape_ops(original, &back);
        }
        let (px, py) = match side {
            ArrowSide::Start => (Property::X, Property::Y),
            ArrowSide::End => (Property::EndX, Property::EndY),
        };
        let keys = match side {
            ArrowSide::Start => [PropKey::Pos, PropKey::X, PropKey::Y],
            ArrowSide::End => [PropKey::End, PropKey::EndX, PropKey::EndY],
        };
        // An attached end lets go: its expressions go before the point is set.
        let mut ops: Vec<Op> = keys
            .into_iter()
            .filter(|key| original.expr(*key).is_some())
            .map(|key| Op::SetExpression {
                scene: self.current_scene.clone(),
                element: *original.id(),
                key,
                expr: None,
            })
            .collect();
        if let Some((key, text)) = self.follow_dragged(original, side) {
            ops.push(Op::SetExpression {
                scene: self.current_scene.clone(),
                element: *original.id(),
                key,
                expr: Some(Expr::parse(&text, key).ok()?),
            });
        }
        let scene = &self
            .document
            .preview_scene(&self.current_scene, &ops)
            .ok()?;
        let original = scene.element(original.id())?;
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
            ops.extend(edit_properties(scene, &edits, context).ok()?.ops);
            return Some(ops);
        }
        let (x, y) = numbers?;
        ops.push(path_ends::set_end_op(
            &self.current_scene,
            original,
            side,
            (Coord::from_f64(x).ok()?, Coord::from_f64(y).ok()?),
        )?);
        Some(ops)
    }
}

fn local_delta(item: &MoveItem, dx: f64, dy: f64) -> (f64, f64) {
    let matrix = item.to_parent;
    (matrix.a * dx + matrix.c * dy, matrix.b * dx + matrix.d * dy)
}

/// The echo of a committed move: every element moved by the same distance on the slide.
fn move_echo(items: &[MoveItem], (dx, dy): (f64, f64)) -> String {
    let coord = |value: f64| Coord::from_f64(value).unwrap_or(Coord::ZERO);
    let ids: Vec<ElementId> = items.iter().map(|item| item.id).collect();
    echo::move_elements(&ids, coord(dx), coord(dy))
}

impl Session {
    /// What the other end reads once `side` is dragged off its element to a point: it aims at
    /// that point. The key and text of its new expression, if it aimed at that element.
    fn follow_dragged(&self, arrow: &Element, side: ArrowSide) -> Option<(PropKey, String)> {
        let scene = self.document.scene(&self.current_scene)?;
        let (this_key, other, other_key) = match side {
            ArrowSide::Start => (PropKey::Pos, "end", PropKey::End),
            ArrowSide::End => (PropKey::End, "start", PropKey::Pos),
        };
        let this = match other {
            "end" => "start",
            _ => "end",
        };
        let mine = path_ends::reference_path(scene, arrow.id());
        let text = retargeted(arrow, this_key, other_key, &format!("{mine}.{this}"))?;
        Some((other_key, text))
    }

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
        let (this, this_key, other, other_key) = match side {
            ArrowSide::Start => ("start", PropKey::Pos, "end", PropKey::End),
            ArrowSide::End => ("end", PropKey::End, "start", PropKey::Pos),
        };
        // Toward the center of what the other end is attached to, else toward that end.
        let toward = arrow
            .expr(other_key)
            .and_then(|e| e.text().split_once(".edge_toward("))
            .map(|(whom, _)| format!("{whom}.center"))
            .unwrap_or_else(|| format!("{mine}.{other}"));
        let mut attach = format!("{handle}.{this} = expr(\"{them}.edge_toward({toward}, 8)\")");
        if let Some(text) = retargeted(arrow, this_key, other_key, &format!("{them}.center")) {
            let text = crate::python::literal(&text);
            attach.push_str(&format!("\n{handle}.{other} = expr({text})"));
        }
        // A free path has no end to bind, and moves as one piece, so neither end can aim at the
        // other: its end is fixed where it is first.
        Some(if path.is_pinned() {
            attach
        } else {
            format!("{handle}.end = {handle}.end\n{attach}")
        })
    }
}

/// The other end's expression once the end bound by `this_key` leaves its element: one that
/// aims at that element's center aims at `aim` instead. `None` when nothing has to change.
fn retargeted(arrow: &Element, this_key: PropKey, other_key: PropKey, aim: &str) -> Option<String> {
    let (left, _) = arrow.expr(this_key)?.text().split_once(".edge_toward(")?;
    let old = format!("{left}.center");
    let (whom, rest) = arrow
        .expr(other_key)?
        .text()
        .split_once(&format!(".edge_toward({old},"))?;
    // An end never aims at the center of its own element.
    (aim != old && aim != format!("{whom}.center"))
        .then(|| format!("{whom}.edge_toward({aim},{rest}"))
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
