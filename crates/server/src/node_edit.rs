//! Node editing and the pen tool. Shapes are edited on the slide and stored
//! in their own frame: a path's coordinates, or an arrow body's chord frame.

use crate::path_ends::point_expression;
use crate::protocol::{ElementBounds, OverlayNode};
use crate::session::Session;
use ff2_core::timeline::{EditContext, edit_properties, value_at};
use ff2_core::{
    Coord, Element, ElementId, ElementKind, Node, Op, OpError, Path, Placement, Property,
    ResolvedKind, ResolvedScene, Scene, Shape, Stroke, Value,
};
use kurbo::{Affine, Point, Vec2};
use std::sync::Arc;

/// A path or arrow whose nodes are being edited.
#[derive(Debug, Clone, PartialEq)]
pub struct NodeEditing {
    pub id: ElementId,
    pub selected: Vec<usize>,
    /// What the pointer is over without a press, for the node tool's hover (design addendum).
    pub hover: Option<NodeHover>,
}

/// What the pointer is over in the node tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeHover {
    Node(usize),
    Segment(usize),
}

/// One node placed by the pen, on the slide.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PenNode {
    pub point: (f64, f64),
    /// The outgoing handle as an offset; the incoming one mirrors it.
    pub handle: Option<(f64, f64)>,
}

/// A path being drawn with the pen.
#[derive(Debug, Clone, Default)]
pub struct PenDrawing {
    pub nodes: Vec<PenNode>,
    /// Where the pointer is, for the next segment's preview.
    pub hover: Option<(f64, f64)>,
    pub preview: Option<Scene>,
}

#[derive(Debug, Clone, Default)]
pub struct ShapeEditing {
    pub node_edit: Option<NodeEditing>,
    pub pen: Option<PenDrawing>,
}

/// The transform from a path's stored nodes (`shape`, its current shape) to the slide: for a
/// pinned path, the similarity of research R-02 followed by the element's transform.
pub fn shape_frame(resolved: &ResolvedScene, id: &ElementId, shape: &Shape) -> Option<Affine> {
    let element = resolved.get(id)?;
    let t = element.transform;
    let world = Affine::new([t.a, t.b, t.c, t.d, t.e, t.f]);
    match &element.kind {
        ResolvedKind::Path {
            ends: Some(ends), ..
        } if ends.pinned => {
            let point = |n: &ff2_core::Node| Point::new(n.x().to_f64(), n.y().to_f64());
            let nodes = shape.nodes();
            let stored = (point(&nodes[0]), point(&nodes[nodes.len() - 1]));
            let frame = ff2_core::path_end::stored_frame(
                stored,
                (
                    Point::new(ends.chord.0.0, ends.chord.0.1),
                    Point::new(ends.chord.1.0, ends.chord.1.1),
                ),
            )?;
            Some(world * frame)
        }
        ResolvedKind::Path { .. } => Some(world),
        _ => None,
    }
}

/// A shape passed through `map`: positions fully, handles by its linear part.
pub fn mapped(shape: &Shape, map: Affine) -> Option<Shape> {
    let origin = map * Point::ORIGIN;
    let c = |v: f64| Coord::from_f64(v).ok();
    let vector = |(x, y): (Coord, Coord)| {
        let v = map * Point::new(x.to_f64(), y.to_f64()) - origin;
        Some((c(v.x)?, c(v.y)?))
    };
    let nodes = shape
        .nodes()
        .iter()
        .map(|n| {
            let p = map * n.point();
            let in_ = match n.in_handle() {
                Some(h) => Some(vector(h)?),
                None => None,
            };
            let out = match n.out_handle() {
                Some(h) => Some(vector(h)?),
                None => None,
            };
            Some(Node::new((c(p.x)?, c(p.y)?), in_, out, n.is_smooth()))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Shape::new(nodes, shape.is_closed()))
}

/// An element's shape at a moment, in its own frame.
pub fn current_shape(scene: &Scene, element: &Element, at: (usize, f64)) -> Option<Shape> {
    value_at(scene, element, Property::Shape, at, &[])
        .as_shape()
        .map(|s| (**s).clone())
}

/// Whether node `index` of this element may be selected. Every node may, ends included: on a
/// pinned path, dragging an end moves that end alone (feature 012, FR-007a).
pub fn selectable(_element: &Element, index: usize, count: usize) -> bool {
    index < count
}

fn offset(v: Vec2) -> Option<(Coord, Coord)> {
    let rounded = (Coord::from_f64(v.x).ok()?, Coord::from_f64(v.y).ok()?);
    Some((rounded != (Coord::ZERO, Coord::ZERO)).then_some(rounded)).flatten()
}

fn vec_of(handle: Option<(Coord, Coord)>) -> Vec2 {
    handle.map_or(Vec2::ZERO, |(x, y)| Vec2::new(x.to_f64(), y.to_f64()))
}

/// A slide shape with some nodes moved by `delta`.
pub fn moved_nodes(shape: &Shape, indexes: &[usize], delta: Vec2) -> Option<Shape> {
    let nodes = shape
        .nodes()
        .iter()
        .enumerate()
        .map(|(i, n)| {
            if !indexes.contains(&i) {
                return Some(n.clone());
            }
            let x = Coord::from_f64(n.x().to_f64() + delta.x).ok()?;
            let y = Coord::from_f64(n.y().to_f64() + delta.y).ok()?;
            Some(Node::new(
                (x, y),
                n.in_handle(),
                n.out_handle(),
                n.is_smooth(),
            ))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Shape::new(nodes, shape.is_closed()))
}

/// Which handle of a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandleSide {
    In,
    Out,
}

/// A slide shape with one handle moved to `handle`. On a smooth node the
/// other handle turns to stay opposite, keeping its length (FR-005).
pub fn moved_handle(shape: &Shape, index: usize, side: HandleSide, handle: Vec2) -> Option<Shape> {
    let mut nodes = shape.nodes().to_vec();
    let n = nodes.get(index)?;
    let (mut in_, mut out) = (n.in_handle(), n.out_handle());
    let other_length = match side {
        HandleSide::In => vec_of(out).hypot(),
        HandleSide::Out => vec_of(in_).hypot(),
    };
    let mirrored = |v: Vec2| -> Option<(Coord, Coord)> {
        let length = v.hypot();
        if length < 1e-9 || other_length < 1e-9 {
            return None;
        }
        offset(-v * (other_length / length))
    };
    match side {
        HandleSide::In => {
            in_ = offset(handle);
            if n.is_smooth() && out.is_some() {
                out = mirrored(handle).or(out);
            }
        }
        HandleSide::Out => {
            out = offset(handle);
            if n.is_smooth() && in_.is_some() {
                in_ = mirrored(handle).or(in_);
            }
        }
    }
    nodes[index] = Node::new((n.x(), n.y()), in_, out, n.is_smooth());
    Some(Shape::new(nodes, shape.is_closed()))
}

/// A shape with node `index` made smooth (handles lined up, keeping the
/// outgoing direction) or a corner.
pub fn toggled(shape: &Shape, index: usize) -> Option<Shape> {
    let mut nodes = shape.nodes().to_vec();
    let n = nodes.get(index)?.clone();
    let smooth = !n.is_smooth();
    let (mut in_, mut out) = (n.in_handle(), n.out_handle());
    if smooth {
        match (in_, out) {
            (Some(i), Some(o)) => {
                let (vi, vo) = (vec_of(Some(i)), vec_of(Some(o)));
                if vo.hypot() > 1e-9 {
                    in_ = offset(-vo * (vi.hypot() / vo.hypot())).or(in_);
                }
            }
            (Some(i), None) => out = offset(-vec_of(Some(i))),
            (None, Some(o)) => in_ = offset(-vec_of(Some(o))),
            (None, None) => {}
        }
    }
    nodes[index] = Node::new((n.x(), n.y()), in_, out, smooth);
    Some(Shape::new(nodes, shape.is_closed()))
}

/// The nodes of a shape on the slide, for the overlay.
pub fn overlay_nodes(shape: &Shape, selected: &[usize], skip_ends: bool) -> Vec<OverlayNode> {
    overlay_nodes_with_ends(shape, selected, skip_ends, [(false, false), (false, false)])
}

/// As `overlay_nodes`, marking a pinned path's first and last nodes: `(pinned, attached)` for
/// the start and the end (design addendum: a ring, and the relation badge when attached).
pub fn overlay_nodes_with_ends(
    shape: &Shape,
    selected: &[usize],
    skip_ends: bool,
    ends: [(bool, bool); 2],
) -> Vec<OverlayNode> {
    let count = shape.nodes().len();
    shape
        .nodes()
        .iter()
        .enumerate()
        .filter(|(i, _)| !skip_ends || (*i > 0 && i + 1 < count))
        .map(|(i, n)| {
            let chosen = selected.contains(&i);
            let end = |h: Option<(Coord, Coord)>| {
                h.filter(|_| chosen)
                    .map(|(dx, dy)| [n.x().to_f64() + dx.to_f64(), n.y().to_f64() + dy.to_f64()])
            };
            let (pinned, attached) = if i == 0 {
                ends[0]
            } else if i + 1 == count {
                ends[1]
            } else {
                (false, false)
            };
            OverlayNode {
                x: n.x().to_f64(),
                y: n.y().to_f64(),
                smooth: n.is_smooth(),
                selected: chosen,
                in_: end(n.in_handle()),
                out: end(n.out_handle()),
                pinned,
                attached,
            }
        })
        .collect()
}

/// A path through pen nodes, on the slide.
pub fn pen_shape(nodes: &[PenNode], closed: bool) -> Option<Shape> {
    let c = |v: f64| Coord::from_f64(v).ok();
    let shape_nodes = nodes
        .iter()
        .map(|n| {
            let (x, y) = (c(n.point.0)?, c(n.point.1)?);
            Some(match n.handle {
                Some((hx, hy)) => Node::new(
                    (x, y),
                    Some((c(-hx)?, c(-hy)?)),
                    Some((c(hx)?, c(hy)?)),
                    true,
                ),
                None => Node::corner(x, y),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Shape::new(shape_nodes, closed))
}

/// A path element drawn by the pen: its origin is the first node.
pub fn pen_element(
    id: ElementId,
    nodes: &[PenNode],
    closed: bool,
    fill: Option<ff2_core::ColorRef>,
    stroke: Stroke,
) -> Option<Element> {
    let first = nodes.first()?.point;
    let slide = pen_shape(nodes, closed)?;
    let local = mapped(&slide, Affine::translate((-first.0, -first.1)))?;
    Some(Element::new(
        id,
        Placement::at(
            Coord::from_f64(first.0).ok()?,
            Coord::from_f64(first.1).ok()?,
        ),
        ElementKind::Path(Path::new(local, fill.filter(|_| closed), Some(stroke))),
    ))
}

/// The console command creating a pen path.
pub fn pen_echo(nodes: &[PenNode], closed: bool) -> String {
    let Some(first) = nodes.first().map(|n| n.point) else {
        return String::new();
    };
    let c = |v: f64| Coord::from_f64(v).unwrap_or(Coord::ZERO);
    let items: Vec<String> = nodes
        .iter()
        .map(|n| {
            let (x, y) = (c(n.point.0 - first.0), c(n.point.1 - first.1));
            match n.handle {
                Some((hx, hy)) => {
                    format!("Node({x}, {y}, out=({}, {}), smooth=True)", c(hx), c(hy))
                }
                None => format!("({x}, {y})"),
            }
        })
        .collect();
    let closed = if closed { ", closed=True" } else { "" };
    format!(
        "Path([{}]{closed}, x={}, y={})",
        items.join(", "),
        c(first.0),
        c(first.1)
    )
}

/// The box of a marquee between two points.
pub fn marquee_box(a: (f64, f64), b: (f64, f64)) -> ElementBounds {
    ElementBounds {
        id: String::new(),
        x: a.0.min(b.0),
        y: a.1.min(b.1),
        w: (a.0 - b.0).abs(),
        h: (a.1 - b.1).abs(),
    }
}

impl Session {
    /// The ops giving a path or arrow a new shape in its own frame. With
    /// record on, or a shape already animated, it goes through the editing
    /// rules for the `shape` property (FR-019).
    pub(crate) fn shape_ops(
        &self,
        original: &Element,
        shape: &Shape,
        hint: &mut Option<String>,
    ) -> Option<Vec<Op>> {
        let scene = self.document.scene(&self.current_scene)?;
        let animated = self.timeline.record || original.track(Property::Shape).is_some();
        if animated {
            let context = EditContext {
                playhead: (self.timeline.index(), self.timeline.ms()),
                record: self.timeline.record,
                defaults: &self.document.settings().defaults,
                colors: &self.document.settings().colors,
                preview: true,
                resolved: None,
            };
            let edits = vec![(
                original.id().clone(),
                Property::Shape,
                Value::Shape(Arc::new(shape.clone())),
            )];
            let edit = edit_properties(scene, &edits, context).ok()?;
            *hint = edit.hint;
            return Some(edit.ops);
        }
        let kind = match original.kind() {
            ElementKind::Path(path) => {
                let mut changed = path.clone();
                changed.set_shape(shape.clone());
                ElementKind::Path(changed)
            }
            _ => return None,
        };
        Some(vec![Op::SetElementKind {
            scene: self.current_scene.clone(),
            id: original.id().clone(),
            kind,
        }])
    }

    /// The element in node editing, and its shape on the slide and frame.
    pub(crate) fn editing_shape(&self) -> Option<(Element, Shape, Affine)> {
        self.editing_shape_in(&self.resolved())
    }

    /// As `editing_shape`, from a scene already resolved at the playhead.
    pub(crate) fn editing_shape_in(
        &self,
        resolved: &ResolvedScene,
    ) -> Option<(Element, Shape, Affine)> {
        let editing = self.shape_editing.node_edit.as_ref()?;
        // While a drag runs, its preview is what is shown.
        let scene = self.displayed_scene();
        let element = scene.element(&editing.id)?.clone();
        let at = (self.timeline.index(), self.timeline.ms());
        let local = current_shape(scene, &element, at)?;
        let frame = shape_frame(resolved, &editing.id, &local)?;
        let slide = mapped(&local, frame)?;
        Some((element, slide, frame))
    }

    /// Enters node editing for a path or arrow, or leaves it with `None`.
    pub(crate) fn set_node_edit(&mut self, id: Option<ElementId>) {
        let id = id.filter(|id| {
            self.document
                .scene(&self.current_scene)
                .and_then(|s| s.element(id))
                .is_some_and(|e| matches!(e.kind(), ElementKind::Path(_)))
        });
        if let Some(id) = &id {
            self.selection = vec![id.clone()];
        }
        self.shape_editing.node_edit = id.map(|id| NodeEditing {
            id,
            selected: Vec::new(),
            hover: None,
        });
        self.publish_state();
        self.request_frame();
    }

    /// Deletes or toggles the selected nodes, as one undo step.
    pub(crate) fn node_command(&mut self, command: &str) {
        if self.console_busy() {
            return self.refuse("node_command", crate::console::BUSY);
        }
        let Some(editing) = self.shape_editing.node_edit.clone() else {
            return;
        };
        if editing.selected.is_empty() {
            return;
        }
        let id = editing.id.clone();
        let result = match command {
            "delete" => self.delete_nodes(&editing),
            "toggle_smooth" => self.toggle_nodes(&editing),
            other => Err(OpError::InvalidBinding(format!(
                "unknown node command {other}"
            ))),
        };
        match result {
            Ok((ops, echo)) => match self.commit(ops) {
                Ok(()) => {
                    self.echo(echo);
                    if command == "delete" {
                        self.shape_editing.node_edit = Some(NodeEditing {
                            id,
                            selected: Vec::new(),
                            hover: None,
                        });
                    }
                    self.request_frame();
                }
                Err(error) => self.refuse("node_command", error),
            },
            Err(error) => self.refuse("node_command", error),
        }
    }

    fn delete_nodes(&self, editing: &NodeEditing) -> Result<(Vec<Op>, String), OpError> {
        let scene = self
            .document
            .scene(&self.current_scene)
            .ok_or_else(|| OpError::UnknownScene(self.current_scene.to_string()))?;
        let element = scene
            .element(&editing.id)
            .ok_or_else(|| OpError::UnknownElement(editing.id.to_string()))?;
        let ops = ff2_core::timeline::delete_nodes(scene, element, &editing.selected)?;
        let mut indexes = editing.selected.clone();
        indexes.sort_unstable();
        // Echoed from the last, so each index still names the same node.
        let lines: Vec<String> = indexes
            .iter()
            .rev()
            .map(|i| format!("{}.delete_node({i})", editing.id))
            .collect();
        Ok((ops, lines.join("\n")))
    }

    fn toggle_nodes(&self, editing: &NodeEditing) -> Result<(Vec<Op>, String), OpError> {
        let scene = self
            .document
            .scene(&self.current_scene)
            .ok_or_else(|| OpError::UnknownScene(self.current_scene.to_string()))?;
        let element = scene
            .element(&editing.id)
            .ok_or_else(|| OpError::UnknownElement(editing.id.to_string()))?
            .clone();
        let at = (self.timeline.index(), self.timeline.ms());
        let mut shape = current_shape(scene, &element, at).ok_or(OpError::InvalidGeometry)?;
        let mut lines = Vec::new();
        for &index in &editing.selected {
            shape = toggled(&shape, index).ok_or(OpError::IndexOutOfRange)?;
            let smooth = shape.nodes()[index].is_smooth();
            let value = if smooth { "True" } else { "False" };
            lines.push(format!("{}.nodes[{index}].smooth = {value}", editing.id));
        }
        let mut hint = None;
        let ops = self
            .shape_ops(&element, &shape, &mut hint)
            .ok_or(OpError::InvalidGeometry)?;
        Ok((ops, lines.join("\n")))
    }

    /// Adds a node where the curve passes nearest to a point, from a
    /// double-click on a segment in node editing.
    pub(crate) fn insert_node_at(&mut self, x: f64, y: f64) -> bool {
        let Some((element, slide, _)) = self.editing_shape() else {
            return false;
        };
        let Some(nearest) = slide.nearest(Point::new(x, y)) else {
            return false;
        };
        if nearest.distance > self.threshold() * 3.0 {
            return false;
        }
        let t = (nearest.t * 100.0).round() / 100.0;
        let t = t.clamp(0.01, 0.99);
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let result = ff2_core::timeline::insert_node(scene, &element, nearest.segment, t);
        match result.and_then(|ops| self.commit(ops)) {
            Ok(()) => {
                self.echo(format!(
                    "{}.insert_node({}, t={t})",
                    element.id(),
                    nearest.segment
                ));
                if let Some(editing) = self.shape_editing.node_edit.as_mut() {
                    editing.selected = vec![nearest.segment + 1];
                }
                self.request_frame();
            }
            Err(error) => self.refuse("open_editor_at", error),
        }
        true
    }

    /// Updates the pen's preview: the path so far, to the pointer.
    pub(crate) fn update_pen_preview(&mut self) {
        let Some(pen) = self.shape_editing.pen.as_ref() else {
            return;
        };
        let mut nodes = pen.nodes.clone();
        if let Some(hover) = pen.hover {
            nodes.push(PenNode {
                point: hover,
                handle: None,
            });
        }
        let preview = if nodes.len() >= 2 {
            let id = self.peek_element_id("path");
            self.pen_stroke()
                .and_then(|stroke| pen_element(id, &nodes, false, None, stroke))
                .and_then(|element| {
                    let scene = self.document.scene(&self.current_scene)?;
                    let op = Op::InsertElement {
                        scene: self.current_scene.clone(),
                        parent: None,
                        index: scene.elements().len(),
                        element,
                    };
                    self.document.preview_scene(&self.current_scene, &[op]).ok()
                })
        } else {
            None
        };
        if let Some(pen) = self.shape_editing.pen.as_mut() {
            pen.preview = preview;
        }
        self.request_frame();
    }

    pub(crate) fn pen_stroke(&self) -> Option<Stroke> {
        let defaults = &self.document.settings().defaults;
        Some(Stroke {
            color: defaults.stroke.clone().unwrap_or(defaults.fill.clone()),
            width: if defaults.stroke_width > Coord::ZERO {
                defaults.stroke_width
            } else {
                Coord::from_pixels(2)
            },
        })
    }

    /// Ends the pen's path: creates it with two or more nodes, else drops it.
    pub(crate) fn pen_finish(&mut self, close: bool) {
        let Some(pen) = self.shape_editing.pen.take() else {
            return;
        };
        self.request_frame();
        if pen.nodes.len() < 2 || self.console_busy() {
            return;
        }
        let id = self.peek_element_id("path");
        let defaults = &self.document.settings().defaults;
        let fill = Some(defaults.fill.clone());
        let Some(element) = self
            .pen_stroke()
            .and_then(|stroke| pen_element(id.clone(), &pen.nodes, close, fill, stroke))
        else {
            return;
        };
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let op = Op::InsertElement {
            scene: self.current_scene.clone(),
            parent: None,
            index: scene.elements().len(),
            element,
        };
        match self.commit(vec![op]) {
            Ok(()) => {
                self.echo(pen_echo(&pen.nodes, close));
                self.remember_element_id(&id);
                self.tool_finished(&id, crate::protocol::Tool::Pen);
                self.selection = vec![id];
                self.publish_state();
            }
            Err(error) => self.refuse("pen_finish", error),
        }
    }

    /// The overlay nodes for node editing or the pen.
    pub(crate) fn shape_overlay(
        &self,
        resolved: &ResolvedScene,
    ) -> Option<(crate::protocol::OverlayMode, Vec<OverlayNode>)> {
        if let Some(pen) = &self.shape_editing.pen {
            let shape = pen_shape(&pen.nodes, false)?;
            return Some((
                crate::protocol::OverlayMode::Pen,
                overlay_nodes(&shape, &[], false),
            ));
        }
        let editing = self.shape_editing.node_edit.as_ref()?;
        let (element, slide, _) = self.editing_shape_in(resolved)?;
        let ends = match element.kind() {
            ElementKind::Path(path) if path.is_pinned() => [
                (true, element.expr(ff2_core::PropKey::Pos).is_some()),
                (true, element.expr(ff2_core::PropKey::End).is_some()),
            ],
            _ => [(false, false), (false, false)],
        };
        Some((
            crate::protocol::OverlayMode::NodeEdit,
            overlay_nodes_with_ends(&slide, &editing.selected, false, ends),
        ))
    }

    /// The node tool's hover on the slide: a segment's curve, or that a node is under the
    /// pointer (design addendum "Node tool").
    pub(crate) fn node_hover_overlay(
        &self,
        resolved: &ResolvedScene,
    ) -> Option<crate::protocol::OverlayHover> {
        let editing = self.shape_editing.node_edit.as_ref()?;
        let hover = editing.hover?;
        let (_, slide, _) = self.editing_shape_in(resolved)?;
        Some(match hover {
            NodeHover::Node(_) => crate::protocol::OverlayHover {
                node: true,
                segment: None,
            },
            NodeHover::Segment(index) => {
                let segment = slide.segments().get(index).copied()?;
                let pair = |p: kurbo::Point| [p.x, p.y];
                crate::protocol::OverlayHover {
                    node: false,
                    segment: Some([
                        pair(segment.p0),
                        pair(segment.p1),
                        pair(segment.p2),
                        pair(segment.p3),
                    ]),
                }
            }
        })
    }

    /// Updates what the node tool's pointer is over, without a press.
    pub(crate) fn update_node_hover(&mut self, x: f64, y: f64, reach: f64) {
        let Some((_, slide, _)) = self.editing_shape() else {
            return;
        };
        let near = slide
            .nodes()
            .iter()
            .position(|n| (n.x().to_f64() - x).hypot(n.y().to_f64() - y) <= reach);
        let hover = match near {
            Some(index) => Some(NodeHover::Node(index)),
            None => slide
                .nearest(kurbo::Point::new(x, y))
                .filter(|n| n.distance <= reach)
                .map(|n| NodeHover::Segment(n.segment)),
        };
        if let Some(editing) = self.shape_editing.node_edit.as_mut()
            && editing.hover != hover
        {
            editing.hover = hover;
            self.request_frame();
        }
    }
}

/// The echo of moving nodes by a distance on the slide.
pub fn move_echo(id: &ElementId, indexes: &[usize], delta: (f64, f64)) -> String {
    let c = |v: f64| Coord::from_f64(v).unwrap_or(Coord::ZERO);
    indexes
        .iter()
        .map(|i| format!("{id}.nodes[{i}].move({}, {})", c(delta.0), c(delta.1)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The echo of setting a handle, as an offset on the slide.
pub fn handle_echo(
    id: &ElementId,
    index: usize,
    side: HandleSide,
    handle: Option<(Coord, Coord)>,
) -> String {
    let name = match side {
        HandleSide::In => "in_",
        HandleSide::Out => "out",
    };
    let value = handle.map_or("None".to_string(), |(x, y)| {
        point_expression((x.to_f64(), y.to_f64()))
    });
    format!("{id}.nodes[{index}].{name} = {value}")
}
