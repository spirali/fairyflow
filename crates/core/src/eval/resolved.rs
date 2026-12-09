//! Resolved.

use super::*;

/// A fill as every output draws it (feature 033): normalized once here, so the backends only
/// translate it.
#[derive(Debug, Clone, PartialEq)]
pub enum ResolvedFill {
    Solid(Color),
    Linear {
        /// Degrees in `[0, 360)`, CSS convention.
        angle: f64,
        /// Positions from 0 to 1, non-decreasing; at least two stops.
        stops: Vec<(f64, Color)>,
        /// The box the gradient line spans, `(x, y, w, h)` in the element's own coordinates.
        bounds: (f64, f64, f64, f64),
    },
}

impl ResolvedFill {
    /// The solid color, or the first stop's.
    pub fn first_color(&self) -> Color {
        match self {
            ResolvedFill::Solid(color) => *color,
            ResolvedFill::Linear { stops, .. } => stops[0].1,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ResolvedKind {
    Rect {
        fill: Option<ResolvedFill>,
        stroke: Option<ResolvedStroke>,
        corner_radius: f64,
    },
    Ellipse {
        fill: Option<ResolvedFill>,
        stroke: Option<ResolvedStroke>,
    },
    Text {
        text: Text,
    },
    Code {
        code: Code,
    },
    Math {
        /// With the color and size it is drawn in.
        math: Math,
        /// The formula does not typeset, so a placeholder stands for it.
        failed: bool,
        /// From the top of the element's box down to the formula's main baseline.
        baseline: f64,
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
        fill: Option<ResolvedFill>,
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

    /// The stroke a rectangle, ellipse or path is drawn with.
    pub fn stroke(&self) -> Option<&ResolvedStroke> {
        match self {
            ResolvedKind::Rect { stroke, .. }
            | ResolvedKind::Ellipse { stroke, .. }
            | ResolvedKind::Path { stroke, .. } => stroke.as_ref(),
            _ => None,
        }
    }
}

/// The part of an element's own coordinate space that is drawn. A side that is `None` is not
/// cut.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ClipWindow {
    pub left: Option<f64>,
    pub top: Option<f64>,
    pub right: Option<f64>,
    pub bottom: Option<f64>,
}

impl ClipWindow {
    /// Whether the bounded sides cross, so nothing is inside.
    pub fn is_empty(&self) -> bool {
        let crossed = |low: Option<f64>, high: Option<f64>| matches!((low, high), (Some(l), Some(h)) if l >= h);
        crossed(self.left, self.right) || crossed(self.top, self.bottom)
    }

    /// Whether a point in the element's own coordinates is inside.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        !self.is_empty()
            && self.left.is_none_or(|l| x >= l)
            && self.right.is_none_or(|r| x <= r)
            && self.top.is_none_or(|t| y >= t)
            && self.bottom.is_none_or(|b| y <= b)
    }
}

/// A zoom group's or the slide's camera: the content point drawn at the box centre, and how
/// much the content is magnified (feature 036).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroupCamera {
    pub zoom: f64,
    pub focus: (f64, f64),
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
    /// The part of the element that is drawn, in its own coordinates; `None` when not clipped.
    pub clip: Option<ClipWindow>,
    /// The slide-axis box around the clipped part, empty when nothing shows; `None` when not
    /// clipped. `bounds` stays the whole element.
    pub visible: Option<Bounds>,
    /// False outside the element's lifetime. It is still placed, but not drawn.
    pub alive: bool,
    pub kind: ResolvedKind,
    /// For a zoom group, maps its content frame (where its children are placed) into its own
    /// box frame; `None` for everything else and in a flat evaluation (feature 036).
    pub content: Option<Affine>,
    /// The camera the renderer applies to a zoom group's children: `Some` exactly when
    /// `content` is.
    pub camera: Option<GroupCamera>,
    /// A zoom group's camera as played, also in a flat evaluation: only for the camera frame.
    pub played_camera: Option<GroupCamera>,
}

/// The camera frame of the editor's flat view (feature 036): the part of the content a zoom
/// group's box, or the slide, shows, drawn on the unzoomed content.
#[derive(Debug, Clone, PartialEq)]
pub struct CameraFrame {
    /// Clockwise from the top left, on the slide.
    pub corners: [(f64, f64); 4],
    /// The zoom handle, just inside the bottom right corner.
    pub handle: (f64, f64),
    /// `2.8×`, or `◆ f 24 · 2.8×` when the camera has a key at the playhead.
    pub label: String,
}

/// A zoom as the frame's label shows it: one decimal, without a trailing `.0`.
fn zoom_label(zoom: f64) -> String {
    let rounded = (zoom * 10.0).round() / 10.0;
    if rounded.fract() == 0.0 {
        format!("{rounded:.0}×")
    } else {
        format!("{rounded:.1}×")
    }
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
    /// Where each element is in `elements`, so looking one up doesn't scan (feature 024).
    pub(super) index: HashMap<ElementId, usize>,
    /// How many elements there were when `index` was built.
    pub(super) indexed: usize,
    /// The slide camera: maps slide content coordinates to drawn ones. Identity at rest and in
    /// a flat evaluation (feature 036).
    pub camera: Affine,
    /// The slide camera the renderer applies; `None` at rest and in a flat evaluation.
    pub slide_camera: Option<GroupCamera>,
    /// The slide camera as played, also in a flat evaluation: only for the camera frame.
    pub played_slide_camera: Option<GroupCamera>,
    /// The slide's width and height in pixels.
    pub slide_size: (f64, f64),
}

pub(super) fn point_to_segment(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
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

    pub(super) fn hit<M: Measurer + ?Sized>(&self, x: f64, y: f64, measurer: &M) -> bool {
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
            let width = stroke.as_ref().map_or(0.0, |s| s.width.to_f64());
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
pub(super) fn head_contains(
    head: &crate::path_end::HeadShape,
    p: kurbo::Point,
    reach: f64,
) -> bool {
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
    pub(super) fn hit_element<M: Measurer + ?Sized>(
        &self,
        x: f64,
        y: f64,
        measurer: &M,
    ) -> Option<&ResolvedElement> {
        self.elements.iter().rev().find(|e| {
            e.alive && !e.kind.is_container() && self.in_clips(e, x, y) && e.hit(x, y, measurer)
        })
    }

    /// Whether a slide point is inside the clip window of `element` and of each ancestor.
    /// What a clip cuts away takes no clicks.
    fn in_clips(&self, element: &ResolvedElement, x: f64, y: f64) -> bool {
        let mut at = Some(element);
        while let Some(current) = at {
            if let Some(window) = &current.clip {
                let inside = current
                    .transform
                    .inverse()
                    .map(|inverse| inverse.apply(x, y))
                    .is_some_and(|(lx, ly)| window.contains(lx, ly));
                if !inside {
                    return false;
                }
            }
            at = current.parent.map(|p| &self.elements[p]);
        }
        true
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
        // The index is built when the scene is evaluated; a list changed since then is scanned.
        if self.indexed == self.elements.len() && !self.index.is_empty() {
            self.index.get(id).map(|&i| &self.elements[i])
        } else {
            self.elements.iter().find(|e| &e.id == id)
        }
    }

    pub fn bounds_of(&self, id: &ElementId) -> Option<Bounds> {
        self.get(id).map(|e| e.bounds)
    }

    /// The transform from the frame an element is placed in (its parent's content, or the
    /// slide's content for a top-level element) to the drawn slide.
    pub fn parent_transform(&self, element: &ResolvedElement) -> Affine {
        element.parent.map_or(self.camera, |p| {
            let parent = &self.elements[p];
            parent
                .transform
                .then_inner(parent.content.unwrap_or(Affine::IDENTITY))
        })
    }

    /// The frame of a zoom group's camera (`Some(id)`) or of the slide camera (`None`), for the
    /// flat view: the box seen through the camera, mapped back onto the unzoomed content. It
    /// reads the camera as played, since `camera` is `None` in a flat evaluation. `keyed` says
    /// the camera has a key at the playhead, and `handle_inset` is the distance of the handle
    /// from the corner, in slide pixels.
    pub fn camera_frame(
        &self,
        owner: Option<&ElementId>,
        keyed: bool,
        handle_inset: f64,
    ) -> Option<CameraFrame> {
        let (camera, box_, world) = match owner {
            Some(id) => {
                let element = self.get(id)?;
                (
                    element.played_camera?,
                    element.local_bounds,
                    element.transform,
                )
            }
            None => (
                self.played_slide_camera?,
                Bounds::new(0.0, 0.0, self.slide_size.0, self.slide_size.1),
                Affine::IDENTITY,
            ),
        };
        let (cx, cy) = box_.center();
        let corner = |x: f64, y: f64| {
            let content = (
                camera.focus.0 + (x - cx) / camera.zoom,
                camera.focus.1 + (y - cy) / camera.zoom,
            );
            world.apply(content.0, content.1)
        };
        let corners = [
            corner(box_.x, box_.y),
            corner(box_.x + box_.w, box_.y),
            corner(box_.x + box_.w, box_.y + box_.h),
            corner(box_.x, box_.y + box_.h),
        ];
        // Inside the bottom right corner, along the frame's own edges.
        let unit = |from: (f64, f64), to: (f64, f64)| {
            let (dx, dy) = (to.0 - from.0, to.1 - from.1);
            let length = dx.hypot(dy);
            if length == 0.0 {
                (0.0, 0.0)
            } else {
                (dx / length, dy / length)
            }
        };
        let along_bottom = unit(corners[2], corners[3]);
        let along_right = unit(corners[2], corners[1]);
        let handle = (
            corners[2].0 + handle_inset * (along_bottom.0 + along_right.0),
            corners[2].1 + handle_inset * (along_bottom.1 + along_right.1),
        );
        let label = if keyed {
            let frame = (self.at.1 * crate::timeline::FRAMES_PER_SECOND / 1000.0).round() as i64;
            format!("◆ f {frame} · {}", zoom_label(camera.zoom))
        } else {
            zoom_label(camera.zoom)
        };
        Some(CameraFrame {
            corners,
            handle,
            label,
        })
    }

    /// A drawn slide point in slide content coordinates: the inverse of the slide camera.
    pub fn to_content(&self, x: f64, y: f64) -> (f64, f64) {
        self.camera
            .inverse()
            .map_or((x, y), |inverse| inverse.apply(x, y))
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

    pub(super) fn changed_rects(&self, previous: &ResolvedScene) -> Vec<Bounds> {
        let paints = |e: &&ResolvedElement| !e.kind.is_container();
        let mut rects = Vec::new();
        for element in self.elements.iter().filter(paints) {
            match previous.get(&element.id) {
                // A clip on the element or on a group above cuts what shows, so it counts
                // as appearance; the whole painted box is redrawn.
                Some(old) if clips_of(previous, old) != clips_of(self, element) => {
                    if old.alive {
                        rects.push(old.painted);
                    }
                    if element.alive {
                        rects.push(element.painted);
                    }
                }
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
            if old.alive && self.get(&old.id).is_none() {
                rects.push(old.painted);
            }
        }
        // Elements in a different relative order paint differently where they
        // overlap, so include all of them.
        let order = |scene: &ResolvedScene, other: &ResolvedScene| -> Vec<ElementId> {
            scene
                .elements
                .iter()
                .filter(paints)
                .filter(|e| other.get(&e.id).is_some())
                .map(|e| e.id)
                .collect()
        };
        if order(self, previous) != order(previous, self) {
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
pub(super) fn changed_segments(
    old: &ResolvedElement,
    new: &ResolvedElement,
) -> Option<Vec<Bounds>> {
    let (old_segments, new_segments, reach) = match (&old.kind, &new.kind) {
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
            // A dash pattern shifts along every segment after one that changes length.
            && sa.as_ref().is_none_or(|s| s.dash.is_empty())
            && ha.is_empty()
            && hb.is_empty()
            && !ea.is_some_and(|e| e.pinned)
            && !eb.is_some_and(|e| e.pinned) =>
        {
            // A square end reaches past the half width at its corners.
            let reach = sa.as_ref().map_or(0.0, |s| {
                let square = s.line_cap == crate::model::LineCap::Square;
                let corner = if square {
                    std::f64::consts::SQRT_2
                } else {
                    1.0
                };
                s.width.to_f64() / 2.0 * corner
            });
            (a, b, reach)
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
    let margin = reach + 1.0;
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

pub(super) fn area(b: &Bounds) -> f64 {
    b.w * b.h
}

/// Joins rectangles while that costs little, until at most `MAX_CHANGED_RECTS` remain.
pub(super) fn merge_rects(mut rects: Vec<Bounds>) -> Vec<Bounds> {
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

/// The clip windows of an element and of the groups above it, nearest first.
fn clips_of(scene: &ResolvedScene, element: &ResolvedElement) -> Vec<Option<ClipWindow>> {
    let mut clips = vec![element.clip];
    let mut at = element.parent;
    while let Some(index) = at {
        let parent = &scene.elements[index];
        clips.push(parent.clip);
        at = parent.parent;
    }
    clips
}

/// Parent indices may shift while the picture stays the same.
pub(super) fn same_appearance(a: &ResolvedElement, b: &ResolvedElement) -> bool {
    a.alive == b.alive
        && a.transform == b.transform
        && a.local_bounds == b.local_bounds
        && a.opacity == b.opacity
        && a.kind == b.kind
}

pub(super) fn part_rect(metrics: &TextMetrics, part: &Part) -> Option<(Bounds, Option<f64>)> {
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
