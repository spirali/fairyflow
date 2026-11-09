//! Evaluation: turns a scene into world geometry in painting order.
//!
//! Three memoized values per element form a dependency graph: its `size` (local
//! bounds), its `local` position in the parent, and its `world` transform. A value
//! requested while it is being computed is a real cycle.

use crate::color::Color;
use crate::ids::ElementId;
use crate::model::{
    Anchor, Code, Defaults, Element, ElementKind, Part, Placement, Reference, Relative, Scene,
    Settings, Stack, StackAlign, StackDirection, Stroke,
};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

/// The size a missing image takes when the element does not set one.
const MISSING_IMAGE_SIZE: (f64, f64) = (400.0, 300.0);
/// A line can be picked up this far from its center, in logical pixels.
const LINE_HIT_DISTANCE: f64 = 6.0;
/// Longer dependency chains are refused, so that evaluation cannot run out of stack.
const MAX_DEPTH: usize = 1000;

/// A rectangle in logical slide pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Bounds {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Bounds {
        Bounds { x, y, w, h }
    }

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

    fn center(self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// The point of an anchor. A baseline is resolved by the caller.
    pub fn anchor(self, anchor: Anchor) -> (f64, f64) {
        let (cx, cy) = self.center();
        let (right, bottom) = (self.x + self.w, self.y + self.h);
        match anchor {
            Anchor::Center => (cx, cy),
            Anchor::Left => (self.x, cy),
            Anchor::Right => (right, cy),
            Anchor::Top => (cx, self.y),
            Anchor::Bottom | Anchor::Baseline => (cx, bottom),
            Anchor::TopLeft => (self.x, self.y),
            Anchor::TopRight => (right, self.y),
            Anchor::BottomLeft => (self.x, bottom),
            Anchor::BottomRight => (right, bottom),
        }
    }
}

/// A 2D affine transform: `x' = a x + c y + e`, `y' = b x + d y + f`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Affine {
    pub const IDENTITY: Affine = Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    pub fn translate(x: f64, y: f64) -> Affine {
        Affine {
            e: x,
            f: y,
            ..Affine::IDENTITY
        }
    }

    fn scale(x: f64, y: f64) -> Affine {
        Affine {
            a: x,
            d: y,
            ..Affine::IDENTITY
        }
    }

    fn rotate_degrees(angle: f64) -> Affine {
        let (sin, cos) = angle.to_radians().sin_cos();
        Affine {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            e: 0.0,
            f: 0.0,
        }
    }

    /// The transform applying `inner` first and then `self`.
    pub fn then_inner(self, inner: Affine) -> Affine {
        Affine {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e,
            f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }

    pub fn apply(self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    pub fn inverse(self) -> Option<Affine> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < 1e-12 {
            return None;
        }
        Some(Affine {
            a: self.d / det,
            b: -self.b / det,
            c: -self.c / det,
            d: self.a / det,
            e: (self.c * self.f - self.d * self.e) / det,
            f: (self.b * self.e - self.a * self.f) / det,
        })
    }

    /// The axis-aligned box around a transformed rectangle.
    pub fn apply_bounds(self, bounds: Bounds) -> Bounds {
        let corners = [
            self.apply(bounds.x, bounds.y),
            self.apply(bounds.x + bounds.w, bounds.y),
            self.apply(bounds.x, bounds.y + bounds.h),
            self.apply(bounds.x + bounds.w, bounds.y + bounds.h),
        ];
        let (mut left, mut top) = corners[0];
        let (mut right, mut bottom) = corners[0];
        for (x, y) in corners {
            left = left.min(x);
            right = right.max(x);
            top = top.min(y);
            bottom = bottom.max(y);
        }
        Bounds::new(left, top, right - left, bottom - top)
    }
}

/// A named part of laid-out text, in the element's local coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct TagMetrics {
    pub name: String,
    pub bounds: Bounds,
    pub baseline: f64,
}

/// A problem that does not stop the element from being drawn.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Diagnostic {
    MissingFont(String),
    UnknownLanguage(String),
    UnknownTheme(String),
    MissingImage { path: String, reason: String },
    MissingTag { element: ElementId, tag: String },
    MissingLines { element: ElementId },
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Diagnostic::MissingFont(name) => write!(f, "The font \"{name}\" was not found."),
            Diagnostic::UnknownLanguage(name) => {
                write!(
                    f,
                    "The language \"{name}\" is not known, so the code is not highlighted."
                )
            }
            Diagnostic::UnknownTheme(name) => {
                write!(f, "The syntax theme \"{name}\" is not known.")
            }
            Diagnostic::MissingImage { path, reason } => {
                write!(f, "The image \"{path}\" could not be read: {reason}")
            }
            Diagnostic::MissingTag { element, tag } => {
                write!(f, "{element} has no tag \"{tag}\".")
            }
            Diagnostic::MissingLines { element } => {
                write!(f, "{element} does not have those lines.")
            }
        }
    }
}

/// The measured layout of a text or code element.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextMetrics {
    pub w: f64,
    pub h: f64,
    pub lines: Vec<Bounds>,
    pub tags: Vec<TagMetrics>,
    pub max_font_size: f64,
    pub diagnostics: Vec<Diagnostic>,
}

/// What evaluation needs to know about fonts and files.
pub trait Measurer {
    fn text(&self, markup: &str, defaults: &Defaults) -> Arc<TextMetrics>;
    fn code(&self, code: &Code, defaults: &Defaults) -> Arc<TextMetrics>;
    /// The native size of an image, or why it cannot be read.
    fn image_size(&self, path: &str) -> Result<(f64, f64), String>;
}

/// Reports zero sizes. The dependency graph does not depend on sizes.
struct NullMeasurer;

impl Measurer for NullMeasurer {
    fn text(&self, _markup: &str, _defaults: &Defaults) -> Arc<TextMetrics> {
        Arc::new(TextMetrics::default())
    }
    fn code(&self, _code: &Code, _defaults: &Defaults) -> Arc<TextMetrics> {
        Arc::new(TextMetrics::default())
    }
    fn image_size(&self, _path: &str) -> Result<(f64, f64), String> {
        Ok((1.0, 1.0))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ResolvedKind {
    Rect {
        fill: Color,
        stroke: Option<Stroke>,
        corner_radius: f64,
    },
    Ellipse {
        fill: Option<Color>,
        stroke: Option<Stroke>,
    },
    Line {
        dx: f64,
        dy: f64,
        stroke: Stroke,
    },
    Text {
        markup: String,
    },
    Code {
        code: Code,
    },
    Image {
        path: String,
        found: bool,
    },
    Group,
    Stack,
}

impl ResolvedKind {
    fn is_container(&self) -> bool {
        matches!(self, ResolvedKind::Group | ResolvedKind::Stack)
    }
}

/// How an element sits inside its parent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalPlacement {
    pub x: f64,
    pub y: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    pub rotation: f64,
    pub pivot_x: f64,
    pub pivot_y: f64,
    pub opacity: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedElement {
    pub id: ElementId,
    /// Index in `ResolvedScene::elements`. Parents come before their children.
    pub parent: Option<usize>,
    /// The top-level element containing this one, or the element itself.
    pub outermost: ElementId,
    pub local: LocalPlacement,
    /// The element's bounds in its own coordinates.
    pub local_bounds: Bounds,
    /// Maps the element's own coordinates to the slide.
    pub transform: Affine,
    /// The axis-aligned box around the element on the slide.
    pub bounds: Bounds,
    /// Everything this element can paint, on the slide.
    pub painted: Bounds,
    /// This element's opacity multiplied by that of its ancestors.
    pub opacity: f64,
    pub kind: ResolvedKind,
}

/// A scene with everything resolved, in painting order (later on top).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ResolvedScene {
    pub elements: Vec<ResolvedElement>,
    pub diagnostics: Vec<Diagnostic>,
    /// Tags and line boxes on the slide are computed from these.
    pub text_metrics: HashMap<ElementId, Arc<TextMetrics>>,
}

fn point_to_segment(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length_squared = dx * dx + dy * dy;
    let t = if length_squared == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length_squared).clamp(0.0, 1.0)
    };
    ((p.0 - a.0 - t * dx).powi(2) + (p.1 - a.1 - t * dy).powi(2)).sqrt()
}

impl ResolvedElement {
    /// The position `x` and `y` report: a line's start, otherwise its top left.
    pub fn slide_position(&self) -> (f64, f64) {
        match self.kind {
            ResolvedKind::Line { .. } => self.transform.apply(0.0, 0.0),
            _ => (self.bounds.x, self.bounds.y),
        }
    }

    fn hit(&self, x: f64, y: f64) -> bool {
        if let ResolvedKind::Line { dx, dy, stroke } = &self.kind {
            let start = self.transform.apply(0.0, 0.0);
            let end = self.transform.apply(*dx, *dy);
            let reach = LINE_HIT_DISTANCE.max(stroke.width.to_f64() / 2.0);
            return point_to_segment((x, y), start, end) <= reach;
        }
        let Some((lx, ly)) = self.transform.inverse().map(|i| i.apply(x, y)) else {
            return false;
        };
        if !self.local_bounds.contains(lx, ly) {
            return false;
        }
        if matches!(self.kind, ResolvedKind::Ellipse { .. }) {
            let (cx, cy) = self.local_bounds.center();
            let nx = (lx - cx) / (self.local_bounds.w / 2.0);
            let ny = (ly - cy) / (self.local_bounds.h / 2.0);
            return nx * nx + ny * ny <= 1.0;
        }
        true
    }
}

impl ResolvedScene {
    fn hit_element(&self, x: f64, y: f64) -> Option<&ResolvedElement> {
        self.elements
            .iter()
            .rev()
            .find(|e| !e.kind.is_container() && e.hit(x, y))
    }

    /// The top-level element shown at a point, which is what a click selects.
    pub fn hit_test(&self, x: f64, y: f64) -> Option<&ElementId> {
        self.hit_element(x, y).map(|e| &e.outermost)
    }

    /// The innermost element at a point, which is what a double-click reaches.
    pub fn hit_leaf(&self, x: f64, y: f64) -> Option<&ElementId> {
        self.hit_element(x, y).map(|e| &e.id)
    }

    pub fn get(&self, id: &ElementId) -> Option<&ResolvedElement> {
        self.elements.iter().find(|e| &e.id == id)
    }

    pub fn bounds_of(&self, id: &ElementId) -> Option<Bounds> {
        self.get(id).map(|e| e.bounds)
    }

    /// The transform from an element's parent to the slide.
    pub fn parent_transform(&self, element: &ResolvedElement) -> Affine {
        element
            .parent
            .map_or(Affine::IDENTITY, |p| self.elements[p].transform)
    }

    /// Converts a distance on the slide to the coordinates of `id`'s parent.
    pub fn delta_to_parent(&self, id: &ElementId, dx: f64, dy: f64) -> (f64, f64) {
        let Some(element) = self.get(id) else {
            return (dx, dy);
        };
        let Some(inverse) = self.parent_transform(element).inverse() else {
            return (dx, dy);
        };
        (
            inverse.a * dx + inverse.c * dy,
            inverse.b * dx + inverse.d * dy,
        )
    }

    /// The area of a tag or of some lines, on the slide.
    pub fn part_bounds(&self, id: &ElementId, part: &Part) -> Option<Bounds> {
        let element = self.get(id)?;
        let metrics = self.text_metrics.get(id)?;
        let (bounds, _) = part_rect(metrics, part)?;
        Some(element.transform.apply_bounds(bounds))
    }

    /// The baseline point of a tag, on the slide.
    pub fn tag_baseline(&self, id: &ElementId, tag: &str) -> Option<(f64, f64)> {
        let element = self.get(id)?;
        let metrics = self.text_metrics.get(id)?;
        let found = metrics.tags.iter().find(|t| t.name == tag)?;
        Some(element.transform.apply(found.bounds.x, found.baseline))
    }

    /// The logical area that differs from `previous`, or `None` if nothing differs.
    pub fn changed_area(&self, previous: &ResolvedScene) -> Option<Bounds> {
        let paints = |e: &&ResolvedElement| !e.kind.is_container();
        let index = |scene: &'_ ResolvedScene| -> HashMap<ElementId, usize> {
            scene
                .elements
                .iter()
                .enumerate()
                .map(|(i, e)| (e.id.clone(), i))
                .collect()
        };
        let (now, before) = (index(self), index(previous));
        let mut area: Option<Bounds> = None;
        let mut add = |element: &ResolvedElement| {
            area = Some(area.map_or(element.painted, |a| a.union(element.painted)));
        };
        for element in self.elements.iter().filter(paints) {
            match before.get(&element.id).map(|i| &previous.elements[*i]) {
                Some(old) if same_appearance(old, element) => {}
                Some(old) => {
                    add(old);
                    add(element);
                }
                None => add(element),
            }
        }
        for old in previous.elements.iter().filter(paints) {
            if !now.contains_key(&old.id) {
                add(old);
            }
        }
        // Elements in a different relative order paint differently where they
        // overlap, so include all of them.
        let order = |scene: &ResolvedScene, other: &HashMap<ElementId, usize>| -> Vec<ElementId> {
            scene
                .elements
                .iter()
                .filter(paints)
                .filter(|e| other.contains_key(&e.id))
                .map(|e| e.id.clone())
                .collect()
        };
        if order(self, &before) != order(previous, &now) {
            for element in self
                .elements
                .iter()
                .chain(&previous.elements)
                .filter(paints)
            {
                add(element);
            }
        }
        area
    }
}

/// Parent indices may shift while the picture stays the same.
fn same_appearance(a: &ResolvedElement, b: &ResolvedElement) -> bool {
    a.transform == b.transform
        && a.local_bounds == b.local_bounds
        && a.opacity == b.opacity
        && a.kind == b.kind
}

fn part_rect(metrics: &TextMetrics, part: &Part) -> Option<(Bounds, Option<f64>)> {
    match part {
        Part::Tag(name) => metrics
            .tags
            .iter()
            .find(|t| &t.name == name)
            .map(|t| (t.bounds, Some(t.baseline))),
        Part::Lines(first, last) => {
            let start = (*first as usize).checked_sub(1)?;
            let selected = metrics.lines.get(start..(*last as usize))?;
            selected
                .iter()
                .copied()
                .reduce(Bounds::union)
                .map(|b| (b, None))
        }
    }
}

enum Slot<T> {
    Empty,
    InProgress,
    Done(T),
}

struct Node<'a> {
    element: &'a Element,
    parent: Option<usize>,
    children: Vec<usize>,
}

struct Resolver<'a, M: Measurer> {
    nodes: Vec<Node<'a>>,
    by_id: HashMap<&'a ElementId, usize>,
    settings: &'a Settings,
    measurer: &'a M,
    previous: Option<&'a ResolvedScene>,
    size: Vec<Slot<Bounds>>,
    local: Vec<Slot<(f64, f64)>>,
    world: Vec<Slot<Affine>>,
    metrics: Vec<Option<Arc<TextMetrics>>>,
    stack_layouts: HashMap<usize, Vec<(f64, f64)>>,
    diagnostics: Vec<Diagnostic>,
    stack: Vec<usize>,
    cycle: Option<Vec<ElementId>>,
}

fn pivot_of(group: &crate::model::Group, size: Bounds) -> (f64, f64) {
    group
        .pivot()
        .map_or_else(|| size.center(), |(x, y)| (x.to_f64(), y.to_f64()))
}

/// The transform of a group about its pivot, placed at `(x, y)`.
fn placed(element: &Element, x: f64, y: f64, size: Bounds) -> Affine {
    let translate = Affine::translate(x, y);
    let ElementKind::Group(group) = element.kind() else {
        return translate;
    };
    if group.is_unscaled_and_unrotated() {
        return translate;
    }
    let (cx, cy) = pivot_of(group, size);
    translate
        .then_inner(Affine::translate(cx, cy))
        .then_inner(Affine::rotate_degrees(group.rotation().to_f64()))
        .then_inner(Affine::scale(
            group.scale_x().to_f64(),
            group.scale_y().to_f64(),
        ))
        .then_inner(Affine::translate(-cx, -cy))
}

/// Whether the transform of `element` depends on the size of its contents.
fn transform_needs_size(element: &Element) -> bool {
    matches!(element.kind(), ElementKind::Group(g) if !g.is_unscaled_and_unrotated() && g.pivot().is_none())
}

impl<'a, M: Measurer> Resolver<'a, M> {
    fn new(
        scene: &'a Scene,
        settings: &'a Settings,
        measurer: &'a M,
        previous: Option<&'a ResolvedScene>,
    ) -> Resolver<'a, M> {
        fn add<'a>(
            nodes: &mut Vec<Node<'a>>,
            element: &'a Element,
            parent: Option<usize>,
        ) -> usize {
            let index = nodes.len();
            nodes.push(Node {
                element,
                parent,
                children: Vec::new(),
            });
            let children: Vec<usize> = element
                .children()
                .iter()
                .map(|child| add(nodes, child, Some(index)))
                .collect();
            nodes[index].children = children;
            index
        }
        let mut nodes = Vec::new();
        for element in scene.elements() {
            add(&mut nodes, element, None);
        }
        let by_id = nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.element.id(), i))
            .collect();
        let count = nodes.len();
        Resolver {
            nodes,
            by_id,
            settings,
            measurer,
            previous,
            size: (0..count).map(|_| Slot::Empty).collect(),
            local: (0..count).map(|_| Slot::Empty).collect(),
            world: (0..count).map(|_| Slot::Empty).collect(),
            metrics: vec![None; count],
            stack_layouts: HashMap::new(),
            diagnostics: Vec::new(),
            stack: Vec::new(),
            cycle: None,
        }
    }

    fn report_cycle(&mut self, node: usize) {
        if self.cycle.is_some() {
            return;
        }
        let from = self.stack.iter().position(|n| *n == node).unwrap_or(0);
        let mut seen = HashSet::new();
        let path = self.stack[from..]
            .iter()
            .filter(|n| seen.insert(**n))
            .map(|n| self.nodes[*n].element.id().clone())
            .collect();
        self.cycle = Some(path);
    }

    /// Enters a computation, or says why its result is unavailable.
    fn enter(&mut self, node: usize) -> bool {
        if self.stack.len() >= MAX_DEPTH {
            self.report_cycle(node);
            return false;
        }
        self.stack.push(node);
        true
    }

    fn leave(&mut self) {
        self.stack.pop();
    }

    fn text_metrics(&mut self, node: usize) -> Option<Arc<TextMetrics>> {
        if let Some(found) = &self.metrics[node] {
            return Some(found.clone());
        }
        let defaults = &self.settings.defaults;
        let measured = match self.nodes[node].element.kind() {
            ElementKind::Text(text) => self.measurer.text(text.markup(), defaults),
            ElementKind::Code(code) => self.measurer.code(code, defaults),
            _ => return None,
        };
        self.diagnostics
            .extend(measured.diagnostics.iter().cloned());
        self.metrics[node] = Some(measured.clone());
        Some(measured)
    }

    fn image_size(&mut self, image: &crate::model::Image) -> (f64, f64, Option<String>) {
        let native = self.measurer.image_size(image.path());
        let (nw, nh) = *native.as_ref().unwrap_or(&MISSING_IMAGE_SIZE);
        let aspect = nh / nw;
        let (w, h) = match (image.w().map(|v| v.to_f64()), image.h().map(|v| v.to_f64())) {
            (Some(w), Some(h)) => (w, h),
            (Some(w), None) => (w, w * aspect),
            (None, Some(h)) => (h / aspect, h),
            (None, None) => (nw, nh),
        };
        (w, h, native.err())
    }

    /// The bounds of an element's content in its own coordinates.
    fn size(&mut self, node: usize) -> Bounds {
        match self.size[node] {
            Slot::Done(value) => return value,
            Slot::InProgress => {
                self.report_cycle(node);
                return Bounds::default();
            }
            Slot::Empty => {}
        }
        if !self.enter(node) {
            return Bounds::default();
        }
        self.size[node] = Slot::InProgress;
        let element = self.nodes[node].element;
        let value = match element.kind() {
            ElementKind::Rect(r) => Bounds::new(0.0, 0.0, r.w().to_f64(), r.h().to_f64()),
            ElementKind::Ellipse(e) => Bounds::new(0.0, 0.0, e.w().to_f64(), e.h().to_f64()),
            ElementKind::Line(line) => {
                let (dx, dy) = (line.dx().to_f64(), line.dy().to_f64());
                Bounds::new(dx.min(0.0), dy.min(0.0), dx.abs(), dy.abs())
            }
            ElementKind::Text(_) | ElementKind::Code(_) => {
                let metrics = self.text_metrics(node).unwrap_or_default();
                Bounds::new(0.0, 0.0, metrics.w, metrics.h)
            }
            ElementKind::Image(image) => {
                let (w, h, problem) = self.image_size(image);
                if let Some(reason) = problem {
                    self.diagnostics.push(Diagnostic::MissingImage {
                        path: image.path().to_string(),
                        reason,
                    });
                }
                Bounds::new(0.0, 0.0, w, h)
            }
            ElementKind::Group(_) => {
                let children = self.nodes[node].children.clone();
                let mut area: Option<Bounds> = None;
                for child in children {
                    let bounds = self.in_parent(child);
                    area = Some(area.map_or(bounds, |a| a.union(bounds)));
                }
                area.unwrap_or_default()
            }
            ElementKind::Stack(stack) => self.stack_size(node, stack),
        };
        self.size[node] = Slot::Done(value);
        self.leave();
        value
    }

    /// Lays out a stack's children, recording each one's position.
    fn stack_size(&mut self, node: usize, stack: &Stack) -> Bounds {
        let children = self.nodes[node].children.clone();
        let boxes: Vec<Bounds> = children
            .iter()
            .map(|child| {
                let element = self.nodes[*child].element;
                let size = self.size(*child);
                placed(element, 0.0, 0.0, size).apply_bounds(size)
            })
            .collect();
        let row = stack.direction() == StackDirection::Row;
        let main = |b: &Bounds| if row { b.w } else { b.h };
        let cross = |b: &Bounds| if row { b.h } else { b.w };
        let gap = stack.gap().to_f64();
        let extent = boxes.iter().map(cross).fold(0.0, f64::max);
        let mut cursor = 0.0;
        let mut positions = Vec::with_capacity(boxes.len());
        for visual in &boxes {
            let offset = match stack.align() {
                StackAlign::Start => 0.0,
                StackAlign::Center => (extent - cross(visual)) / 2.0,
                StackAlign::End => extent - cross(visual),
            };
            // Places the child so its visible box, not its origin, lands in the slot.
            positions.push(if row {
                (cursor - visual.x, offset - visual.y)
            } else {
                (offset - visual.x, cursor - visual.y)
            });
            cursor += main(visual) + gap;
        }
        self.stack_layouts.insert(node, positions);
        let length = if boxes.is_empty() { 0.0 } else { cursor - gap };
        if row {
            Bounds::new(0.0, 0.0, length, extent)
        } else {
            Bounds::new(0.0, 0.0, extent, length)
        }
    }

    /// An element's bounds in its parent's coordinates.
    fn in_parent(&mut self, node: usize) -> Bounds {
        let (x, y) = self.local(node);
        let size = self.size(node);
        placed(self.nodes[node].element, x, y, size).apply_bounds(size)
    }

    /// An element's position in its parent's coordinates.
    fn local(&mut self, node: usize) -> (f64, f64) {
        match self.local[node] {
            Slot::Done(value) => return value,
            Slot::InProgress => {
                self.report_cycle(node);
                return (0.0, 0.0);
            }
            Slot::Empty => {}
        }
        if !self.enter(node) {
            return (0.0, 0.0);
        }
        self.local[node] = Slot::InProgress;
        let value = self.compute_local(node);
        self.local[node] = Slot::Done(value);
        self.leave();
        value
    }

    fn compute_local(&mut self, node: usize) -> (f64, f64) {
        let parent = self.nodes[node].parent;
        if let Some(p) = parent
            && matches!(self.nodes[p].element.kind(), ElementKind::Stack(_))
        {
            self.size(p);
            let index = self.nodes[p]
                .children
                .iter()
                .position(|c| *c == node)
                .expect("a child is listed by its parent");
            return self
                .stack_layouts
                .get(&p)
                .and_then(|l| l.get(index).copied())
                .unwrap_or((0.0, 0.0));
        }
        let element = self.nodes[node].element;
        match element.placement() {
            Placement::Absolute { x, y } => (x.to_f64(), y.to_f64()),
            Placement::Relative(relative) => {
                let Some((tx, ty)) = self.target_point(node, relative) else {
                    return self.last_position(node);
                };
                let size = self.size(node);
                let visual = placed(element, 0.0, 0.0, size).apply_bounds(size);
                let (ox, oy) = visual.anchor(relative.own_anchor);
                (
                    tx + relative.dx.to_f64() - ox,
                    ty + relative.dy.to_f64() - oy,
                )
            }
        }
    }

    /// Where an element was when its relation last resolved.
    fn last_position(&self, node: usize) -> (f64, f64) {
        self.previous
            .and_then(|p| p.get(self.nodes[node].element.id()))
            .map_or((0.0, 0.0), |e| (e.local.x, e.local.y))
    }

    /// The point a relation refers to, in the coordinates of `node`'s parent.
    /// `None` means it refers to a tag that is gone and the element should stay put.
    fn target_point(&mut self, node: usize, relative: &Relative) -> Option<(f64, f64)> {
        let parent = self.nodes[node].parent;
        let (id, part) = match &relative.reference {
            Reference::Slide => {
                let (w, h) = self.settings.resolution;
                let point =
                    Bounds::new(0.0, 0.0, f64::from(w), f64::from(h)).anchor(relative.anchor);
                return Some(self.world_to_parent(parent, point));
            }
            Reference::Element { id, part } => (id, part),
        };
        let Some(&target) = self.by_id.get(id) else {
            return Some((0.0, 0.0));
        };
        let size = self.size(target);
        let (rect, baseline, found) = self.part_of(target, part.as_ref(), size);
        let remembered = self
            .previous
            .is_some_and(|p| p.get(self.nodes[node].element.id()).is_some());
        if !found && remembered {
            return None;
        }
        let (x, y) = self.local(target);
        let local = placed(self.nodes[target].element, x, y, size);
        let sibling = self.nodes[target].parent == parent;
        let to_space = if sibling {
            local
        } else {
            let above = self.parent_world(target);
            above.then_inner(local)
        };
        let point = match (relative.anchor, baseline) {
            (Anchor::Baseline, Some(baseline)) => to_space.apply(rect.x, baseline),
            _ => to_space.apply_bounds(rect).anchor(relative.anchor),
        };
        Some(if sibling {
            point
        } else {
            self.world_to_parent(parent, point)
        })
    }

    fn part_of(
        &mut self,
        target: usize,
        part: Option<&Part>,
        whole: Bounds,
    ) -> (Bounds, Option<f64>, bool) {
        let Some(part) = part else {
            return (whole, None, true);
        };
        let found = self
            .text_metrics(target)
            .and_then(|metrics| part_rect(&metrics, part));
        match found {
            Some((rect, baseline)) => (rect, baseline, true),
            None => {
                let element = self.nodes[target].element.id().clone();
                self.diagnostics.push(match part {
                    Part::Tag(tag) => Diagnostic::MissingTag {
                        element,
                        tag: tag.clone(),
                    },
                    Part::Lines(..) => Diagnostic::MissingLines { element },
                });
                (whole, None, false)
            }
        }
    }

    fn parent_world(&mut self, node: usize) -> Affine {
        match self.nodes[node].parent {
            None => Affine::IDENTITY,
            Some(parent) => self.world(parent),
        }
    }

    fn world_to_parent(&mut self, parent: Option<usize>, point: (f64, f64)) -> (f64, f64) {
        let Some(parent) = parent else {
            return point;
        };
        let world = self.world(parent);
        world
            .inverse()
            .map_or(point, |inverse| inverse.apply(point.0, point.1))
    }

    /// The transform from an element's own coordinates to the slide.
    fn world(&mut self, node: usize) -> Affine {
        match self.world[node] {
            Slot::Done(value) => return value,
            Slot::InProgress => {
                self.report_cycle(node);
                return Affine::IDENTITY;
            }
            Slot::Empty => {}
        }
        if !self.enter(node) {
            return Affine::IDENTITY;
        }
        self.world[node] = Slot::InProgress;
        let above = self.parent_world(node);
        let (x, y) = self.local(node);
        let element = self.nodes[node].element;
        let size = if transform_needs_size(element) {
            self.size(node)
        } else {
            Bounds::default()
        };
        let value = above.then_inner(placed(element, x, y, size));
        self.world[node] = Slot::Done(value);
        self.leave();
        value
    }

    fn resolve_kind(&mut self, node: usize) -> ResolvedKind {
        match self.nodes[node].element.kind() {
            ElementKind::Rect(rect) => ResolvedKind::Rect {
                fill: rect.fill(),
                stroke: rect.stroke(),
                corner_radius: rect.corner_radius().to_f64(),
            },
            ElementKind::Ellipse(ellipse) => ResolvedKind::Ellipse {
                fill: ellipse.fill(),
                stroke: ellipse.stroke(),
            },
            ElementKind::Line(line) => ResolvedKind::Line {
                dx: line.dx().to_f64(),
                dy: line.dy().to_f64(),
                stroke: line.stroke(),
            },
            ElementKind::Text(text) => ResolvedKind::Text {
                markup: text.markup().to_string(),
            },
            ElementKind::Code(code) => ResolvedKind::Code { code: code.clone() },
            ElementKind::Image(image) => ResolvedKind::Image {
                path: image.path().to_string(),
                found: self.image_size(image).2.is_none(),
            },
            ElementKind::Group(_) => ResolvedKind::Group,
            ElementKind::Stack(_) => ResolvedKind::Stack,
        }
    }

    fn painted_margin(&mut self, node: usize) -> f64 {
        match self.nodes[node].element.kind() {
            ElementKind::Rect(r) => r.stroke().map_or(0.0, |s| s.width.to_f64() / 2.0),
            ElementKind::Ellipse(e) => e.stroke().map_or(0.0, |s| s.width.to_f64() / 2.0),
            ElementKind::Line(l) => l.stroke().width.to_f64() / 2.0,
            ElementKind::Text(_) | ElementKind::Code(_) => self
                .text_metrics(node)
                .map_or(0.0, |metrics| metrics.max_font_size / 4.0),
            _ => 0.0,
        }
    }

    fn emit(
        &mut self,
        node: usize,
        parent_index: Option<usize>,
        outermost: &ElementId,
        inherited_opacity: f64,
        out: &mut ResolvedScene,
    ) {
        let element = self.nodes[node].element;
        let (x, y) = self.local(node);
        let local_bounds = self.size(node);
        let transform = self.world(node);
        let (mut own_opacity, mut scale_x, mut scale_y, mut rotation) = (1.0, 1.0, 1.0, 0.0);
        let (mut pivot_x, mut pivot_y) = local_bounds.center();
        if let ElementKind::Group(group) = element.kind() {
            (pivot_x, pivot_y) = pivot_of(group, local_bounds);
            own_opacity = group.opacity().to_f64();
            scale_x = group.scale_x().to_f64();
            scale_y = group.scale_y().to_f64();
            rotation = group.rotation().to_f64();
        }
        let opacity = inherited_opacity * own_opacity;
        let margin = self.painted_margin(node);
        let kind = self.resolve_kind(node);
        if let Some(metrics) = self.metrics[node].clone() {
            out.text_metrics.insert(element.id().clone(), metrics);
        }
        let index = out.elements.len();
        out.elements.push(ResolvedElement {
            id: element.id().clone(),
            parent: parent_index,
            outermost: outermost.clone(),
            local: LocalPlacement {
                x,
                y,
                scale_x,
                scale_y,
                rotation,
                pivot_x,
                pivot_y,
                opacity: own_opacity,
            },
            local_bounds,
            transform,
            bounds: transform.apply_bounds(local_bounds),
            painted: transform.apply_bounds(local_bounds.expanded(margin)),
            opacity,
            kind,
        });
        for child in self.nodes[node].children.clone() {
            self.emit(child, Some(index), outermost, opacity, out);
        }
    }
}

/// Resolves `scene` at a point in time. Scenes have a single state until cues
/// arrive in M4, so `segment` and `t` have no effect yet.
pub fn evaluate<M: Measurer>(
    scene: &Scene,
    settings: &Settings,
    segment: usize,
    t: f64,
    measurer: &M,
) -> ResolvedScene {
    evaluate_after(None, scene, settings, segment, t, measurer)
}

/// Like `evaluate`, with an earlier result of the same scene, so that a relation
/// to a tag that has gone away keeps the position it had.
pub fn evaluate_after<M: Measurer>(
    previous: Option<&ResolvedScene>,
    scene: &Scene,
    settings: &Settings,
    _segment: usize,
    _t: f64,
    measurer: &M,
) -> ResolvedScene {
    let mut resolver = Resolver::new(scene, settings, measurer, previous);
    let mut out = ResolvedScene::default();
    let roots: Vec<usize> = (0..resolver.nodes.len())
        .filter(|n| resolver.nodes[*n].parent.is_none())
        .collect();
    for root in roots {
        let outermost = resolver.nodes[root].element.id().clone();
        resolver.emit(root, None, &outermost, 1.0, &mut out);
    }
    let mut seen = HashSet::new();
    out.diagnostics = resolver
        .diagnostics
        .into_iter()
        .filter(|d| seen.insert(d.clone()))
        .collect();
    out
}

/// The elements of a relation cycle, if the scene has one.
pub(crate) fn find_cycle(scene: &Scene) -> Option<Vec<ElementId>> {
    let settings = Settings::default();
    let mut resolver = Resolver::new(scene, &settings, &NullMeasurer, None);
    for node in 0..resolver.nodes.len() {
        resolver.world(node);
        resolver.size(node);
        if resolver.cycle.is_some() {
            break;
        }
    }
    resolver.cycle
}
