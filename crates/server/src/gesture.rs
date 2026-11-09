//! Pointer gestures. While a gesture runs, ops are applied to a copy of the
//! scene; only the final state is committed, as one undo step.

use crate::echo;
use crate::protocol::NoticeAction;
use crate::protocol::{NoticeLevel, Tool};
use crate::session::Session;
use ff2_core::eval::Affine;
use ff2_core::{
    Coord, Element, ElementId, ElementKind, Op, Placement, Rect, Relative, ResolvedScene, Scene,
    Stroke,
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
}

enum Kind {
    Move {
        items: Vec<MoveItem>,
        keep_relation: bool,
    },
    Draw,
}

pub(crate) struct Gesture {
    kind: Kind,
    start: (f64, f64),
    active: bool,
    pub(crate) preview: Option<Scene>,
    ops: Vec<Op>,
}

impl Session {
    fn threshold(&self) -> f64 {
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
            Tool::Rect => {
                self.gesture = Some(Gesture {
                    kind: Kind::Draw,
                    start: (x, y),
                    active: false,
                    preview: None,
                    ops: Vec::new(),
                });
            }
            Tool::Select => self.select_at(x, y, extend, keep_relation),
        }
    }

    fn select_at(&mut self, x: f64, y: f64, extend: bool, keep_relation: bool) {
        let resolved = self.resolved();
        let hit = resolved.hit_test(x, y).cloned();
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
                    .hit_leaf(x, y)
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
        let (items, stacked) = move_items(scene, &resolved, &self.selection);
        if stacked && items.is_empty() {
            return self.refuse("pointer_down", ff2_core::OpError::PlacementInStack);
        }
        if !items.is_empty() {
            self.gesture = Some(Gesture {
                kind: Kind::Move {
                    items,
                    keep_relation,
                },
                start: (x, y),
                active: false,
                preview: None,
                ops: Vec::new(),
            });
        }
    }

    pub(crate) fn pointer_move(&mut self, x: f64, y: f64) {
        self.update_gesture(x, y);
    }

    pub(crate) fn pointer_up(&mut self, x: f64, y: f64) {
        self.update_gesture(x, y);
        let Some(gesture) = self.gesture.take() else {
            return;
        };
        match gesture.kind {
            Kind::Move {
                items,
                keep_relation,
            } => {
                if gesture.active && !gesture.ops.is_empty() {
                    let detached = !keep_relation && items.iter().any(|i| i.relation.is_some());
                    let text = move_echo(&items, keep_relation, gesture.start, (x, y));
                    match self.commit(gesture.ops) {
                        Ok(()) => {
                            self.echo(text);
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
        let ops = match &gesture.kind {
            Kind::Move {
                items,
                keep_relation,
            } => {
                if dx == 0.0 && dy == 0.0 {
                    Vec::new()
                } else {
                    let mut ops = Vec::with_capacity(items.len());
                    for item in items {
                        let Some(placement) = moved_placement(item, *keep_relation, dx, dy) else {
                            return;
                        };
                        ops.push(Op::SetPlacement {
                            scene: scene_id.clone(),
                            id: item.id.clone(),
                            placement,
                        });
                    }
                    ops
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
        }
        self.request_frame();
    }
}

/// The elements a drag moves. An element inside another selected one moves
/// with it, and a stack's child cannot be moved. Also says if any were in a stack.
fn move_items(
    scene: &Scene,
    resolved: &ResolvedScene,
    selection: &[ElementId],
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
        if parent.is_some_and(|p| matches!(p.kind(), ElementKind::Stack(_))) {
            stacked = true;
            continue;
        }
        let Some(to_parent) = resolved.parent_transform(current).inverse() else {
            continue;
        };
        let relation = match element.placement() {
            Placement::Relative(relative) => Some(relative.clone()),
            Placement::Absolute { .. } => None,
        };
        items.push(MoveItem {
            id: id.clone(),
            local: (current.local.x, current.local.y),
            slide: current.slide_position(),
            relation,
            to_parent,
        });
    }
    (items, stacked)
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
        .partition(|item| item.relation.is_some() && !keep_relation);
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
