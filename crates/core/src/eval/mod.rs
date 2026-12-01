//! Evaluation: turns a scene into world geometry in painting order.
//!
//! Three memoized values per element form a dependency graph: its `size` (local
//! bounds), its `local` position in the parent, and its `world` transform. A value
//! requested while it is being computed is a real cycle.

mod geometry;
pub use geometry::*;
mod diagnostic;
pub use diagnostic::*;
mod resolved;
pub use resolved::*;
mod stroke;
pub use stroke::ResolvedStroke;

use crate::color::{Color, ColorRef};
use crate::coord::Coord;
use crate::expr::{EvalValue, Problem};
use crate::ids::ElementId;
use crate::model::{
    Anchor, Code, Direction, Element, ElementKind, Group, LineCap, Math, Part, Placement, Scene,
    Settings, Stroke, Text,
};
use crate::track::{PropKey, Value};

use crate::path_end::{ArrowGeometry, EndInput, Outline};
use crate::track::{Property, SegmentOrder, sample};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

pub(crate) mod bindings;
mod calls;
mod inputs;
pub use bindings::{evaluate_binding, evaluate_binding_with};
pub use calls::{CallSite, Calls, ChildInfo, Moment, NoCalls, Reader, SiteOwner};
pub use inputs::{component_inputs, evaluate_variable, evaluate_variable_with};

/// The size a missing image takes when the element does not set one.
const MISSING_IMAGE_SIZE: (f64, f64) = (400.0, 300.0);
/// A line can be picked up this far from its center, in logical pixels.
const LINE_HIT_DISTANCE: f64 = 6.0;
/// Longer dependency chains are refused, so that evaluation cannot run out of stack.
const MAX_DEPTH: usize = 300;
/// A frame redraws at most this many separate rectangles.
pub const MAX_CHANGED_RECTS: usize = 8;
/// With more changes than this, a single rectangle is close enough, and cheaper to find.
const MAX_RECTS_BEFORE_JOINING: usize = 64;

/// Where an image is drawn inside a box at the origin: `(x, y, w, h)`. Unless `stretch`, the
/// image is as large as fits and centered. Must match the `keep_aspect` placement in
/// `render_image` (fairyflow-raster).
pub fn fit_rect(
    box_w: f64,
    box_h: f64,
    natural_w: f64,
    natural_h: f64,
    stretch: bool,
) -> (f64, f64, f64, f64) {
    if stretch || natural_w <= 0.0 || natural_h <= 0.0 {
        return (0.0, 0.0, box_w, box_h);
    }
    let s = (box_w / natural_w).min(box_h / natural_h);
    let (w, h) = (natural_w * s, natural_h * s);
    ((box_w - w) / 2.0, (box_h - h) / 2.0, w, h)
}

/// What evaluation needs to know about fonts and files.
pub trait Measurer {
    /// Lays out a text with its own style; `settings` resolves project colors.
    fn text(&self, text: &Text, settings: &Settings) -> Arc<TextMetrics>;
    fn code(&self, code: &Code, settings: &Settings) -> Arc<TextMetrics>;
    /// The size of a formula at its own size.
    fn math(&self, math: &Math, settings: &Settings) -> Arc<MathMetrics>;
    /// The native size of an image, or why it cannot be read.
    fn image_size(&self, path: &str) -> Result<(f64, f64), String>;
    /// Whether an image has a painted pixel at `(u, v)`, each from 0 to 1
    /// across the image. `None` when no pixels are at hand, which counts as a hit.
    fn image_opaque_at(&self, _path: &str, _u: f64, _v: f64) -> Option<bool> {
        None
    }
}

/// Reports zero sizes. The dependency graph does not depend on sizes.
pub struct NullMeasurer;

impl Measurer for NullMeasurer {
    fn text(&self, _text: &Text, _settings: &Settings) -> Arc<TextMetrics> {
        Arc::new(TextMetrics::default())
    }
    fn code(&self, _code: &Code, _settings: &Settings) -> Arc<TextMetrics> {
        Arc::new(TextMetrics::default())
    }
    fn math(&self, _math: &Math, _settings: &Settings) -> Arc<MathMetrics> {
        Arc::new(MathMetrics::default())
    }
    fn image_size(&self, _path: &str) -> Result<(f64, f64), String> {
        Ok((1.0, 1.0))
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

/// An element's values at one moment.
#[derive(Clone, Copy)]
struct Animated {
    /// Replaces the placement's two numbers: `x`, `y` or the relation's offset.
    x: Option<f64>,
    y: Option<f64>,
    scale_x: f64,
    scale_y: f64,
    rotation: f64,
    opacity: f64,
    /// The pivot as fractions of the box, or a point in the element's own coordinates when an
    /// expression binds it.
    pivot_fraction: (f64, f64),
    pivot: Option<(f64, f64)>,
    needs_size: bool,
    end_x: Option<f64>,
    end_y: Option<f64>,
    fill: Option<Color>,
    stroke_color: Option<Color>,
    stroke_width: Option<f64>,
    dash_offset: Option<f64>,
    /// A group's animated size and alignment.
    w: Option<f64>,
    h: Option<f64>,
    align_x: Option<f64>,
    align_y: Option<f64>,
}

impl Animated {
    fn at(
        element: &Element,
        order: &SegmentOrder<'_>,
        moment: Moment,
        settings: &Settings,
    ) -> Animated {
        let value = |property: Property| {
            element.track(property).and_then(|track| {
                sample(track, order, moment.segment, moment.t, &settings.constants)
            })
        };
        let number = |property, fallback: f64| {
            value(property)
                .and_then(|v| v.as_number())
                .unwrap_or(fallback)
        };
        let color =
            |property| value(property).and_then(|v| v.as_color().map(|c| settings.resolve(c)));
        let transform = element.transform();
        let (pivot_x, pivot_y) = transform.pivot();
        let pivot_fraction = (pivot_x.to_f64(), pivot_y.to_f64());
        let bound_pivot = element.expr(PropKey::Pivot).is_some();
        let turns = !transform.is_unscaled_and_unrotated()
            || [Property::ScaleX, Property::ScaleY, Property::Rotation]
                .iter()
                .any(|p| element.tracks().contains_key(p))
            || [PropKey::ScaleX, PropKey::ScaleY, PropKey::Rotation]
                .iter()
                .any(|k| element.exprs().contains_key(k));
        Animated {
            x: value(Property::X).and_then(|v| v.as_number()),
            y: value(Property::Y).and_then(|v| v.as_number()),
            scale_x: number(Property::ScaleX, transform.scale_x().to_f64()),
            scale_y: number(Property::ScaleY, transform.scale_y().to_f64()),
            rotation: number(Property::Rotation, transform.rotation().to_f64()),
            opacity: number(Property::Opacity, transform.opacity().to_f64()),
            pivot_fraction,
            pivot: None,
            // A pinned path turns about its start, so it never needs its size here.
            needs_size: turns && !bound_pivot && !element.kind().is_pinned_path(),
            end_x: value(Property::EndX).and_then(|v| v.as_number()),
            end_y: value(Property::EndY).and_then(|v| v.as_number()),
            fill: color(Property::Fill),
            stroke_color: color(Property::StrokeColor),
            stroke_width: value(Property::StrokeWidth).and_then(|v| v.as_number()),
            dash_offset: value(Property::DashOffset).and_then(|v| v.as_number()),
            w: value(Property::W).and_then(|v| v.as_number()),
            h: value(Property::H).and_then(|v| v.as_number()),
            align_x: value(Property::AlignX).and_then(|v| v.as_number()),
            align_y: value(Property::AlignY).and_then(|v| v.as_number()),
        }
    }

    fn pivot_for(&self, size: Bounds) -> (f64, f64) {
        self.pivot.unwrap_or((
            size.x + self.pivot_fraction.0 * size.w,
            size.y + self.pivot_fraction.1 * size.h,
        ))
    }

    /// The transform of an element about its pivot, placed at `(x, y)`.
    fn placed(&self, x: f64, y: f64, size: Bounds) -> Affine {
        let translate = Affine::translate(x, y);
        if self.scale_x == 1.0 && self.scale_y == 1.0 && self.rotation == 0.0 {
            return translate;
        }
        let (cx, cy) = self.pivot_for(size);
        translate
            .then_inner(Affine::translate(cx, cy))
            .then_inner(Affine::rotate_degrees(self.rotation))
            .then_inner(Affine::scale(self.scale_x, self.scale_y))
            .then_inner(Affine::translate(-cx, -cy))
    }
}

struct Resolver<'a, M: Measurer> {
    scene: &'a Scene,
    nodes: Vec<Node<'a>>,
    by_id: HashMap<&'a ElementId, usize>,
    settings: &'a Settings,
    measurer: &'a M,
    /// The functions expressions can call (feature 021).
    calls: &'a dyn Calls,
    moment: Moment,
    /// Where the scene is in the presentation (feature 022).
    place: Place,
    order: SegmentOrder<'a>,
    animated: Vec<Animated>,
    /// Lazily evaluated bound properties, one slot per (element, property).
    values: HashMap<(usize, PropKey), Slot<EvalValue>>,
    /// Lazily evaluated variables, per owning group (`None` for the slide) and name.
    /// By owner, then name, so a value already worked out is found without copying its name.
    var_values: HashMap<Option<usize>, HashMap<String, Slot<EvalValue>>>,
    /// Children by name per group (`None` for the top level), built when first needed.
    names: HashMap<Option<usize>, Arc<HashMap<&'a str, usize>>>,
    /// How many times an element's size, position or transform was asked for while it was
    /// being computed.
    cycle_hits: u32,
    /// Text and code with their substitutions made, for the nodes that have any.
    shown: HashMap<usize, Arc<bindings::Shown>>,
    shown_done: Vec<bool>,
    shown_busy: HashSet<usize>,
    /// Bound properties and variables being computed, innermost last.
    eval_stack: Vec<bindings::Entry>,
    /// Entries known to be part of a cycle; they take their fallbacks when they finish.
    cyclic: HashSet<bindings::Entry>,
    /// Treat elements outside their lifetime as alive, so every dependency is seen.
    see_dead: bool,
    /// The properties that closed a cycle, as `element.property`.
    expr_cycles: Vec<String>,
    /// Each node's sampled `shape` track, when it has one.
    shapes: Vec<Option<Arc<crate::shape::Shape>>>,
    /// Each node's sampled `dash` track, when it has one.
    dashes: Vec<Option<Arc<[Coord]>>>,
    arrows: Vec<Option<Arc<ArrowGeometry>>>,
    alive: Vec<bool>,
    /// Whether each image measured so far loaded, so drawing it does not look it up again.
    image_found: HashMap<usize, bool>,
    size: Vec<Slot<Bounds>>,
    /// A row's or column's extent across, measured without the children that read its room.
    cross_extent: Vec<Slot<f64>>,
    local: Vec<Slot<(f64, f64)>>,
    world: Vec<Slot<Affine>>,
    metrics: Vec<Option<Arc<TextMetrics>>>,
    /// The measured size of each formula, by node.
    math_metrics: HashMap<usize, Arc<MathMetrics>>,
    /// Where its row or column placed each child that the run lays out, by node.
    stack_positions: Vec<Option<(f64, f64)>>,
    /// Each free group's content box: what its automatically placed children align in.
    content: HashMap<usize, Bounds>,
    diagnostics: Vec<Diagnostic>,
    stack: Vec<usize>,
    cycle: Option<Vec<ElementId>>,
    /// Elements whose expressions read a component's child that is not there at this moment
    /// (feature 023, R-11): placed, but not drawn.
    absent: HashSet<usize>,
}

impl<'a, M: Measurer> Resolver<'a, M> {
    fn new(
        scene: &'a Scene,
        settings: &'a Settings,
        measurer: &'a M,
        calls: &'a dyn Calls,
        moment: Moment,
        place: Place,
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
        let order = scene.segment_order();
        let animated: Vec<Animated> = nodes
            .iter()
            .map(|n| Animated::at(n.element, &order, moment, settings))
            .collect();
        let sampled = |element: &Element, property| {
            element.track(property).and_then(|track| {
                sample(track, &order, moment.segment, moment.t, &settings.constants)
            })
        };
        let shapes = nodes
            .iter()
            .map(|n| sampled(n.element, Property::Shape).and_then(|v| v.as_shape().cloned()))
            .collect();
        let dashes = nodes
            .iter()
            .map(|n| match sampled(n.element, Property::Dash) {
                Some(Value::Dash(lengths)) => Some(lengths),
                _ => None,
            })
            .collect();
        let mut alive = Vec::with_capacity(count);
        for (index, node) in nodes.iter().enumerate() {
            let (first, last) = scene.lifetime_range(node.element.lifetime());
            let own = (first..=last).contains(&moment.segment);
            let inherited = nodes[index].parent.is_none_or(|p: usize| alive[p]);
            alive.push(own && inherited);
        }
        Resolver {
            scene,
            nodes,
            by_id,
            settings,
            measurer,
            calls,
            moment,
            place,
            order,
            animated,
            values: HashMap::new(),
            var_values: HashMap::new(),
            names: HashMap::new(),
            cycle_hits: 0,
            eval_stack: Vec::new(),
            shown: HashMap::new(),
            shown_done: vec![false; count],
            shown_busy: HashSet::new(),
            cyclic: HashSet::new(),
            see_dead: false,
            expr_cycles: Vec::new(),
            shapes,
            dashes,
            arrows: vec![None; count],
            alive,
            image_found: HashMap::new(),
            size: (0..count).map(|_| Slot::Empty).collect(),
            cross_extent: (0..count).map(|_| Slot::Empty).collect(),
            local: (0..count).map(|_| Slot::Empty).collect(),
            world: (0..count).map(|_| Slot::Empty).collect(),
            metrics: vec![None; count],
            math_metrics: HashMap::new(),
            stack_positions: vec![None; count],
            absent: HashSet::new(),
            content: HashMap::new(),
            diagnostics: Vec::new(),
            stack: Vec::new(),
            cycle: None,
        }
    }

    fn report_cycle(&mut self, node: usize) {
        self.cycle_hits += 1;
        if self.cycle.is_some() {
            return;
        }
        let from = self.stack.iter().position(|n| *n == node).unwrap_or(0);
        let mut seen = HashSet::new();
        let path = self.stack[from..]
            .iter()
            .filter(|n| seen.insert(**n))
            .map(|n| *self.nodes[*n].element.id())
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
        let element = self.nodes[node].element;
        let shown = self.shown(node);
        let (measured, own_font, color) = match (element.kind(), shown.as_deref()) {
            (ElementKind::Text(_), Some(bindings::Shown::Text(text)))
            | (ElementKind::Text(text), _) => (
                self.measurer.text(text, self.settings),
                text.font(),
                text.color(),
            ),
            (ElementKind::Code(_), Some(bindings::Shown::Code(code)))
            | (ElementKind::Code(code), _) => (
                self.measurer.code(code, self.settings),
                code.font(),
                code.color(),
            ),
            _ => return None,
        };
        // The measurer does not know the element; a missing font that is the element's own
        // font belongs to it, so the properties panel can show it at the field (feature 015).
        self.diagnostics
            .extend(measured.diagnostics.iter().map(|d| match d {
                Diagnostic::MissingFont {
                    element: None,
                    font,
                    ..
                } if font == own_font => Diagnostic::MissingFont {
                    element: Some(*element.id()),
                    member: Some("font"),
                    font: font.clone(),
                },
                other => other.clone(),
            }));
        self.check_color(element.id(), color);
        self.metrics[node] = Some(measured.clone());
        Some(measured)
    }

    fn math_metrics(&mut self, node: usize) -> Option<Arc<MathMetrics>> {
        if let Some(found) = self.math_metrics.get(&node) {
            return Some(found.clone());
        }
        let element = self.nodes[node].element;
        let ElementKind::Math(math) = element.kind() else {
            return None;
        };
        let measured = self.measurer.math(math, self.settings);
        if let Some(error) = &measured.error {
            self.diagnostics.push(Diagnostic::Math {
                element: *element.id(),
                message: error.message.clone(),
                line: error.line,
                column: error.column,
            });
        }
        self.check_color(element.id(), &math.style.color);
        self.math_metrics.insert(node, measured.clone());
        Some(measured)
    }

    /// Reports an element's own color when it names none of the project's.
    fn check_color(&mut self, element: &ElementId, color: &ColorRef) {
        if let Some(name) = color.name()
            && !self.settings.defines(color)
        {
            self.diagnostics.push(Diagnostic::UnknownColor {
                element: *element,
                name: name.to_string(),
            });
        }
    }

    fn image_size(
        &mut self,
        node: usize,
        image: &crate::model::Image,
    ) -> (f64, f64, Option<String>) {
        let native = self.measurer.image_size(image.path());
        self.image_found.insert(node, native.is_ok());
        let (nw, nh) = *native.as_ref().unwrap_or(&MISSING_IMAGE_SIZE);
        let aspect = nh / nw;
        let stored_w = image.w().map(Coord::to_f64);
        let stored_h = image.h().map(Coord::to_f64);
        let (w, h) = match (
            self.dim(node, PropKey::W, stored_w),
            self.dim(node, PropKey::H, stored_h),
        ) {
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
            ElementKind::Rect(r) => {
                let (w, h) = self.lengths(node, r.w(), r.h());
                Bounds::new(0.0, 0.0, w, h)
            }
            ElementKind::Ellipse(e) => {
                let (w, h) = self.lengths(node, e.w(), e.h());
                Bounds::new(0.0, 0.0, w, h)
            }
            ElementKind::Text(_) | ElementKind::Code(_) => {
                let metrics = self.text_metrics(node).unwrap_or_default();
                Bounds::new(0.0, 0.0, metrics.w, metrics.h)
            }
            ElementKind::Math(_) => {
                let metrics = self.math_metrics(node).unwrap_or_default();
                Bounds::new(0.0, 0.0, metrics.w, metrics.h)
            }
            ElementKind::Image(image) => {
                let (w, h, problem) = self.image_size(node, image);
                if let Some(reason) = problem {
                    self.diagnostics.push(Diagnostic::MissingImage {
                        path: image.path().to_string(),
                        reason,
                    });
                }
                Bounds::new(0.0, 0.0, w, h)
            }
            ElementKind::Group(group) if group.direction().is_some() => self.run_size(node, group),
            ElementKind::Group(group) => {
                // Sized axes come from the group; the others from its content plus padding.
                let (w, h) = self.group_dims(node, group);
                let padding = self.padding_of(node, group);
                let content = self.content_box(node);
                let (x, w) = match w {
                    Some(w) => (0.0, w),
                    None => (content.x - padding, content.w + 2.0 * padding),
                };
                let (y, h) = match h {
                    Some(h) => (0.0, h),
                    None => (content.y - padding, content.h + 2.0 * padding),
                };
                Bounds::new(x, y, w, h)
            }
            ElementKind::Component(component) => {
                let (w, h) = self.lengths(node, component.w, component.h);
                Bounds::new(0.0, 0.0, w, h)
            }
            ElementKind::Path(path) if uses_geometry(path) => {
                let geometry = self.path_geometry(node, path);
                let b = geometry.bounds();
                Bounds::new(b.x0, b.y0, b.width(), b.height())
            }
            ElementKind::Path(path) => {
                let shape = self.shapes[node].clone();
                let shape = shape.as_deref().unwrap_or(path.shape());
                let b = shape.bounds();
                Bounds::new(b.x0, b.y0, b.width(), b.height())
            }
        };
        self.size[node] = Slot::Done(value);
        self.leave();
        value
    }

    /// The slide's size in pixels.
    fn slide_size(&self) -> (f64, f64) {
        let (w, h) = self.settings.resolution;
        (f64::from(w), f64::from(h))
    }

    /// A width and height in pixels.
    fn lengths(&mut self, node: usize, w: Coord, h: Coord) -> (f64, f64) {
        let w = self.dim(node, PropKey::W, Some(w.to_f64())).unwrap_or(0.0);
        let h = self.dim(node, PropKey::H, Some(h.to_f64())).unwrap_or(0.0);
        if w <= 0.0 || h <= 0.0 {
            self.diagnostics.push(Diagnostic::EmptySize {
                element: *self.nodes[node].element.id(),
            });
            return (w.max(0.0), h.max(0.0));
        }
        (w, h)
    }

    /// A group's fixed width and height in pixels, where it has them.
    fn group_dims(&mut self, node: usize, group: &Group) -> (Option<f64>, Option<f64>) {
        (
            self.dim(node, PropKey::W, group.w().map(Coord::to_f64)),
            self.dim(node, PropKey::H, group.h().map(Coord::to_f64)),
        )
    }

    /// A group's gap and padding, which expressions may bind.
    fn gap_of(&mut self, node: usize, group: &Group) -> f64 {
        self.bound_number(node, PropKey::Gap)
            .unwrap_or_else(|| group.gap().to_f64())
    }

    fn padding_of(&mut self, node: usize, group: &Group) -> f64 {
        self.bound_number(node, PropKey::Padding)
            .unwrap_or_else(|| group.padding().to_f64())
    }

    /// An element's box as its parent sees it: placed at the origin, turned and scaled.
    fn visual(&mut self, node: usize, size: Bounds) -> Bounds {
        self.geom(node).placed(0.0, 0.0, size).apply_bounds(size)
    }

    /// A group's alignment fractions at this moment.
    fn group_align(&mut self, node: usize, group: &Group) -> (f64, f64) {
        let animated = self.animated[node];
        let (fx, fy) = group.align();
        (
            self.bound_number(node, PropKey::AlignX)
                .or(animated.align_x)
                .unwrap_or_else(|| fx.to_f64()),
            self.bound_number(node, PropKey::AlignY)
                .or(animated.align_y)
                .unwrap_or_else(|| fy.to_f64()),
        )
    }

    /// The extent across of an unsized row or column: the widest (or tallest) child that does not
    /// read its room. When every child reads it, their fallbacks decide, so the run has a size.
    pub(super) fn cross_extent(&mut self, node: usize) -> f64 {
        match self.cross_extent[node] {
            Slot::Done(value) => return value,
            Slot::InProgress => {
                self.report_cycle(node);
                return 0.0;
            }
            Slot::Empty => {}
        }
        self.cross_extent[node] = Slot::InProgress;
        let value = self.measure_cross_extent(node);
        self.cross_extent[node] = Slot::Done(value);
        value
    }

    fn measure_cross_extent(&mut self, node: usize) -> f64 {
        let ElementKind::Group(stack) = self.nodes[node].element.kind() else {
            return 0.0;
        };
        let row = stack.direction() == Some(Direction::Row);
        let reserve = stack.reserve();
        let across = if row { PropKey::H } else { PropKey::W };
        let children: Vec<usize> = self.nodes[node]
            .children
            .clone()
            .into_iter()
            .filter(|child| reserve || self.alive[*child] || self.see_dead)
            .collect();
        let mut extent: Option<f64> = None;
        let mut readers = Vec::new();
        for child in children {
            let element = self.nodes[child].element;
            if element.expr(across).is_some_and(|expr| expr.reads_room()) {
                readers.push(element);
                continue;
            }
            let size = self.size(child);
            let visual = self.visual(child, size);
            let cross = if row { visual.h } else { visual.w };
            extent = Some(extent.map_or(cross, |e| e.max(cross)));
        }
        extent.unwrap_or_else(|| {
            readers
                .iter()
                .filter_map(|element| element.expr(across))
                .map(|expr| match expr.fallback() {
                    Value::Number(n) => n.to_f64(),
                    _ => 0.0,
                })
                .fold(0.0, f64::max)
        })
    }

    /// Lays out the children of a row or a column, recording each one's position.
    fn run_size(&mut self, node: usize, stack: &Group) -> Bounds {
        // Without reservation, only the living take up room.
        let laid_out: Vec<usize> = self.nodes[node]
            .children
            .clone()
            .into_iter()
            .filter(|child| stack.reserve() || self.alive[*child] || self.see_dead)
            .collect();
        let row = stack.direction() == Some(Direction::Row);
        let align = self.group_align(node, stack);
        let group_fraction = if row { align.1 } else { align.0 };
        let main = |b: &Bounds| if row { b.w } else { b.h };
        let cross = |b: &Bounds| if row { b.h } else { b.w };
        let gap = self.gap_of(node, stack);
        let padding = self.padding_of(node, stack);
        let (w, h) = self.group_dims(node, stack);
        let (main_size, cross_size) = if row { (w, h) } else { (h, w) };
        // Across the run: the box's room when sized, else the widest child that does not ask
        // for the room itself. Measured first, so the children that stretch can read it.
        let extent = match cross_size {
            Some(size) => size - 2.0 * padding,
            None => self.cross_extent(node),
        };
        let boxes: Vec<Bounds> = laid_out
            .iter()
            .map(|child| {
                let size = self.size(*child);
                self.visual(*child, size)
            })
            .collect();
        let length: f64 =
            boxes.iter().map(main).sum::<f64>() + gap * boxes.len().saturating_sub(1) as f64;
        // Along it: the whole run moves inside a sized box by the alignment.
        let main_fraction = if row { align.0 } else { align.1 };
        let start =
            padding + main_size.map_or(0.0, |size| (size - 2.0 * padding - length) * main_fraction);
        let mut cursor = start;
        let mut positions = Vec::with_capacity(boxes.len());
        for (visual, child) in boxes.iter().zip(&laid_out) {
            // A child's own alignment overrides the run's across its direction.
            let fraction = match self.nodes[*child].element.placement() {
                Placement::Auto {
                    align: Some((fx, fy)),
                } => if row { fy } else { fx }.to_f64(),
                _ => group_fraction,
            };
            let offset = padding + (extent - cross(visual)) * fraction;
            // Places the child so its visible box, not its origin, lands in the slot.
            positions.push(if row {
                (cursor - visual.x, offset - visual.y)
            } else {
                (offset - visual.x, cursor - visual.y)
            });
            cursor += main(visual) + gap;
        }
        for (child, position) in laid_out.into_iter().zip(positions) {
            self.stack_positions[child] = Some(position);
        }
        let along = main_size.unwrap_or(length + 2.0 * padding);
        let across = cross_size.unwrap_or(extent + 2.0 * padding);
        if row {
            Bounds::new(0.0, 0.0, along, across)
        } else {
            Bounds::new(0.0, 0.0, across, along)
        }
    }

    /// An element's bounds in its parent's coordinates.
    fn in_parent(&mut self, node: usize) -> Bounds {
        let (x, y) = self.local(node);
        let size = self.size(node);
        self.geom(node).placed(x, y, size).apply_bounds(size)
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
            && self.nodes[p].element.kind().lays_out()
        {
            self.size(p);
            return self.stack_positions[node].unwrap_or((0.0, 0.0));
        }
        // What keys or expressions say about the origin's position, per axis.
        let (set_x, set_y) = self.position_override(node);
        let (ox, oy) = if set_x.is_some() || set_y.is_some() || self.has_stored_position(node) {
            self.origin_offset(node)
        } else {
            (0.0, 0.0)
        };
        match self.nodes[node].element.placement() {
            Placement::Absolute { x, y } => (
                set_x.unwrap_or_else(|| x.to_f64()) - ox,
                set_y.unwrap_or_else(|| y.to_f64()) - oy,
            ),
            Placement::Auto { align } => {
                let own = *align;
                let (area, group_align) = match parent {
                    None => {
                        let (w, h) = self.slide_size();
                        (Bounds::new(0.0, 0.0, w, h), (0.5, 0.5))
                    }
                    Some(p) => match self.nodes[p].element.kind() {
                        ElementKind::Group(group) => {
                            let group_align = self.group_align(p, group);
                            (self.content_box(p), group_align)
                        }
                        // A component centers children it was not told to place.
                        ElementKind::Component(_) => (self.size(p), (0.5, 0.5)),
                        _ => {
                            return (set_x.map_or(0.0, |x| x - ox), set_y.map_or(0.0, |y| y - oy));
                        }
                    },
                };
                let (fx, fy) = own.map_or(group_align, |(fx, fy)| (fx.to_f64(), fy.to_f64()));
                let size = self.size(node);
                let visual = self.visual(node, size);
                let x = area.x + fx * (area.w - visual.w) - visual.x;
                let y = area.y + fy * (area.h - visual.h) - visual.y;
                (set_x.map_or(x, |v| v - ox), set_y.map_or(y, |v| v - oy))
            }
        }
    }

    /// The box a free group's automatically placed children align in: its explicitly placed
    /// children, overlaid with room for the widest and tallest automatic one.
    fn content_box(&mut self, node: usize) -> Bounds {
        if let Some(found) = self.content.get(&node) {
            return *found;
        }
        let (w, h, padding) = match self.nodes[node].element.kind() {
            ElementKind::Group(group) => {
                let (w, h) = self.group_dims(node, group);
                (w, h, self.padding_of(node, group))
            }
            _ => (None, None, 0.0),
        };
        // A sized box never looks at its children, so they may be placed relative to it.
        let measured = if w.is_some() && h.is_some() {
            Bounds::default()
        } else {
            self.measure_children(node)
        };
        let value = Bounds::new(
            if w.is_some() { padding } else { measured.x },
            if h.is_some() { padding } else { measured.y },
            w.map_or(measured.w, |w| w - 2.0 * padding),
            h.map_or(measured.h, |h| h - 2.0 * padding),
        );
        self.content.insert(node, value);
        value
    }

    /// The union of a free group's explicitly placed children, overlaid with room for the widest
    /// and tallest automatically placed one at its origin.
    fn measure_children(&mut self, node: usize) -> Bounds {
        let children = self.nodes[node].children.clone();
        let mut area: Option<Bounds> = None;
        let (mut widest, mut tallest, mut any_auto) = (0.0f64, 0.0f64, false);
        for child in children {
            if !self.alive[child] && !self.see_dead {
                continue;
            }
            if matches!(
                self.nodes[child].element.placement(),
                Placement::Auto { .. }
            ) {
                let size = self.size(child);
                let visual = self.visual(child, size);
                widest = widest.max(visual.w);
                tallest = tallest.max(visual.h);
                any_auto = true;
            } else {
                let bounds = self.in_parent(child);
                area = Some(area.map_or(bounds, |a| a.union(bounds)));
            }
        }
        let overlay = Bounds::new(0.0, 0.0, widest, tallest);
        match (area, any_auto) {
            (Some(a), true) => a.union(overlay),
            (Some(a), false) => a,
            (None, _) => overlay,
        }
    }

    /// The first node of a path's current shape, in its own coordinates.
    fn first_node(&self, node: usize) -> (f64, f64) {
        let ElementKind::Path(path) = self.nodes[node].element.kind() else {
            return (0.0, 0.0);
        };
        let shape = self.shapes[node].clone();
        let shape = shape.as_deref().unwrap_or(path.shape());
        let first = &shape.nodes()[0];
        (first.x().to_f64(), first.y().to_f64())
    }

    /// A pinned path or one with heads, resolved in its own coordinates, computed once per
    /// moment (research R-02).
    fn path_geometry(&mut self, node: usize, arrow: &crate::model::Path) -> Arc<ArrowGeometry> {
        if let Some(found) = &self.arrows[node] {
            return found.clone();
        }
        let animated = self.geom(node);
        let (x, y) = self.local(node);
        // The end is found in the parent's coordinates and brought into the arrow's own,
        // which turn about its start.
        let own = animated.placed(x, y, Bounds::default());
        let to_local = own.inverse().unwrap_or(Affine::IDENTITY);
        let body = self.shapes[node].clone();
        let body = body.as_deref().unwrap_or(arrow.shape());
        let point = crate::shape::Node::point;
        let first = point(&body.nodes()[0]);
        let last = point(&body.nodes()[body.nodes().len() - 1]);
        let stroke = self.stroke_of(node, &animated, arrow.stroke());
        let stroke_width = stroke.map_or(0.0, |s| s.width.to_f64());
        let aim_end = match arrow.end() {
            // A free path with heads: its ends are its first and last nodes.
            None => last,
            Some(end) => {
                let (ex, ey) = self.end_point(node, end);
                let local = to_local.apply(ex, ey);
                kurbo::Point::new(local.0, local.1)
            }
        };
        let geometry = Arc::new(crate::path_end::geometry(
            body,
            &EndInput {
                aim: first,
                head: arrow.start_head(),
            },
            &EndInput {
                aim: aim_end,
                head: arrow.end_head(),
            },
            stroke_width,
        ));
        self.arrows[node] = Some(geometry.clone());
        geometry
    }

    /// The stroke an element draws with these values.
    fn stroke_of(
        &self,
        node: usize,
        animated: &Animated,
        stored: Option<&Stroke>,
    ) -> Option<ResolvedStroke> {
        animated.stroke(stored, self.dashes[node].as_deref(), self.settings)
    }

    /// Where a path with an end ends, in its parent's coordinates.
    fn end_point(&mut self, node: usize, stored: &crate::path_end::PathEnd) -> (f64, f64) {
        if let Some(EvalValue::Point(x, y)) = self.expr_value(node, PropKey::End) {
            return (x, y);
        }
        let animated = self.animated[node];
        (
            self.bound_number(node, PropKey::EndX)
                .or(animated.end_x)
                .unwrap_or_else(|| stored.x.to_f64()),
            self.bound_number(node, PropKey::EndY)
                .or(animated.end_y)
                .unwrap_or_else(|| stored.y.to_f64()),
        )
    }

    fn parent_world(&mut self, node: usize) -> Affine {
        match self.nodes[node].parent {
            None => Affine::IDENTITY,
            Some(parent) => self.world(parent),
        }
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
        let animated = self.geom(node);
        let size = if animated.needs_size {
            self.size(node)
        } else {
            Bounds::default()
        };
        let value = above.then_inner(animated.placed(x, y, size));
        self.world[node] = Slot::Done(value);
        self.leave();
        value
    }

    fn resolve_kind(&mut self, node: usize) -> ResolvedKind {
        let mut animated = self.paint(node);
        // Only drawing needs the offset, so it is not part of `paint`: an offset may then
        // follow the element's own width or colors without closing a cycle.
        if let Some(offset) = self.bound_number(node, PropKey::DashOffset) {
            animated.dash_offset = Some(offset);
        }
        match self.nodes[node].element.kind() {
            ElementKind::Rect(rect) => ResolvedKind::Rect {
                fill: animated
                    .fill
                    .or_else(|| rect.fill().map(|c| self.settings.resolve(c))),
                stroke: self.stroke_of(node, &animated, rect.stroke()),
                corner_radius: rect.corner_radius().to_f64(),
            },
            ElementKind::Ellipse(ellipse) => ResolvedKind::Ellipse {
                fill: animated
                    .fill
                    .or_else(|| ellipse.fill().map(|c| self.settings.resolve(c))),
                stroke: self.stroke_of(node, &animated, ellipse.stroke()),
            },
            ElementKind::Text(text) => ResolvedKind::Text {
                text: match self.shown(node).as_deref() {
                    Some(bindings::Shown::Text(shown)) => shown.clone(),
                    _ => text.clone(),
                },
            },
            ElementKind::Code(code) => ResolvedKind::Code {
                code: match self.shown(node).as_deref() {
                    Some(bindings::Shown::Code(shown)) => shown.clone(),
                    _ => code.clone(),
                },
            },
            ElementKind::Math(math) => {
                let metrics = self.math_metrics(node).unwrap_or_default();
                ResolvedKind::Math {
                    math: math.clone(),
                    failed: metrics.error.is_some(),
                    baseline: metrics.baseline,
                }
            }
            ElementKind::Image(image) => ResolvedKind::Image {
                path: image.path().to_string(),
                found: match self.image_found.get(&node) {
                    Some(found) => *found,
                    None => self.image_size(node, image).2.is_none(),
                },
                stretch: image.stretch(),
            },
            ElementKind::Group(_) | ElementKind::Component(_) => ResolvedKind::Group,
            ElementKind::Path(path) => {
                let shape = self.shapes[node].clone();
                let shape = shape.as_deref().unwrap_or(path.shape());
                let fill = animated
                    .fill
                    .or_else(|| path.fill().map(|c| self.settings.resolve(c)))
                    .filter(|_| shape.is_closed());
                let mut stroke = self.stroke_of(node, &animated, path.stroke());
                let pair = |p: kurbo::Point| (p.x, p.y);
                if shape.is_closed() {
                    return ResolvedKind::Path {
                        segments: shape.segments(),
                        closed: true,
                        fill,
                        stroke,
                        heads: Vec::new(),
                        ends: None,
                    };
                }
                if !uses_geometry(path) {
                    let nodes = shape.nodes();
                    let point = |n: &crate::shape::Node| (n.x().to_f64(), n.y().to_f64());
                    let (start, end) = (point(&nodes[0]), point(&nodes[nodes.len() - 1]));
                    return ResolvedKind::Path {
                        segments: shape.segments(),
                        closed: false,
                        fill,
                        stroke,
                        heads: Vec::new(),
                        ends: Some(PathEnds {
                            start,
                            end,
                            chord: (start, end),
                            pinned: false,
                        }),
                    };
                }
                let geometry = self.path_geometry(node, path);
                // The body starts after the start head's inset, but the pattern is measured
                // from the path's first point, so it does not move with the head (R-07).
                if let Some(stroke) = stroke.as_mut().filter(|s| !s.dash.is_empty()) {
                    stroke.dash_offset += geometry.trimmed_start;
                }
                ResolvedKind::Path {
                    segments: geometry.segments.clone(),
                    closed: false,
                    fill,
                    stroke,
                    heads: geometry.heads.clone(),
                    ends: Some(PathEnds {
                        start: pair(geometry.start),
                        end: pair(geometry.end),
                        chord: (pair(geometry.chord.0), pair(geometry.chord.1)),
                        pinned: path.is_pinned(),
                    }),
                }
            }
        }
    }

    fn painted_margin(&mut self, node: usize) -> f64 {
        let animated = self.paint(node);
        let half = |stroke: Option<ResolvedStroke>| stroke.map_or(0.0, |s| s.width.to_f64() / 2.0);
        // A square end of a dash on a curve reaches past the half width at its corners.
        let outline = |stroke: Option<ResolvedStroke>| {
            let reach = match &stroke {
                Some(s) if s.line_cap == LineCap::Square => std::f64::consts::SQRT_2,
                _ => 1.0,
            };
            half(stroke) * reach
        };
        match self.nodes[node].element.kind() {
            ElementKind::Rect(r) => outline(self.stroke_of(node, &animated, r.stroke())),
            ElementKind::Ellipse(e) => outline(self.stroke_of(node, &animated, e.stroke())),
            // Strokes join with miters (limit 4), so a sharp corner or a chevron head's tip reaches
            // up to four half-widths past the curve; the redrawn area must cover it.
            ElementKind::Path(p) => half(self.stroke_of(node, &animated, p.stroke())) * MITER_LIMIT,
            ElementKind::Text(_) | ElementKind::Code(_) => self
                .text_metrics(node)
                .map_or(0.0, |metrics| metrics.max_font_size / 4.0),
            ElementKind::Math(math) => math.style.size.to_f64() / 4.0,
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
        let animated = self.full(node);
        let (own_opacity, scale_x, scale_y, rotation) = (
            animated.opacity,
            animated.scale_x,
            animated.scale_y,
            animated.rotation,
        );
        let (pivot_x, pivot_y) = animated.pivot_for(local_bounds);
        let opacity = inherited_opacity * own_opacity;
        let margin = self.painted_margin(node);
        let kind = self.resolve_kind(node);
        if let Some(metrics) = self.metrics[node].clone() {
            out.text_metrics.insert(*element.id(), metrics);
        }
        let index = out.elements.len();
        out.elements.push(ResolvedElement {
            id: *element.id(),
            parent: parent_index,
            outermost: *outermost,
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
            alive: self.alive[node],
            kind,
        });
        for child in self.nodes[node].children.clone() {
            self.emit(child, Some(index), outermost, opacity, out);
        }
    }
}

/// Where a scene is in the presentation: what `scene.*` and `deck.*` expressions read
/// (feature 022). An explicit input of evaluation, so results depend on nothing hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    /// This scene's position in the document, from 0.
    pub scene_index: usize,
    pub scene_count: usize,
    /// The steps (segments) of all scenes before this one.
    pub steps_before: usize,
    /// The steps of the whole presentation.
    pub deck_steps: usize,
}

impl Place {
    /// A scene taken on its own: the only scene of its presentation.
    pub fn alone(scene: &Scene) -> Place {
        Place {
            scene_index: 0,
            scene_count: 1,
            steps_before: 0,
            deck_steps: scene.segments().len(),
        }
    }
}

/// Resolves `scene` at a moment: a segment's position and milliseconds into it.
/// The result depends on nothing else.
pub fn evaluate<M: Measurer>(
    scene: &Scene,
    settings: &Settings,
    segment: usize,
    t: f64,
    measurer: &M,
) -> ResolvedScene {
    evaluate_with(
        scene,
        settings,
        segment,
        t,
        measurer,
        &NoCalls,
        &Place::alone(scene),
    )
}

/// `evaluate` with the functions expressions may call. Without `calls` (`evaluate`), every
/// external call is a missing function.
pub fn evaluate_with<M: Measurer>(
    scene: &Scene,
    settings: &Settings,
    segment: usize,
    t: f64,
    measurer: &M,
    calls: &dyn Calls,
    place: &Place,
) -> ResolvedScene {
    #[cfg(feature = "test-counters")]
    crate::counters::count_evaluation();
    let moment = Moment {
        segment: segment.min(scene.segments().len() - 1),
        t,
    };
    let materialized = crate::component::materialize_scene(scene, moment.segment, moment.t);
    let scene: &crate::model::Scene = &materialized;
    let mut resolver = Resolver::new(scene, settings, measurer, calls, moment, *place);
    let mut out = ResolvedScene {
        at: (moment.segment, moment.t),
        background: scene.background().map(|c| settings.resolve(c)),
        ..ResolvedScene::default()
    };
    let roots: Vec<usize> = (0..resolver.nodes.len())
        .filter(|n| resolver.nodes[*n].parent.is_none())
        .collect();
    for root in roots {
        let outermost = *resolver.nodes[root].element.id();
        resolver.emit(root, None, &outermost, 1.0, &mut out);
    }
    for node in &resolver.nodes {
        if let Some(name) = node.element.style()
            && settings.style(name).is_none()
            && !crate::style::is_builtin(name)
        {
            resolver.diagnostics.push(Diagnostic::UnknownStyle {
                element: *node.element.id(),
                name: name.to_string(),
            });
        }
    }
    let owners: Vec<Option<usize>> = std::iter::once(None)
        .chain(
            (0..resolver.nodes.len())
                .filter(|n| !resolver.nodes[*n].element.vars().is_empty())
                .map(Some),
        )
        .collect();
    for owner in owners {
        let names: Vec<String> = match owner {
            Some(node) => resolver.nodes[node]
                .element
                .vars()
                .keys()
                .cloned()
                .collect(),
            None => scene.vars().keys().cloned().collect(),
        };
        for name in names {
            if let Some(value) = bindings::to_value(resolver.var_value(owner, &name)) {
                let id = owner.map(|n| *resolver.nodes[n].element.id());
                out.variables.push((id, name, value));
            }
        }
    }
    if !resolver.absent.is_empty() {
        let mut hidden = HashSet::new();
        for &node in &resolver.absent {
            let mut stack = vec![node];
            while let Some(at) = stack.pop() {
                hidden.insert(*resolver.nodes[at].element.id());
                stack.extend(resolver.nodes[at].children.iter().copied());
            }
        }
        for element in &mut out.elements {
            if hidden.contains(&element.id) {
                element.alive = false;
            }
        }
    }
    let mut seen = HashSet::new();
    out.diagnostics = resolver
        .diagnostics
        .into_iter()
        .filter(|d| seen.insert(d.clone()))
        .collect();
    // The first of any repeated id, as a scan would find it.
    let mut index = HashMap::with_capacity(out.elements.len());
    for (i, element) in out.elements.iter().enumerate() {
        index.entry(element.id).or_insert(i);
    }
    out.index = index;
    out.indexed = out.elements.len();
    out
}

/// The problems of the given bound properties and variables when the scene is evaluated at
/// `moment`, with everything evaluated (so a dependency on an element that is not shown is seen
/// too). Used to refuse a binding that cannot work before it is committed (feature 021, R-09).
pub fn check_entries<M: Measurer>(
    scene: &Scene,
    settings: &Settings,
    measurer: &M,
    calls: &dyn Calls,
    place: &Place,
    moment: Moment,
    entries: &[SiteOwner],
) -> Vec<(SiteOwner, Problem)> {
    let moment = Moment {
        segment: moment.segment.min(scene.segments().len() - 1),
        t: moment.t,
    };
    let materialized = crate::component::materialize_scene(scene, moment.segment, moment.t);
    let scene: &crate::model::Scene = &materialized;
    let mut resolver = Resolver::new(scene, settings, measurer, calls, moment, *place);
    resolver.see_dead = true;
    resolver.force_everything();
    entry_problems(&resolver, entries)
}

/// Evaluates just the given bound properties and variables at `moment`, skipping those of
/// elements that are not alive then, as playback would. Returns their problems. Used by baking
/// (feature 021), where `calls` records what the functions answer.
pub fn run_entries<M: Measurer>(
    scene: &Scene,
    settings: &Settings,
    measurer: &M,
    calls: &dyn Calls,
    place: &Place,
    moment: Moment,
    entries: &[SiteOwner],
) -> Vec<(SiteOwner, Problem)> {
    let moment = Moment {
        segment: moment.segment.min(scene.segments().len() - 1),
        t: moment.t,
    };
    let materialized = crate::component::materialize_scene(scene, moment.segment, moment.t);
    let scene: &crate::model::Scene = &materialized;
    let mut resolver = Resolver::new(scene, settings, measurer, calls, moment, *place);
    for entry in entries {
        match entry {
            SiteOwner::Prop(id, key) => {
                if let Some(&node) = resolver.by_id.get(id)
                    && resolver.alive[node]
                {
                    resolver.expr_value(node, *key);
                }
            }
            SiteOwner::Var(None, name) => {
                resolver.var_value(None, name);
            }
            SiteOwner::Var(Some(id), name) => {
                if let Some(&node) = resolver.by_id.get(id)
                    && resolver.alive[node]
                {
                    resolver.var_value(Some(node), name);
                }
            }
        }
    }
    entry_problems(&resolver, entries)
}

fn entry_problems<M: Measurer>(
    resolver: &Resolver<'_, M>,
    entries: &[SiteOwner],
) -> Vec<(SiteOwner, Problem)> {
    let mut found = Vec::new();
    for diagnostic in &resolver.diagnostics {
        let Diagnostic::Expression {
            element,
            property,
            problem,
        } = diagnostic
        else {
            continue;
        };
        if *problem == Problem::Clamped {
            continue;
        }
        let owner = match property.strip_prefix("vars.") {
            Some(name) => SiteOwner::Var(*element, name.to_string()),
            None => {
                let (Some(element), Some(key)) = (element, PropKey::from_name(property)) else {
                    continue;
                };
                SiteOwner::Prop(*element, key)
            }
        };
        if entries.contains(&owner) && !found.contains(&(owner.clone(), problem.clone())) {
            found.push((owner, problem.clone()));
        }
    }
    found
}

/// The expressions or elements that depend on themselves, if the scene has such a cycle,
/// as a list of `element.property` names. Reads every element's size and position and every
/// bound property and variable, so it needs no particular time.
pub(crate) fn find_cycle(scene: &Scene) -> Option<String> {
    let settings = Settings::default();
    let moment = Moment { segment: 0, t: 0.0 };
    let materialized = crate::component::materialize_scene(scene, moment.segment, moment.t);
    let scene: &crate::model::Scene = &materialized;
    let mut resolver = Resolver::new(
        scene,
        &settings,
        &NullMeasurer,
        &NoCalls,
        moment,
        Place::alone(scene),
    );
    resolver.see_dead = true;
    resolver.force_everything();
    resolver.cycle_report()
}

/// How far a mitered join may reach past a stroke's edge, in half stroke widths: the renderer's
/// default miter limit.
const MITER_LIMIT: f64 = 4.0;

/// Whether a path resolves through the head and end machinery: when it is pinned, or open with
/// a head shown (research R-02).
fn uses_geometry(path: &crate::model::Path) -> bool {
    path.is_pinned() || path.shows_heads()
}
