//! Evaluation: turns a scene into absolute geometry in painting order.

use crate::color::Color;
use crate::ids::ElementId;
use crate::model::{ElementKind, Scene, Stroke};

/// A rectangle in logical slide pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Bounds {
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }

    pub fn union(self, other: Bounds) -> Bounds {
        let left = self.x.min(other.x);
        let top = self.y.min(other.y);
        let right = (self.x + self.w).max(other.x + other.w);
        let bottom = (self.y + self.h).max(other.y + other.h);
        Bounds {
            x: left,
            y: top,
            w: right - left,
            h: bottom - top,
        }
    }

    fn expanded(self, margin: f64) -> Bounds {
        Bounds {
            x: self.x - margin,
            y: self.y - margin,
            w: self.w + 2.0 * margin,
            h: self.h + 2.0 * margin,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ResolvedKind {
    Rect {
        fill: Color,
        stroke: Option<Stroke>,
        corner_radius: f64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedElement {
    pub id: ElementId,
    pub bounds: Bounds,
    pub kind: ResolvedKind,
}

impl ResolvedElement {
    /// The area this element can paint, including its stroke.
    fn painted_bounds(&self) -> Bounds {
        let ResolvedKind::Rect { stroke, .. } = &self.kind;
        let half_stroke = stroke.map_or(0.0, |s| s.width.to_f64() / 2.0);
        self.bounds.expanded(half_stroke)
    }
}

/// A scene with everything resolved, in painting order (later on top).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ResolvedScene {
    pub elements: Vec<ResolvedElement>,
}

impl ResolvedScene {
    /// The topmost element at a point.
    pub fn hit_test(&self, x: f64, y: f64) -> Option<&ElementId> {
        self.elements
            .iter()
            .rev()
            .find(|e| e.bounds.contains(x, y))
            .map(|e| &e.id)
    }

    pub fn bounds_of(&self, id: &ElementId) -> Option<Bounds> {
        self.elements.iter().find(|e| &e.id == id).map(|e| e.bounds)
    }

    /// The logical area that differs from `previous`, or `None` if nothing differs.
    pub fn changed_area(&self, previous: &ResolvedScene) -> Option<Bounds> {
        let mut area: Option<Bounds> = None;
        let mut add = |element: &ResolvedElement| {
            let painted = element.painted_bounds();
            area = Some(area.map_or(painted, |a| a.union(painted)));
        };
        for element in &self.elements {
            match previous.elements.iter().find(|e| e.id == element.id) {
                Some(old) if old == element => {}
                Some(old) => {
                    add(old);
                    add(element);
                }
                None => add(element),
            }
        }
        for old in &previous.elements {
            if !self.elements.iter().any(|e| e.id == old.id) {
                add(old);
            }
        }
        // Elements in a different relative order paint differently where they
        // overlap, so include all of them.
        let order = |scene: &ResolvedScene, other: &ResolvedScene| -> Vec<ElementId> {
            scene
                .elements
                .iter()
                .filter(|e| other.elements.iter().any(|o| o.id == e.id))
                .map(|e| e.id.clone())
                .collect()
        };
        if order(self, previous) != order(previous, self) {
            for element in self.elements.iter().chain(&previous.elements) {
                add(element);
            }
        }
        area
    }
}

/// Resolves `scene` at a point in time. Scenes have a single state until cues
/// arrive in M4, so `segment` and `t` have no effect yet.
pub fn evaluate(scene: &Scene, _segment: usize, _t: f64) -> ResolvedScene {
    let elements = scene
        .elements()
        .iter()
        .map(|element| {
            let ElementKind::Rect(rect) = element.kind();
            ResolvedElement {
                id: element.id().clone(),
                bounds: Bounds {
                    x: rect.x().to_f64(),
                    y: rect.y().to_f64(),
                    w: rect.w().to_f64(),
                    h: rect.h().to_f64(),
                },
                kind: ResolvedKind::Rect {
                    fill: rect.fill(),
                    stroke: rect.stroke(),
                    corner_radius: rect.corner_radius().to_f64(),
                },
            }
        })
        .collect();
    ResolvedScene { elements }
}
