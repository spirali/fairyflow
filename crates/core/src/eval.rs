//! Evaluation: turns a scene into world geometry in painting order.
//!
//! Three memoized values per element form a dependency graph: its `size` (local
//! bounds), its `local` position in the parent, and its `world` transform. A value
//! requested while it is being computed is a real cycle.

use crate::color::Color;
use crate::coord::Coord;
use crate::expr::{EvalValue, Problem};
use crate::ids::ElementId;
use crate::model::{
    Anchor, Code, Direction, Element, ElementKind, Group, Part, Placement, Scene, Settings, Stroke,
    Text,
};
use crate::track::{PropKey, Value};

/// A stroke with its color resolved, as the renderer draws it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedStroke {
    pub color: Color,
    pub width: Coord,
}
use crate::path_end::{ArrowGeometry, EndInput, Outline};
use crate::track::{Property, SegmentOrder, sample};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

mod bindings;
mod calls;
pub use bindings::{
    evaluate_binding, evaluate_binding_with, evaluate_variable, evaluate_variable_with,
};
pub use calls::{CallSite, Calls, ChildInfo, Moment, NoCalls, Reader, SiteOwner};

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

    pub fn center(self) -> (f64, f64) {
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
            // Only open paths have these, and validation keeps them off boxes.
            Anchor::Start | Anchor::End => (cx, cy),
            Anchor::TopLeft => (self.x, self.y),
            Anchor::TopRight => (right, self.y),
            Anchor::BottomLeft => (self.x, bottom),
            Anchor::BottomRight => (right, bottom),
            Anchor::Fraction(fx, fy) => {
                (self.x + self.w * fx.to_f64(), self.y + self.h * fy.to_f64())
            }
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
    /// `element` is the element whose own font is missing; `None` for a font named by a markup
    /// span, or when the element is not known.
    MissingFont {
        element: Option<ElementId>,
        font: String,
    },
    /// A color name the project does not define (feature 015).
    UnknownColor {
        element: ElementId,
        name: String,
    },
    UnknownLanguage(String),
    UnknownTheme(String),
    MissingImage {
        path: String,
        reason: String,
    },
    MissingTag {
        element: ElementId,
        tag: String,
    },
    MissingLines {
        element: ElementId,
    },
    /// A size worked out to nothing.
    EmptySize {
        element: ElementId,
    },
    /// An expression could not be evaluated, so its fallback was used. `property` is the
    /// property's name, `vars.name` for a variable, or `text` for a substitution.
    Expression {
        element: Option<ElementId>,
        property: String,
        problem: Problem,
    },
}

impl Diagnostic {
    /// The element the problem belongs to, if it belongs to one.
    pub fn element(&self) -> Option<&ElementId> {
        match self {
            Diagnostic::MissingTag { element, .. }
            | Diagnostic::MissingLines { element }
            | Diagnostic::EmptySize { element }
            | Diagnostic::UnknownColor { element, .. }
            | Diagnostic::Expression {
                element: Some(element),
                ..
            }
            | Diagnostic::MissingFont {
                element: Some(element),
                ..
            } => Some(element),
            _ => None,
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Diagnostic::MissingFont { font, .. } => {
                write!(f, "The font \"{font}\" was not found.")
            }
            Diagnostic::UnknownColor { name, .. } => {
                write!(f, "The color \"{name}\" is not a project color.")
            }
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
            Diagnostic::EmptySize { element } => write!(
                f,
                "{element} has a size that works out to nothing, so it is not shown."
            ),
            Diagnostic::Expression {
                element: Some(element),
                property,
                problem,
            } => write!(f, "{element}.{property}: {problem}"),
            Diagnostic::Expression {
                element: None,
                property,
                problem,
            } => write!(f, "{property}: {problem}"),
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

/// Where an image is drawn inside a box at the origin: `(x, y, w, h)`. Unless `stretch`, the
/// image is as large as fits and centered. Must match the `keep_aspect` placement in
/// `render_image` (ff2-raster).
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
    fn image_size(&self, _path: &str) -> Result<(f64, f64), String> {
        Ok((1.0, 1.0))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ResolvedKind {
    Rect {
        fill: Option<Color>,
        stroke: Option<ResolvedStroke>,
        corner_radius: f64,
    },
    Ellipse {
        fill: Option<Color>,
        stroke: Option<ResolvedStroke>,
    },
    Text {
        text: Text,
    },
    Code {
        code: Code,
    },
    Image {
        path: String,
        found: bool,
        stretch: bool,
    },
    Group,
    Path {
        /// The curve in the element's own coordinates: for a pinned path or one with heads,
        /// after mapping and trimming for clipped ends and heads.
        segments: Vec<kurbo::CubicBez>,
        closed: bool,
        fill: Option<Color>,
        stroke: Option<ResolvedStroke>,
        heads: Vec<crate::path_end::HeadShape>,
        /// The resolved ends of an open path; `None` when closed.
        ends: Option<PathEnds>,
    },
}

/// The ends of an open path as resolved, in the element's coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PathEnds {
    /// The start and end points after clipping and gaps, before heads.
    pub start: (f64, f64),
    pub end: (f64, f64),
    /// The aim points the body is mapped between (research R-02).
    pub chord: ((f64, f64), (f64, f64)),
    /// Whether the body is mapped between its ends (a pinned path).
    pub pinned: bool,
}

impl ResolvedKind {
    pub fn is_container(&self) -> bool {
        matches!(self, ResolvedKind::Group)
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
    /// False outside the element's lifetime. It is still placed, but not drawn.
    pub alive: bool,
    pub kind: ResolvedKind,
}

/// A scene with everything resolved, in painting order (later on top).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ResolvedScene {
    pub elements: Vec<ResolvedElement>,
    pub diagnostics: Vec<Diagnostic>,
    /// The segment position and milliseconds this was evaluated at.
    pub at: (usize, f64),
    /// Tags and line boxes on the slide are computed from these.
    pub text_metrics: HashMap<ElementId, Arc<TextMetrics>>,
    /// The scene's own background, or `None` for the project's.
    pub background: Option<Color>,
    /// Every variable's value at this moment, by owner (`None` for the slide) and name.
    pub variables: Vec<(Option<ElementId>, String, crate::Value)>,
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
    /// The position `x` and `y` report: a pinned path's origin, which is its start, otherwise
    /// the top left. Lines and arrows have always reported their start.
    pub fn slide_position(&self) -> (f64, f64) {
        match &self.kind {
            ResolvedKind::Path {
                ends: Some(ends), ..
            } if ends.pinned || ends.chord.0 == (0.0, 0.0) => self.transform.apply(0.0, 0.0),
            _ => (self.bounds.x, self.bounds.y),
        }
    }

    fn hit<M: Measurer + ?Sized>(&self, x: f64, y: f64, measurer: &M) -> bool {
        let Some((lx, ly)) = self.transform.inverse().map(|i| i.apply(x, y)) else {
            return false;
        };
        let local = kurbo::Point::new(lx, ly);
        if let ResolvedKind::Path {
            segments,
            closed,
            fill,
            stroke,
            heads,
            ..
        } = &self.kind
        {
            let width = stroke.map_or(0.0, |s| s.width.to_f64());
            let reach = LINE_HIT_DISTANCE.max(width / 2.0);
            if *closed && fill.is_some() && crate::shape::winding_of(segments, local) != 0 {
                return true;
            }
            let near_body =
                crate::shape::nearest_on(segments, local).is_some_and(|n| n.distance <= reach);
            return near_body || heads.iter().any(|h| head_contains(h, local, reach));
        }
        if !self.local_bounds.contains(lx, ly) {
            return false;
        }
        // Clicks pass through the transparent parts of an image (FR-010a).
        if let ResolvedKind::Image {
            path,
            found: true,
            stretch,
        } = &self.kind
        {
            let b = &self.local_bounds;
            let (dx, dy, dw, dh) = match measurer.image_size(path) {
                Ok((nw, nh)) => fit_rect(b.w, b.h, nw, nh, *stretch),
                Err(_) => (0.0, 0.0, b.w, b.h),
            };
            let (px, py) = (lx - b.x, ly - b.y);
            // The bands around a fitted image belong to the element.
            if px < dx || py < dy || px > dx + dw || py > dy + dh {
                return true;
            }
            let (u, v) = ((px - dx) / dw, (py - dy) / dh);
            return measurer.image_opaque_at(path, u, v).unwrap_or(true);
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

/// Whether a point is on a head, or within `reach` of an open one.
fn head_contains(head: &crate::path_end::HeadShape, p: kurbo::Point, reach: f64) -> bool {
    use crate::path_end::HeadShape;
    let outline = |points: &[(f64, f64)]| -> Vec<kurbo::Point> {
        points
            .iter()
            .map(|(x, y)| kurbo::Point::new(*x, *y))
            .collect()
    };
    match head {
        HeadShape::Polygon { points, .. } => Outline {
            polygon: outline(points),
        }
        .contains(p),
        HeadShape::Polyline { points } => outline(points)
            .windows(2)
            .any(|w| point_to_segment((p.x, p.y), (w[0].x, w[0].y), (w[1].x, w[1].y)) <= reach),
        HeadShape::Circle { center, radius } => (p.x - center.0).hypot(p.y - center.1) <= *radius,
    }
}

impl ResolvedScene {
    fn hit_element<M: Measurer + ?Sized>(
        &self,
        x: f64,
        y: f64,
        measurer: &M,
    ) -> Option<&ResolvedElement> {
        self.elements
            .iter()
            .rev()
            .find(|e| e.alive && !e.kind.is_container() && e.hit(x, y, measurer))
    }

    /// The top-level element shown at a point, which is what a click selects.
    /// The measurer says which image pixels are painted.
    pub fn hit_test<M: Measurer + ?Sized>(
        &self,
        x: f64,
        y: f64,
        measurer: &M,
    ) -> Option<&ElementId> {
        self.hit_element(x, y, measurer).map(|e| &e.outermost)
    }

    /// The innermost element at a point, which is what a double-click reaches.
    pub fn hit_leaf<M: Measurer + ?Sized>(
        &self,
        x: f64,
        y: f64,
        measurer: &M,
    ) -> Option<&ElementId> {
        self.hit_element(x, y, measurer).map(|e| &e.id)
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
        self.changed_rects(previous)
            .into_iter()
            .reduce(Bounds::union)
    }

    /// The logical rectangles that differ from `previous`, at most `MAX_CHANGED_RECTS`.
    pub fn changed_areas(&self, previous: &ResolvedScene) -> Vec<Bounds> {
        merge_rects(self.changed_rects(previous))
    }

    fn changed_rects(&self, previous: &ResolvedScene) -> Vec<Bounds> {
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
        let mut rects = Vec::new();
        for element in self.elements.iter().filter(paints) {
            match before.get(&element.id).map(|i| &previous.elements[*i]) {
                Some(old) if same_appearance(old, element) => {}
                Some(old) if let Some(parts) = changed_segments(old, element) => {
                    rects.extend(parts)
                }
                Some(old) => {
                    if old.alive {
                        rects.push(old.painted);
                    }
                    if element.alive {
                        rects.push(element.painted);
                    }
                }
                None => {
                    if element.alive {
                        rects.push(element.painted);
                    }
                }
            }
        }
        for old in previous.elements.iter().filter(paints) {
            if old.alive && !now.contains_key(&old.id) {
                rects.push(old.painted);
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
            rects.extend(
                self.elements
                    .iter()
                    .chain(&previous.elements)
                    .filter(paints)
                    .filter(|e| e.alive)
                    .map(|e| e.painted),
            );
        }
        rects
    }
}

/// When only some segments of a path or arrow body changed, and nothing else
/// about it, the boxes of those segments before and after, on the slide. The
/// area between an old and a new segment lies inside their boxes, so this also
/// covers a closed path's fill (SC-003: a node drag on a long path stays cheap).
fn changed_segments(old: &ResolvedElement, new: &ResolvedElement) -> Option<Vec<Bounds>> {
    let (old_segments, new_segments, stroke) = match (&old.kind, &new.kind) {
        (
            ResolvedKind::Path {
                segments: a,
                closed: ca,
                fill: fa,
                stroke: sa,
                heads: ha,
                ends: ea,
            },
            ResolvedKind::Path {
                segments: b,
                closed: cb,
                fill: fb,
                stroke: sb,
                heads: hb,
                ends: eb,
            },
        ) if ca == cb
            && fa == fb
            && sa == sb
            && ha.is_empty()
            && hb.is_empty()
            && !ea.is_some_and(|e| e.pinned)
            && !eb.is_some_and(|e| e.pinned) =>
        {
            (a, b, sa.map_or(0.0, |s| s.width.to_f64()))
        }
        // Paths with heads or pinned ends move their heads with the body's ends, so they are
        // redrawn whole.
        _ => return None,
    };
    // The world transform covers position, scale, rotation and pivot.
    let unchanged =
        old.transform == new.transform && old.opacity == new.opacity && old.alive == new.alive;
    if !unchanged || old_segments.len() != new_segments.len() {
        return None;
    }
    let margin = stroke / 2.0 + 1.0;
    let mut parts = Vec::new();
    for (a, b) in old_segments.iter().zip(new_segments) {
        if a == b {
            continue;
        }
        for segment in [a, b] {
            let r = kurbo::ParamCurveExtrema::bounding_box(segment);
            let local = Bounds::new(r.x0, r.y0, r.width(), r.height()).expanded(margin);
            if old.alive {
                parts.push(new.transform.apply_bounds(local));
            }
        }
    }
    Some(parts)
}

fn area(b: &Bounds) -> f64 {
    b.w * b.h
}

/// Joins rectangles while that costs little, until at most `MAX_CHANGED_RECTS` remain.
fn merge_rects(mut rects: Vec<Bounds>) -> Vec<Bounds> {
    if rects.len() > MAX_RECTS_BEFORE_JOINING {
        return rects
            .into_iter()
            .reduce(Bounds::union)
            .into_iter()
            .collect();
    }
    loop {
        let mut best: Option<(usize, usize, f64)> = None;
        for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                let wasted = area(&rects[i].union(rects[j])) - area(&rects[i]) - area(&rects[j]);
                if best.is_none_or(|(_, _, w)| wasted < w) {
                    best = Some((i, j, wasted));
                }
            }
        }
        let Some((i, j, wasted)) = best else {
            return rects;
        };
        if wasted > 0.0 && rects.len() <= MAX_CHANGED_RECTS {
            return rects;
        }
        let joined = rects[i].union(rects[j]);
        rects.remove(j);
        rects[i] = joined;
    }
}

/// Parent indices may shift while the picture stays the same.
fn same_appearance(a: &ResolvedElement, b: &ResolvedElement) -> bool {
    a.alive == b.alive
        && a.transform == b.transform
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
            element
                .track(property)
                .and_then(|track| sample(track, order, moment.segment, moment.t, &settings.colors))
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
            needs_size: turns
                && !bound_pivot
                && !matches!(element.kind(), ElementKind::Path(path) if path.is_pinned()),
            end_x: value(Property::EndX).and_then(|v| v.as_number()),
            end_y: value(Property::EndY).and_then(|v| v.as_number()),
            fill: color(Property::Fill),
            stroke_color: color(Property::StrokeColor),
            stroke_width: value(Property::StrokeWidth).and_then(|v| v.as_number()),
            w: value(Property::W).and_then(|v| v.as_number()),
            h: value(Property::H).and_then(|v| v.as_number()),
            align_x: value(Property::AlignX).and_then(|v| v.as_number()),
            align_y: value(Property::AlignY).and_then(|v| v.as_number()),
        }
    }

    fn stroke(&self, stored: Option<&Stroke>, settings: &Settings) -> Option<ResolvedStroke> {
        let width = self.stroke_width.and_then(|w| Coord::from_f64(w).ok());
        match stored {
            Some(stroke) => Some(ResolvedStroke {
                color: self
                    .stroke_color
                    .unwrap_or_else(|| settings.resolve(&stroke.color)),
                width: width.filter(|w| *w > Coord::ZERO).unwrap_or(stroke.width),
            }),
            None => Some(ResolvedStroke {
                color: self.stroke_color?,
                width: width.filter(|w| *w > Coord::ZERO)?,
            }),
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

/// Each laid-out child of a stack, and its position in the stack.
type ChildPositions = Vec<(usize, (f64, f64))>;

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
    var_values: HashMap<(Option<usize>, String), Slot<EvalValue>>,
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
    arrows: Vec<Option<Arc<ArrowGeometry>>>,
    alive: Vec<bool>,
    size: Vec<Slot<Bounds>>,
    /// A row's or column's extent across, measured without the children that read its room.
    cross_extent: Vec<Slot<f64>>,
    local: Vec<Slot<(f64, f64)>>,
    world: Vec<Slot<Affine>>,
    metrics: Vec<Option<Arc<TextMetrics>>>,
    stack_positions: HashMap<usize, ChildPositions>,
    /// Each free group's content box: what its automatically placed children align in.
    content: HashMap<usize, Bounds>,
    diagnostics: Vec<Diagnostic>,
    stack: Vec<usize>,
    cycle: Option<Vec<ElementId>>,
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
        let shapes = nodes
            .iter()
            .map(|n| {
                n.element
                    .track(Property::Shape)
                    .and_then(|track| {
                        sample(track, &order, moment.segment, moment.t, &settings.colors)
                    })
                    .and_then(|v| v.as_shape().cloned())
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
            arrows: vec![None; count],
            alive,
            size: (0..count).map(|_| Slot::Empty).collect(),
            cross_extent: (0..count).map(|_| Slot::Empty).collect(),
            local: (0..count).map(|_| Slot::Empty).collect(),
            world: (0..count).map(|_| Slot::Empty).collect(),
            metrics: vec![None; count],
            stack_positions: HashMap::new(),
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
                } if font == own_font => Diagnostic::MissingFont {
                    element: Some(element.id().clone()),
                    font: font.clone(),
                },
                other => other.clone(),
            }));
        if let Some(name) = color.name()
            && !self.settings.defines(color)
        {
            self.diagnostics.push(Diagnostic::UnknownColor {
                element: element.id().clone(),
                name: name.to_string(),
            });
        }
        self.metrics[node] = Some(measured.clone());
        Some(measured)
    }

    fn image_size(
        &mut self,
        node: usize,
        image: &crate::model::Image,
    ) -> (f64, f64, Option<String>) {
        let native = self.measurer.image_size(image.path());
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
                element: self.nodes[node].element.id().clone(),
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
        let positions: Vec<(usize, (f64, f64))> = laid_out.into_iter().zip(positions).collect();
        self.stack_positions.insert(node, positions);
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
            return self
                .stack_positions
                .get(&p)
                .and_then(|l| l.iter().find(|(child, _)| *child == node))
                .map_or((0.0, 0.0), |(_, position)| *position);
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
        let point = |n: &crate::shape::Node| kurbo::Point::new(n.x().to_f64(), n.y().to_f64());
        let first = point(&body.nodes()[0]);
        let last = point(&body.nodes()[body.nodes().len() - 1]);
        let stroke = animated.stroke(arrow.stroke(), self.settings);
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
        let animated = self.paint(node);
        match self.nodes[node].element.kind() {
            ElementKind::Rect(rect) => ResolvedKind::Rect {
                fill: animated
                    .fill
                    .or_else(|| rect.fill().map(|c| self.settings.resolve(c))),
                stroke: animated.stroke(rect.stroke(), self.settings),
                corner_radius: rect.corner_radius().to_f64(),
            },
            ElementKind::Ellipse(ellipse) => ResolvedKind::Ellipse {
                fill: animated
                    .fill
                    .or_else(|| ellipse.fill().map(|c| self.settings.resolve(c))),
                stroke: animated.stroke(ellipse.stroke(), self.settings),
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
            ElementKind::Image(image) => ResolvedKind::Image {
                path: image.path().to_string(),
                found: self.image_size(node, image).2.is_none(),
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
                let stroke = animated.stroke(path.stroke(), self.settings);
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
        let settings = self.settings;
        let half = |stroke: Option<ResolvedStroke>| stroke.map_or(0.0, |s| s.width.to_f64() / 2.0);
        match self.nodes[node].element.kind() {
            ElementKind::Rect(r) => half(animated.stroke(r.stroke(), settings)),
            ElementKind::Ellipse(e) => half(animated.stroke(e.stroke(), settings)),
            // Strokes join with miters (limit 4), so a sharp corner or a chevron head's tip reaches
            // up to four half-widths past the curve; the redrawn area must cover it.
            ElementKind::Path(p) => half(animated.stroke(p.stroke(), settings)) * MITER_LIMIT,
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
    let moment = Moment {
        segment: segment.min(scene.segments().len() - 1),
        t,
    };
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
        let outermost = resolver.nodes[root].element.id().clone();
        resolver.emit(root, None, &outermost, 1.0, &mut out);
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
                let id = owner.map(|n| resolver.nodes[n].element.id().clone());
                out.variables.push((id, name, value));
            }
        }
    }
    let mut seen = HashSet::new();
    out.diagnostics = resolver
        .diagnostics
        .into_iter()
        .filter(|d| seen.insert(d.clone()))
        .collect();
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
            Some(name) => SiteOwner::Var(element.clone(), name.to_string()),
            None => {
                let (Some(element), Some(key)) = (
                    element,
                    PropKey::ALL.into_iter().find(|k| k.name() == property),
                ) else {
                    continue;
                };
                SiteOwner::Prop(element.clone(), key)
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
