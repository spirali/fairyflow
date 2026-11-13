//! Evaluation: turns a scene into world geometry in painting order.
//!
//! Three memoized values per element form a dependency graph: its `size` (local
//! bounds), its `local` position in the parent, and its `world` transform. A value
//! requested while it is being computed is a real cycle.

use crate::color::Color;
use crate::coord::Coord;
use crate::ids::ElementId;
use crate::model::{
    Anchor, Code, Direction, Element, ElementKind, Group, Length, Part, Placement, Reference,
    Relative, Scene, Settings, Stroke, Text,
};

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
/// How far a relation to a dead element may follow others to another moment.
const MAX_MOMENT_DEPTH: usize = 4;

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
    DeadReference {
        element: ElementId,
        target: ElementId,
    },
    /// A relative size worked out to nothing.
    EmptySize {
        element: ElementId,
    },
}

impl Diagnostic {
    /// The element the problem belongs to, if it belongs to one.
    pub fn element(&self) -> Option<&ElementId> {
        match self {
            Diagnostic::MissingTag { element, .. }
            | Diagnostic::MissingLines { element }
            | Diagnostic::DeadReference { element, .. }
            | Diagnostic::EmptySize { element }
            | Diagnostic::UnknownColor { element, .. }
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
            Diagnostic::DeadReference { element, target } => write!(
                f,
                "{element} refers to {target}, which is not alive here, so it holds the last known position."
            ),
            Diagnostic::EmptySize { element } => write!(
                f,
                "{element} has a relative size that works out to nothing, so it is not shown."
            ),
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
        if let ResolvedKind::Image { path, found: true } = &self.kind {
            let b = &self.local_bounds;
            let (u, v) = ((lx - b.x) / b.w, (ly - b.y) / b.h);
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

/// A moment in a scene.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Moment {
    segment: usize,
    t: f64,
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
        let pivot = transform.pivot().map(|(x, y)| (x.to_f64(), y.to_f64()));
        let turns = !transform.is_unscaled_and_unrotated()
            || [Property::ScaleX, Property::ScaleY, Property::Rotation]
                .iter()
                .any(|p| element.tracks().contains_key(p));
        Animated {
            x: value(Property::X).and_then(|v| v.as_number()),
            y: value(Property::Y).and_then(|v| v.as_number()),
            scale_x: number(Property::ScaleX, transform.scale_x().to_f64()),
            scale_y: number(Property::ScaleY, transform.scale_y().to_f64()),
            rotation: number(Property::Rotation, transform.rotation().to_f64()),
            opacity: number(Property::Opacity, transform.opacity().to_f64()),
            pivot,
            // A pinned path turns about its start, so it never needs its size here.
            needs_size: turns
                && pivot.is_none()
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
        self.pivot.unwrap_or_else(|| size.center())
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

/// A segment, a time's bits, and the scene resolved at that moment.
type OtherMoment<'a, M> = (usize, u64, Resolver<'a, M>);

struct Resolver<'a, M: Measurer> {
    scene: &'a Scene,
    nodes: Vec<Node<'a>>,
    by_id: HashMap<&'a ElementId, usize>,
    settings: &'a Settings,
    measurer: &'a M,
    moment: Moment,
    moment_depth: usize,
    animated: Vec<Animated>,
    /// Each node's sampled `shape` track, when it has one.
    shapes: Vec<Option<Arc<crate::shape::Shape>>>,
    arrows: Vec<Option<Arc<ArrowGeometry>>>,
    alive: Vec<bool>,
    durations: Vec<u32>,
    other_moments: Vec<OtherMoment<'a, M>>,
    size: Vec<Slot<Bounds>>,
    local: Vec<Slot<(f64, f64)>>,
    world: Vec<Slot<Affine>>,
    metrics: Vec<Option<Arc<TextMetrics>>>,
    stack_positions: HashMap<usize, ChildPositions>,
    /// Each free group's content box: what its automatically placed children align in.
    content: HashMap<usize, Bounds>,
    /// The room each group gives children with relative sizes.
    rooms: HashMap<usize, (f64, f64)>,
    diagnostics: Vec<Diagnostic>,
    stack: Vec<usize>,
    cycle: Option<Vec<ElementId>>,
}

impl<'a, M: Measurer> Resolver<'a, M> {
    fn new(
        scene: &'a Scene,
        settings: &'a Settings,
        measurer: &'a M,
        moment: Moment,
        moment_depth: usize,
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
            moment,
            moment_depth,
            animated,
            shapes,
            arrows: vec![None; count],
            alive,
            durations: scene.durations(),
            other_moments: Vec::new(),
            size: (0..count).map(|_| Slot::Empty).collect(),
            local: (0..count).map(|_| Slot::Empty).collect(),
            world: (0..count).map(|_| Slot::Empty).collect(),
            metrics: vec![None; count],
            stack_positions: HashMap::new(),
            content: HashMap::new(),
            rooms: HashMap::new(),
            diagnostics: Vec::new(),
            stack: Vec::new(),
            cycle: None,
        }
    }

    /// The moment nearest to this one at which `node` and its ancestors are alive.
    fn nearest_alive_moment(&self, node: usize) -> Option<Moment> {
        let mut first = 0;
        let mut last = self.scene.segments().len() - 1;
        let mut current = Some(node);
        while let Some(index) = current {
            let (from, to) = self
                .scene
                .lifetime_range(self.nodes[index].element.lifetime());
            first = first.max(from);
            last = last.min(to);
            current = self.nodes[index].parent;
        }
        if first > last {
            return None;
        }
        Some(if self.moment.segment < first {
            Moment {
                segment: first,
                t: 0.0,
            }
        } else {
            Moment {
                segment: last,
                t: f64::from(self.durations[last]),
            }
        })
    }

    /// A target's area and baseline on the slide at another moment.
    fn elsewhere(
        &mut self,
        moment: Moment,
        target: usize,
        part: Option<&Part>,
    ) -> (Bounds, Option<(f64, f64)>) {
        let key = (moment.segment, moment.t.to_bits());
        let position = self
            .other_moments
            .iter()
            .position(|(segment, t, _)| (*segment, *t) == key)
            .unwrap_or_else(|| {
                self.other_moments.push((
                    key.0,
                    key.1,
                    Resolver::new(
                        self.scene,
                        self.settings,
                        self.measurer,
                        moment,
                        self.moment_depth + 1,
                    ),
                ));
                self.other_moments.len() - 1
            });
        let other = &mut self.other_moments[position].2;
        let size = other.size(target);
        let (rect, baseline, _) = other.part_of(target, part, size);
        let world = other.world(target);
        (
            world.apply_bounds(rect),
            baseline.map(|b| world.apply(rect.x, b)),
        )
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
        let element = self.nodes[node].element;
        let (measured, own_font, color) = match element.kind() {
            ElementKind::Text(text) => (
                self.measurer.text(text, self.settings),
                text.font(),
                text.color(),
            ),
            ElementKind::Code(code) => (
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
        let (pw, ph) = if image.w().is_some_and(Length::is_relative)
            || image.h().is_some_and(Length::is_relative)
        {
            self.room(node)
        } else {
            self.slide_size()
        };
        let (w, h) = match (
            image.w().map(|v| v.resolve(pw)),
            image.h().map(|v| v.resolve(ph)),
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
                let padding = group.padding().to_f64();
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
    fn lengths(&mut self, node: usize, w: Length, h: Length) -> (f64, f64) {
        let (pw, ph) = if w.is_relative() || h.is_relative() {
            self.room(node)
        } else {
            (0.0, 0.0)
        };
        let (w, h) = (w.resolve(pw), h.resolve(ph));
        if w <= 0.0 || h <= 0.0 {
            self.diagnostics.push(Diagnostic::EmptySize {
                element: self.nodes[node].element.id().clone(),
            });
            return (w.max(0.0), h.max(0.0));
        }
        (w, h)
    }

    /// Whether an element's width or height is relative to its parent.
    fn is_relative_sized(&self, node: usize) -> bool {
        let both = |w: Option<Length>, h: Option<Length>| {
            w.is_some_and(Length::is_relative) || h.is_some_and(Length::is_relative)
        };
        match self.nodes[node].element.kind() {
            ElementKind::Rect(r) => both(Some(r.w()), Some(r.h())),
            ElementKind::Ellipse(e) => both(Some(e.w()), Some(e.h())),
            ElementKind::Image(image) => both(image.w(), image.h()),
            ElementKind::Group(group) => both(group.w(), group.h()),
            _ => false,
        }
    }

    /// The room relative sizes of `node` are measured against: its parent's content box, or
    /// the slide at the top level.
    fn room(&mut self, node: usize) -> (f64, f64) {
        match self.nodes[node].parent {
            None => self.slide_size(),
            Some(parent) => self.content_room(parent),
        }
    }

    /// The room a group gives children with relative sizes, measured without them (R-05).
    fn content_room(&mut self, node: usize) -> (f64, f64) {
        if let Some(found) = self.rooms.get(&node) {
            return *found;
        }
        let ElementKind::Group(group) = self.nodes[node].element.kind() else {
            return (0.0, 0.0);
        };
        let value = match group.direction() {
            None => {
                let content = self.content_box(node);
                (content.w, content.h)
            }
            Some(direction) => {
                let (w, h) = self.group_dims(node, group);
                let padding = group.padding().to_f64();
                let row = direction == Direction::Row;
                let children = self.nodes[node].children.clone();
                let mut widest = 0.0f64;
                for child in children {
                    if self.is_relative_sized(child) {
                        continue;
                    }
                    let size = self.size(child);
                    let visual = self.animated[child]
                        .placed(0.0, 0.0, size)
                        .apply_bounds(size);
                    widest = widest.max(if row { visual.h } else { visual.w });
                }
                let inner = |size: Option<f64>| size.map(|s| s - 2.0 * padding);
                if row {
                    (inner(w).unwrap_or(0.0), inner(h).unwrap_or(widest))
                } else {
                    (inner(w).unwrap_or(widest), inner(h).unwrap_or(0.0))
                }
            }
        };
        self.rooms.insert(node, value);
        value
    }

    /// A group's fixed width and height in pixels, where it has them.
    fn group_dims(&mut self, node: usize, group: &Group) -> (Option<f64>, Option<f64>) {
        let relative = group.w().is_some_and(Length::is_relative)
            || group.h().is_some_and(Length::is_relative);
        let (pw, ph) = if relative {
            self.room(node)
        } else {
            (0.0, 0.0)
        };
        let animated = self.animated[node];
        (
            animated.w.or_else(|| group.w().map(|w| w.resolve(pw))),
            animated.h.or_else(|| group.h().map(|h| h.resolve(ph))),
        )
    }

    /// A group's alignment fractions at this moment.
    fn group_align(&self, node: usize, group: &Group) -> (f64, f64) {
        let animated = self.animated[node];
        let (fx, fy) = group.align();
        (
            animated.align_x.unwrap_or_else(|| fx.to_f64()),
            animated.align_y.unwrap_or_else(|| fy.to_f64()),
        )
    }

    /// Lays out the children of a row or a column, recording each one's position.
    fn run_size(&mut self, node: usize, stack: &Group) -> Bounds {
        // Without reservation, only the living take up room.
        let laid_out: Vec<usize> = self.nodes[node]
            .children
            .clone()
            .into_iter()
            .filter(|child| {
                stack.reserve() || self.alive[*child] || self.moment_depth > MAX_MOMENT_DEPTH
            })
            .collect();
        let boxes: Vec<Bounds> = laid_out
            .iter()
            .map(|child| {
                let size = self.size(*child);
                self.animated[*child]
                    .placed(0.0, 0.0, size)
                    .apply_bounds(size)
            })
            .collect();
        let row = stack.direction() == Some(Direction::Row);
        let align = self.group_align(node, stack);
        let group_fraction = if row { align.1 } else { align.0 };
        let main = |b: &Bounds| if row { b.w } else { b.h };
        let cross = |b: &Bounds| if row { b.h } else { b.w };
        let gap = stack.gap().to_f64();
        let padding = stack.padding().to_f64();
        let (w, h) = self.group_dims(node, stack);
        let (main_size, cross_size) = if row { (w, h) } else { (h, w) };
        let length: f64 =
            boxes.iter().map(main).sum::<f64>() + gap * boxes.len().saturating_sub(1) as f64;
        // Across the run: the box's room when sized, else the widest child.
        let extent = match cross_size {
            Some(size) => size - 2.0 * padding,
            None => boxes.iter().map(cross).fold(0.0, f64::max),
        };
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
        self.animated[node].placed(x, y, size).apply_bounds(size)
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
        let animated = self.animated[node];
        match self.nodes[node].element.placement() {
            Placement::Absolute { x, y } => (
                animated.x.unwrap_or_else(|| x.to_f64()),
                animated.y.unwrap_or_else(|| y.to_f64()),
            ),
            Placement::Relative(relative) => {
                let Some((tx, ty)) = self.target_point(node, relative) else {
                    let (x, y) = relative.held.unwrap_or_default();
                    return (x.to_f64(), y.to_f64());
                };
                // An open path's start is its first node, so it needs no size.
                let (ox, oy) = if relative.own_anchor == Anchor::Start {
                    self.first_node(node)
                } else {
                    let size = self.size(node);
                    let visual = animated.placed(0.0, 0.0, size).apply_bounds(size);
                    visual.anchor(relative.own_anchor)
                };
                (
                    tx + animated.x.unwrap_or_else(|| relative.dx.to_f64()) - ox,
                    ty + animated.y.unwrap_or_else(|| relative.dy.to_f64()) - oy,
                )
            }
            Placement::Auto { align } => {
                let own = *align;
                let (area, group_align) = match parent {
                    None => {
                        let (w, h) = self.slide_size();
                        (Bounds::new(0.0, 0.0, w, h), (0.5, 0.5))
                    }
                    Some(p) => {
                        let ElementKind::Group(group) = self.nodes[p].element.kind() else {
                            return (animated.x.unwrap_or(0.0), animated.y.unwrap_or(0.0));
                        };
                        let group_align = self.group_align(p, group);
                        (self.content_box(p), group_align)
                    }
                };
                let (fx, fy) = own.map_or(group_align, |(fx, fy)| (fx.to_f64(), fy.to_f64()));
                let size = self.size(node);
                let visual = animated.placed(0.0, 0.0, size).apply_bounds(size);
                let x = area.x + fx * (area.w - visual.w) - visual.x;
                let y = area.y + fy * (area.h - visual.h) - visual.y;
                (animated.x.unwrap_or(x), animated.y.unwrap_or(y))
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
                (w, h, group.padding().to_f64())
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
            if !self.alive[child] && self.moment_depth <= MAX_MOMENT_DEPTH {
                continue;
            }
            // Children sized relative to the group are stretched to what the others measure.
            if self.is_relative_sized(child) {
                continue;
            }
            if matches!(
                self.nodes[child].element.placement(),
                Placement::Auto { .. }
            ) {
                let size = self.size(child);
                let visual = self.animated[child]
                    .placed(0.0, 0.0, size)
                    .apply_bounds(size);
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

    /// The point a relation refers to, in the coordinates of `node`'s parent.
    /// `None` means it refers to a tag that is gone and a position is held for it.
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
        // Nothing may be taken from a dead element's current moment: it is read
        // where it was last alive, so the answer depends only on the document.
        if !self.alive[target]
            && self.moment_depth < MAX_MOMENT_DEPTH
            && let Some(moment) = self.nearest_alive_moment(target)
        {
            self.diagnostics.push(Diagnostic::DeadReference {
                element: self.nodes[node].element.id().clone(),
                target: id.clone(),
            });
            let (rect, baseline) = self.elsewhere(moment, target, part.as_ref());
            let point = match (relative.anchor, baseline) {
                (Anchor::Baseline, Some(point)) => point,
                _ => rect.anchor(relative.anchor),
            };
            return Some(self.world_to_parent(parent, point));
        }
        let size = self.size(target);
        let (rect, baseline, found) = self.part_of(target, part.as_ref(), size);
        if !found && relative.held.is_some() {
            return None;
        }
        let (x, y) = self.local(target);
        let local = self.animated[target].placed(x, y, size);
        let sibling = self.nodes[target].parent == parent;
        let to_space = if sibling {
            local
        } else {
            let above = self.parent_world(target);
            above.then_inner(local)
        };
        let arrow_point = match relative.anchor {
            Anchor::Start | Anchor::End => self.path_ends(target).map(|(start, end)| {
                if relative.anchor == Anchor::Start {
                    start
                } else {
                    end
                }
            }),
            _ => None,
        };
        let point = match (relative.anchor, baseline, arrow_point) {
            (_, _, Some(p)) => to_space.apply(p.x, p.y),
            (Anchor::Baseline, Some(baseline), _) => to_space.apply(rect.x, baseline),
            _ => to_space.apply_bounds(rect).anchor(relative.anchor),
        };
        Some(if sibling {
            point
        } else {
            self.world_to_parent(parent, point)
        })
    }

    /// The outline a center-attached end is clipped at: the target's box (or
    /// ellipse, or tag's box) and the transform from the target's coordinates
    /// to those of `node`'s parent. `None` when the end is not clipped.
    fn target_outline(
        &mut self,
        node: usize,
        relative: &Relative,
    ) -> Option<(Bounds, bool, Affine)> {
        if relative.anchor != Anchor::Center {
            return None;
        }
        let Reference::Element { id, part } = &relative.reference else {
            return None;
        };
        let &target = self.by_id.get(id)?;
        if !self.alive[target] && self.moment_depth < MAX_MOMENT_DEPTH {
            return None;
        }
        let size = self.size(target);
        let (rect, _, found) = self.part_of(target, part.as_ref(), size);
        if !found {
            return None;
        }
        let ellipse =
            part.is_none() && matches!(self.nodes[target].element.kind(), ElementKind::Ellipse(_));
        let (x, y) = self.local(target);
        let local = self.animated[target].placed(x, y, size);
        let parent = self.nodes[node].parent;
        let to_parent = if self.nodes[target].parent == parent {
            local
        } else {
            let above = self.parent_world(target);
            let world = above.then_inner(local);
            match parent {
                None => world,
                Some(p) => {
                    let parent_world = self.world(p);
                    parent_world.inverse()?.then_inner(world)
                }
            }
        };
        Some((rect, ellipse, to_parent))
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

    /// The resolved start and end of an open path, in its own coordinates.
    fn path_ends(&mut self, node: usize) -> Option<(kurbo::Point, kurbo::Point)> {
        let ElementKind::Path(path) = self.nodes[node].element.kind() else {
            return None;
        };
        if path.shape().is_closed() {
            return None;
        }
        if uses_geometry(path) {
            // Through `size`, whose slot notices a cycle of ends before it recurses.
            self.size(node);
            let geometry = self.arrows[node].clone()?;
            return Some((geometry.start, geometry.end));
        }
        let shape = self.shapes[node].clone();
        let shape = shape.as_deref().unwrap_or(path.shape());
        let nodes = shape.nodes();
        let point = |n: &crate::shape::Node| kurbo::Point::new(n.x().to_f64(), n.y().to_f64());
        Some((point(&nodes[0]), point(&nodes[nodes.len() - 1])))
    }

    /// A pinned path or one with heads, resolved in its own coordinates, computed once per
    /// moment (research R-02).
    fn path_geometry(&mut self, node: usize, arrow: &crate::model::Path) -> Arc<ArrowGeometry> {
        if let Some(found) = &self.arrows[node] {
            return found.clone();
        }
        let animated = self.animated[node];
        let element = self.nodes[node].element;
        let (x, y) = self.local(node);
        // Ends are found in the parent's coordinates and brought into the
        // arrow's own, which turn about its start.
        let own = animated.placed(x, y, Bounds::default());
        let to_local = own.inverse().unwrap_or(Affine::IDENTITY);
        let kurbo_affine = |a: Affine| kurbo::Affine::new([a.a, a.b, a.c, a.d, a.e, a.f]);
        let outline_of = |found: Option<(Bounds, bool, Affine)>| {
            found.map(|(rect, ellipse, to_parent)| {
                Outline::of_box(
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    ellipse,
                    kurbo_affine(to_local.then_inner(to_parent)),
                )
            })
        };
        let start_outline = match element.placement() {
            Placement::Relative(relative) => {
                let found = self.target_outline(node, relative);
                outline_of(found)
            }
            Placement::Absolute { .. } | Placement::Auto { .. } => None,
        };
        let body = self.shapes[node].clone();
        let body = body.as_deref().unwrap_or(arrow.shape());
        let point = |n: &crate::shape::Node| kurbo::Point::new(n.x().to_f64(), n.y().to_f64());
        let first = point(&body.nodes()[0]);
        let last = point(&body.nodes()[body.nodes().len() - 1]);
        let Some(end) = arrow.end() else {
            // A free path with heads: its ends are its first and last nodes.
            let stroke = animated.stroke(arrow.stroke(), self.settings);
            let geometry = Arc::new(crate::path_end::geometry(
                body,
                &EndInput {
                    aim: first,
                    outline: None,
                    gap: arrow.start_gap().to_f64(),
                    head: arrow.start_head(),
                },
                &EndInput {
                    aim: last,
                    outline: None,
                    gap: crate::path_end::DEFAULT_GAP.to_f64(),
                    head: arrow.end_head(),
                },
                stroke.map_or(0.0, |s| s.width.to_f64()),
            ));
            self.arrows[node] = Some(geometry.clone());
            return geometry;
        };
        let (end_parent, end_outline) = match &end.placement {
            Placement::Auto { .. } => ((0.0, 0.0), None),
            Placement::Absolute { x: ex, y: ey } => (
                (
                    animated.end_x.unwrap_or_else(|| ex.to_f64()),
                    animated.end_y.unwrap_or_else(|| ey.to_f64()),
                ),
                None,
            ),
            Placement::Relative(relative) => {
                let point = match self.target_point(node, relative) {
                    Some((tx, ty)) => (
                        tx + animated.end_x.unwrap_or_else(|| relative.dx.to_f64()),
                        ty + animated.end_y.unwrap_or_else(|| relative.dy.to_f64()),
                    ),
                    None => {
                        let (hx, hy) = relative.held.unwrap_or_default();
                        (hx.to_f64(), hy.to_f64())
                    }
                };
                let found = self.target_outline(node, relative);
                (point, outline_of(found))
            }
        };
        let end_local = to_local.apply(end_parent.0, end_parent.1);
        let stroke = animated.stroke(arrow.stroke(), self.settings);
        let geometry = Arc::new(crate::path_end::geometry(
            body,
            &EndInput {
                aim: first,
                outline: start_outline,
                gap: arrow.start_gap().to_f64(),
                head: arrow.start_head(),
            },
            &EndInput {
                aim: kurbo::Point::new(end_local.0, end_local.1),
                outline: end_outline,
                gap: end.gap.to_f64(),
                head: arrow.end_head(),
            },
            stroke.map_or(0.0, |s| s.width.to_f64()),
        ));
        self.arrows[node] = Some(geometry.clone());
        geometry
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
        let animated = self.animated[node];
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
        let animated = self.animated[node];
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
            ElementKind::Text(text) => ResolvedKind::Text { text: text.clone() },
            ElementKind::Code(code) => ResolvedKind::Code { code: code.clone() },
            ElementKind::Image(image) => ResolvedKind::Image {
                path: image.path().to_string(),
                found: self.image_size(node, image).2.is_none(),
            },
            ElementKind::Group(_) => ResolvedKind::Group,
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
        let animated = self.animated[node];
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
        let animated = self.animated[node];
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

/// Resolves `scene` at a moment: a segment's position and milliseconds into it.
/// The result depends on nothing else.
pub fn evaluate<M: Measurer>(
    scene: &Scene,
    settings: &Settings,
    segment: usize,
    t: f64,
    measurer: &M,
) -> ResolvedScene {
    let moment = Moment {
        segment: segment.min(scene.segments().len() - 1),
        t,
    };
    let mut resolver = Resolver::new(scene, settings, measurer, moment, 0);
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
    let mut seen = HashSet::new();
    let from_other_moments = resolver
        .other_moments
        .iter()
        .flat_map(|(_, _, other)| other.diagnostics.iter().cloned())
        .collect::<Vec<_>>();
    out.diagnostics = resolver
        .diagnostics
        .into_iter()
        .chain(from_other_moments)
        .filter(|d| seen.insert(d.clone()))
        .collect();
    out
}

/// The elements of a relation cycle, if the scene has one.
pub(crate) fn find_cycle(scene: &Scene) -> Option<Vec<ElementId>> {
    let settings = Settings::default();
    // Beyond the limit, a dead element counts as alive, so every dependency is seen.
    let moment = Moment { segment: 0, t: 0.0 };
    let mut resolver = Resolver::new(
        scene,
        &settings,
        &NullMeasurer,
        moment,
        MAX_MOMENT_DEPTH + 1,
    );
    for node in 0..resolver.nodes.len() {
        resolver.world(node);
        resolver.size(node);
        if resolver.cycle.is_some() {
            break;
        }
    }
    resolver.cycle
}

/// How far a mitered join may reach past a stroke's edge, in half stroke widths: the renderer's
/// default miter limit.
const MITER_LIMIT: f64 = 4.0;

/// Whether a path resolves through the head and end machinery: when it is pinned, or open with
/// a head shown (research R-02).
fn uses_geometry(path: &crate::model::Path) -> bool {
    path.is_pinned() || path.shows_heads()
}
