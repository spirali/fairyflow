//! Pointer gestures. While a gesture runs, ops are applied to a copy of the
//! scene; only the final state is committed, as one undo step.

use crate::echo;
use crate::protocol::Tool;
use crate::session::Session;
use ff2_core::{Coord, Element, ElementId, ElementKind, Op, Rect, Scene, Stroke};

/// A pointer movement under this many screen pixels is a click.
const CLICK_THRESHOLD: f64 = 4.0;
const CLICK_RECT: (Coord, Coord) = (Coord::from_pixels(200), Coord::from_pixels(100));

enum Kind {
    Move {
        origins: Vec<(ElementId, Coord, Coord)>,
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

    pub(crate) fn pointer_down(&mut self, x: f64, y: f64, tool: Tool, extend: bool) {
        self.cancel_gesture();
        if self.console_busy() {
            // While a command runs, a press can only select.
            if tool == Tool::Select {
                self.select_at(x, y, extend);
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
            Tool::Select => self.select_at(x, y, extend),
        }
    }

    fn select_at(&mut self, x: f64, y: f64, extend: bool) {
        let hit = self.resolved().hit_test(x, y).cloned();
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
                let selected = self.selection.contains(&id);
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
        let origins: Vec<_> = self
            .selection
            .iter()
            .filter_map(|id| {
                let ElementKind::Rect(rect) = scene.element(id)?.kind();
                Some((id.clone(), rect.x(), rect.y()))
            })
            .collect();
        if !origins.is_empty() {
            self.gesture = Some(Gesture {
                kind: Kind::Move { origins },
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
            Kind::Move { origins } => {
                if gesture.active && !gesture.ops.is_empty() {
                    let text = move_echo(&origins, &gesture.ops);
                    match self.commit(gesture.ops) {
                        Ok(()) => self.echo(text),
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
                let ElementKind::Rect(rect) = element.kind();
                let text = echo::draw(rect);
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
        let rect = Rect::new(
            position,
            size,
            defaults.fill,
            stroke,
            defaults.corner_radius,
        );
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        Op::InsertElement {
            scene: self.current_scene.clone(),
            index: scene.elements().len(),
            element: Element::new(self.peek_element_id("rect"), ElementKind::Rect(rect)),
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
            Kind::Move { origins } => {
                let (Ok(dx), Ok(dy)) = (Coord::from_f64(dx), Coord::from_f64(dy)) else {
                    return;
                };
                if dx == Coord::ZERO && dy == Coord::ZERO {
                    Vec::new()
                } else {
                    origins
                        .iter()
                        .map(|(id, left, top)| Op::SetElementPosition {
                            scene: scene_id.clone(),
                            id: id.clone(),
                            x: *left + dx,
                            y: *top + dy,
                        })
                        .collect()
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

/// The echo of a committed move: the distance is the same for every element.
fn move_echo(origins: &[(ElementId, Coord, Coord)], ops: &[Op]) -> String {
    let ids: Vec<ElementId> = origins.iter().map(|(id, _, _)| id.clone()).collect();
    match (origins.first(), ops.first()) {
        (Some((_, left, top)), Some(Op::SetElementPosition { x, y, .. })) => {
            echo::move_elements(&ids, *x - *left, *y - *top)
        }
        _ => String::new(),
    }
}
