//! Copies of elements, for duplicate, copy and paste (feature 016).
//!
//! [`snapshot`] captures selected subtrees together with what is needed to place them in another
//! scene. [`instantiate`] turns a [`Clip`] into ready elements with fresh IDs, remapped relations,
//! mapped segments and a [`CopyReport`] of what had to change. The callers insert the elements
//! with `Op::InsertElement`, so there is no new op. Pure data work, no I/O, so it stays
//! WASM-compatible.

use crate::coord::Coord;
use crate::eval::{ResolvedKind, ResolvedScene};
use crate::ids::{ElementId, SceneId, SegmentId};
use crate::model::{Element, ElementKind, Placement, Reference, Relative, Scene};
use crate::op::OpError;
use crate::track::Property;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt;

/// Which relation of an element a value belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationSlot {
    /// The element's own placement.
    Placement,
    /// A pinned path's end.
    PathEnd,
}

/// Where relations currently resolve to, supplied by whoever has an evaluated scene. Points are
/// in the coordinates of the element's parent, as `Placement::Absolute` takes them.
pub trait ResolvedPositions {
    /// The `Absolute` placement that would keep the element where it is now.
    fn placement_point(&self, id: &ElementId) -> Option<(f64, f64)>;
    /// The `Absolute` end that would keep a pinned path's end where it is now.
    fn end_point(&self, id: &ElementId) -> Option<(f64, f64)>;
    /// Where the origin of the element's parent is on the slide; `(0, 0)` at the top level.
    fn parent_origin(&self, id: &ElementId) -> (f64, f64);
}

impl ResolvedPositions for ResolvedScene {
    fn placement_point(&self, id: &ElementId) -> Option<(f64, f64)> {
        self.get(id).map(|e| (e.local.x, e.local.y))
    }

    fn end_point(&self, id: &ElementId) -> Option<(f64, f64)> {
        let element = self.get(id)?;
        let ResolvedKind::Path {
            ends: Some(ends), ..
        } = &element.kind
        else {
            return None;
        };
        let slide = element.transform.apply(ends.end.0, ends.end.1);
        Some(
            self.parent_transform(element)
                .inverse()
                .map_or(slide, |inverse| inverse.apply(slide.0, slide.1)),
        )
    }

    fn parent_origin(&self, id: &ElementId) -> (f64, f64) {
        self.get(id)
            .map_or((0.0, 0.0), |e| self.parent_transform(e).apply(0.0, 0.0))
    }
}

/// The point a relation resolved to when the snapshot was made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FixedPoint {
    pub element: ElementId,
    pub slot: RelationSlot,
    pub point: (Coord, Coord),
}

/// One copied subtree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClipRoot {
    /// The subtree as it was, with its original IDs.
    pub element: Element,
    /// Where the root's placement resolved to, in its parent's coordinates.
    pub position: (Coord, Coord),
    /// Where the root's parent has its origin on the slide.
    pub origin: (f64, f64),
    /// The root's parent in the source scene; `None` at the top level.
    pub parent: Option<ElementId>,
    /// Whether that parent is a row or column.
    pub parent_lays_out: bool,
    /// Relations in the subtree whose target is outside the clip.
    pub fixed: Vec<FixedPoint>,
}

/// A snapshot of copied elements. Immutable once made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub source_scene: SceneId,
    pub roots: Vec<ClipRoot>,
    /// The source scene's segments in order, to map by index.
    pub segments: Vec<SegmentId>,
    /// Whether any element in the subtrees is a Krita drawing.
    pub has_drawings: bool,
}

/// What to do with the `.kra` file of a copied drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawingsChoice {
    /// The copy gets its own file; the caller makes it.
    Copy,
    /// The copy uses the original's file.
    Share,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CopyOptions {
    pub target_scene: SceneId,
    /// The group the copies go into; `None` is the top level.
    pub parent: Option<ElementId>,
    /// Where that parent has its origin on the slide.
    pub parent_origin: (f64, f64),
    pub drawings: DrawingsChoice,
    /// Whether copies keep their names where free. A duplicate in the source scene passes false.
    pub keep_names: bool,
    /// Each copy lands in its source's own parent, and `parent` and `parent_origin` are ignored.
    /// Only meaningful when the target is the source scene; it is how duplicate works.
    pub in_place: bool,
}

impl CopyOptions {
    pub fn new(target_scene: SceneId) -> CopyOptions {
        CopyOptions {
            target_scene,
            parent: None,
            parent_origin: (0.0, 0.0),
            drawings: DrawingsChoice::Copy,
            keep_names: true,
            in_place: false,
        }
    }
}

/// What was changed to make a copy fit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CopyReport {
    pub relations_fixed: u32,
    pub names_dropped: Vec<String>,
    pub keys_dropped: u32,
    pub position_tracks_dropped: u32,
}

impl CopyReport {
    pub fn is_empty(&self) -> bool {
        *self == CopyReport::default()
    }
}

impl fmt::Display for CopyReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = Vec::new();
        let plural = |n: u32, one: &str, many: &str| {
            if n == 1 {
                one.to_string()
            } else {
                many.to_string()
            }
        };
        if self.relations_fixed > 0 {
            parts.push(format!(
                "{} {} fixed in place",
                self.relations_fixed,
                plural(self.relations_fixed, "relation", "relations")
            ));
        }
        match self.names_dropped.as_slice() {
            [] => {}
            [name] => parts.push(format!("name \"{name}\" dropped (taken)")),
            names => parts.push(format!(
                "names {} dropped (taken)",
                names
                    .iter()
                    .map(|n| format!("\"{n}\""))
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
        if self.keys_dropped > 0 {
            parts.push(format!(
                "{} {} dropped (scene has fewer segments)",
                self.keys_dropped,
                plural(self.keys_dropped, "key", "keys")
            ));
        }
        if self.position_tracks_dropped > 0 {
            parts.push(format!(
                "{} position {} dropped (the row or column places it)",
                self.position_tracks_dropped,
                plural(self.position_tracks_dropped, "track", "tracks")
            ));
        }
        f.write_str(&parts.join("; "))
    }
}

/// Copies ready to insert.
#[derive(Debug, Clone, PartialEq)]
pub struct Instantiated {
    /// One element per clip root, in order, with fresh IDs.
    pub roots: Vec<Element>,
    /// Source ID to copy ID, for every copied element.
    pub id_map: HashMap<ElementId, ElementId>,
    /// With [`DrawingsChoice::Copy`]: the `.kra` path of each copied drawing, one entry per
    /// drawing in tree order (roots in order, parents before children). The caller copies the
    /// files and passes the new paths to [`rewrite_drawing_paths`] in the same order.
    pub drawing_paths: Vec<String>,
    pub report: CopyReport,
}

fn coord(value: f64) -> Coord {
    Coord::from_f64(value).unwrap_or(Coord::ZERO)
}

fn shifted((x, y): (Coord, Coord), (dx, dy): (f64, f64)) -> (Coord, Coord) {
    (coord(x.to_f64() + dx), coord(y.to_f64() + dy))
}

fn is_drawing(element: &Element) -> bool {
    matches!(
        element.kind(),
        ElementKind::Image(image) if image.path().to_ascii_lowercase().ends_with(".kra")
    )
}

fn walk_mut(element: &mut Element, visit: &mut impl FnMut(&mut Element)) {
    visit(element);
    for child in &mut element.children {
        walk_mut(child, visit);
    }
}

/// The relations of an element with their slots.
fn relations_of(element: &Element) -> Vec<(RelationSlot, &Relative)> {
    let mut found = Vec::new();
    if let Placement::Relative(relative) = &element.placement {
        found.push((RelationSlot::Placement, relative));
    }
    if let ElementKind::Path(path) = &element.kind
        && let Some(end) = &path.end
        && let Placement::Relative(relative) = &end.placement
    {
        found.push((RelationSlot::PathEnd, relative));
    }
    found
}

fn relation_mut(element: &mut Element, slot: RelationSlot) -> Option<&mut Placement> {
    match slot {
        RelationSlot::Placement => Some(&mut element.placement),
        RelationSlot::PathEnd => match &mut element.kind {
            ElementKind::Path(path) => path.end.as_mut().map(|end| &mut end.placement),
            _ => None,
        },
    }
}

/// Captures `roots` of `scene`. Roots inside another root are dropped, and the rest are kept in
/// tree order.
pub fn snapshot(
    scene: &Scene,
    roots: &[ElementId],
    resolved: &impl ResolvedPositions,
) -> Result<Clip, OpError> {
    if roots.is_empty() {
        return Err(OpError::NothingToCopy);
    }
    for id in roots {
        if scene.element(id).is_none() {
            return Err(OpError::UnknownElement(id.to_string()));
        }
    }
    let wanted: HashSet<&ElementId> = roots.iter().collect();
    let mut kept_ids: Vec<ElementId> = Vec::new();
    scene.walk(&mut |element| {
        if wanted.contains(element.id())
            && !roots
                .iter()
                .any(|other| other != element.id() && scene.is_within(element.id(), other))
        {
            kept_ids.push(element.id().clone());
        }
    });
    let kept: Vec<&Element> = kept_ids.iter().filter_map(|id| scene.element(id)).collect();

    let mut inside = HashSet::new();
    for root in &kept {
        root.walk(&mut |e| {
            inside.insert(e.id().clone());
        });
    }

    let mut clip_roots = Vec::new();
    let mut has_drawings = false;
    for root in kept {
        let mut fixed = Vec::new();
        root.walk(&mut |e| {
            has_drawings |= is_drawing(e);
            for (slot, relative) in relations_of(e) {
                let Reference::Element { id, .. } = &relative.reference else {
                    continue;
                };
                if inside.contains(id) {
                    continue;
                }
                let point = match slot {
                    RelationSlot::Placement => resolved.placement_point(e.id()),
                    RelationSlot::PathEnd => resolved.end_point(e.id()),
                };
                if let Some((x, y)) = point {
                    fixed.push(FixedPoint {
                        element: e.id().clone(),
                        slot,
                        point: (coord(x), coord(y)),
                    });
                }
            }
        });
        let (parent, _) = scene
            .locate(root.id())
            .ok_or_else(|| OpError::UnknownElement(root.id().to_string()))?;
        let (x, y) = resolved.placement_point(root.id()).unwrap_or((0.0, 0.0));
        clip_roots.push(ClipRoot {
            element: root.clone(),
            position: (coord(x), coord(y)),
            origin: resolved.parent_origin(root.id()),
            parent: parent.map(|p| p.id().clone()),
            parent_lays_out: parent.is_some_and(|p| p.kind().lays_out()),
            fixed,
        });
    }
    Ok(Clip {
        source_scene: scene.id().clone(),
        roots: clip_roots,
        segments: scene.segments().iter().map(|s| s.id().clone()).collect(),
        has_drawings,
    })
}

/// Makes copies of the clip for insertion into `target`. `allocator` hands out a fresh ID for a
/// prefix each time it is called, and must never give the same ID twice.
pub fn instantiate(
    clip: &Clip,
    target: &Scene,
    allocator: &mut impl FnMut(&str) -> Result<ElementId, OpError>,
    options: &CopyOptions,
) -> Result<Instantiated, OpError> {
    if clip.roots.is_empty() {
        return Err(OpError::NothingToCopy);
    }
    let same_scene = clip.source_scene == options.target_scene;
    let in_place = options.in_place && same_scene;
    // Where each root lands: its parent, whether that lays out, and the elements a copy there
    // must not be related to. A child cannot be placed relative to a container without a fixed
    // size, so a relation to the parent or one of its ancestors, or to anything that depends on
    // them, is fixed in place instead of kept.
    struct Landing {
        parent: Option<ElementId>,
        origin: (f64, f64),
        stack: bool,
        tainted: HashSet<ElementId>,
    }
    let mut landings: HashMap<Option<ElementId>, Landing> = HashMap::new();
    let landing_parent = |clip_root: &ClipRoot| -> Option<ElementId> {
        if in_place {
            clip_root.parent.clone()
        } else {
            options.parent.clone()
        }
    };
    for clip_root in &clip.roots {
        let parent = landing_parent(clip_root);
        landings.entry(parent.clone()).or_insert_with(|| {
            let stack = parent
                .as_ref()
                .and_then(|p| target.element(p))
                .is_some_and(|e| e.kind().lays_out());
            let mut blocked: HashSet<ElementId> = HashSet::new();
            let mut cursor = parent.clone();
            while let Some(current) = cursor {
                if let Some(element) = target.element(&current)
                    && let ElementKind::Group(group) = element.kind()
                    && (group.w.is_none() || group.h.is_none())
                {
                    blocked.insert(current.clone());
                }
                cursor = target
                    .locate(&current)
                    .and_then(|(up, _)| up.map(|p| p.id().clone()));
            }
            Landing {
                origin: if in_place {
                    clip_root.origin
                } else {
                    options.parent_origin
                },
                stack,
                tainted: depends_on(target, &blocked),
                parent: parent.clone(),
            }
        });
    }
    let mut report = CopyReport::default();
    let mut id_map: HashMap<ElementId, ElementId> = HashMap::new();
    let mut origin_of: HashMap<ElementId, ElementId> = HashMap::new();
    let mut used_names: HashSet<String> = HashSet::new();
    let mut roots: Vec<Element> = Vec::new();

    // IDs and names.
    for clip_root in &clip.roots {
        let mut copy = clip_root.element.clone();
        let mut failure = None;
        walk_mut(&mut copy, &mut |e| {
            if failure.is_some() {
                return;
            }
            let fresh = match allocator(e.id.prefix()) {
                Ok(fresh) => fresh,
                Err(error) => {
                    failure = Some(error);
                    return;
                }
            };
            id_map.insert(e.id.clone(), fresh.clone());
            origin_of.insert(fresh.clone(), e.id.clone());
            e.id = fresh;
            if let Some(name) = e.name.take() {
                if !options.keep_names {
                    return;
                }
                if target.name_taken(&name, None) || !used_names.insert(name.clone()) {
                    report.names_dropped.push(name);
                } else {
                    e.name = Some(name);
                }
            }
        });
        if let Some(error) = failure {
            return Err(error);
        }
        roots.push(copy);
    }

    for (root, clip_root) in roots.iter_mut().zip(&clip.roots) {
        let landing = &landings[&landing_parent(clip_root)];
        let delta = (
            clip_root.origin.0 - landing.origin.0,
            clip_root.origin.1 - landing.origin.1,
        );
        place_root(
            root,
            clip_root,
            delta,
            landing.stack,
            same_scene && clip_root.parent == landing.parent && !clip_root.parent_lays_out,
            &mut report,
        );
        fix_relations(
            root,
            clip_root,
            delta,
            same_scene,
            target,
            &landing.tainted,
            &id_map,
            &origin_of,
            &mut report,
        );
        if !same_scene {
            map_segments(root, clip, target, &mut report);
        }
    }

    let mut drawing_paths = Vec::new();
    if options.drawings == DrawingsChoice::Copy {
        for root in &mut roots {
            walk_mut(root, &mut |e| {
                if is_drawing(e)
                    && let ElementKind::Image(image) = &e.kind
                {
                    drawing_paths.push(image.path.clone());
                }
            });
        }
    }
    Ok(Instantiated {
        roots,
        id_map,
        drawing_paths,
        report,
    })
}

/// The elements of `scene` that depend on one of `containers`: through relations, and through
/// groups, which are sized by their children. A copy placed inside a container cannot be related to
/// any of them without making a cycle.
fn depends_on(scene: &Scene, containers: &HashSet<ElementId>) -> HashSet<ElementId> {
    if containers.is_empty() {
        return HashSet::new();
    }
    let mut edges: HashMap<ElementId, Vec<ElementId>> = HashMap::new();
    scene.walk(&mut |e| {
        let out = edges.entry(e.id().clone()).or_default();
        out.extend(e.children().iter().map(|c| c.id().clone()));
        for relative in e.relations() {
            if let Some(target) = relative.reference.element_id() {
                out.push(target.clone());
            }
        }
    });
    let mut found = HashSet::new();
    for start in edges.keys() {
        let mut seen = HashSet::new();
        let mut stack = vec![start.clone()];
        while let Some(current) = stack.pop() {
            if !seen.insert(current.clone()) {
                continue;
            }
            if containers.contains(&current) {
                found.insert(start.clone());
                break;
            }
            stack.extend(edges.get(&current).into_iter().flatten().cloned());
        }
    }
    found
}

/// Replaces the `.kra` paths of the drawings in `roots`, in the order [`Instantiated::drawing_paths`]
/// lists them.
pub fn rewrite_drawing_paths(roots: &mut [Element], new_paths: &[String]) {
    let mut next = new_paths.iter();
    for root in roots {
        walk_mut(root, &mut |e| {
            if is_drawing(e)
                && let ElementKind::Image(image) = &mut e.kind
                && let Some(path) = next.next()
            {
                image.path = path.clone();
            }
        });
    }
}

/// Gives a root a placement that suits where it lands (data-model rule 4).
fn place_root(
    root: &mut Element,
    clip_root: &ClipRoot,
    delta: (f64, f64),
    target_stack: bool,
    keep_auto: bool,
    report: &mut CopyReport,
) {
    let position = shifted(clip_root.position, delta);
    let pinned = matches!(&root.kind, ElementKind::Path(p) if p.is_pinned());
    if target_stack {
        for property in [Property::X, Property::Y] {
            if root.tracks.remove(&property).is_some() {
                report.position_tracks_dropped += 1;
            }
        }
        root.placement = if pinned {
            match &root.placement {
                Placement::Absolute { x, y } => {
                    let (x, y) = shifted((*x, *y), delta);
                    Placement::Absolute { x, y }
                }
                _ => Placement::at(position.0, position.1),
            }
        } else {
            match &root.placement {
                Placement::Auto { align } => Placement::Auto { align: *align },
                _ => Placement::Auto { align: None },
            }
        };
    } else {
        match &root.placement {
            Placement::Auto { .. } if !keep_auto => {
                root.placement = Placement::at(position.0, position.1);
            }
            Placement::Absolute { x, y } if delta != (0.0, 0.0) => {
                let (x, y) = shifted((*x, *y), delta);
                root.placement = Placement::Absolute { x, y };
            }
            _ => {}
        }
    }
    // A pinned path's fixed end moves with the root's parent.
    if delta != (0.0, 0.0)
        && let ElementKind::Path(path) = &mut root.kind
        && let Some(end) = &mut path.end
        && let Placement::Absolute { x, y } = &end.placement
    {
        let (x, y) = shifted((*x, *y), delta);
        end.placement = Placement::Absolute { x, y };
    }
}

#[allow(clippy::too_many_arguments)]
fn fix_relations(
    root: &mut Element,
    clip_root: &ClipRoot,
    delta: (f64, f64),
    same_scene: bool,
    target: &Scene,
    tainted: &HashSet<ElementId>,
    id_map: &HashMap<ElementId, ElementId>,
    origin_of: &HashMap<ElementId, ElementId>,
    report: &mut CopyReport,
) {
    let root_id = root.id.clone();
    walk_mut(root, &mut |e| {
        let slots: Vec<RelationSlot> = relations_of(e).into_iter().map(|(s, _)| s).collect();
        for slot in slots {
            let Some(placement) = relation_mut(e, slot) else {
                continue;
            };
            let Placement::Relative(relative) = placement else {
                continue;
            };
            let Reference::Element { id, .. } = &mut relative.reference else {
                continue;
            };
            if let Some(fresh) = id_map.get(id) {
                *id = fresh.clone();
                continue;
            }
            if same_scene && target.element(id).is_some() && !tainted.contains(id) {
                continue;
            }
            let source = origin_of.get(&e.id).cloned();
            let point = source.and_then(|source| {
                clip_root
                    .fixed
                    .iter()
                    .find(|f| f.element == source && f.slot == slot)
                    .map(|f| f.point)
            });
            let mut point = point.unwrap_or((Coord::ZERO, Coord::ZERO));
            // The point is in the coordinates of the source parent; a root's parent changes.
            if e.id == root_id {
                point = shifted(point, delta);
            }
            if let Some(placement) = relation_mut(e, slot) {
                *placement = Placement::at(point.0, point.1);
            }
            report.relations_fixed += 1;
        }
    });
}

/// Maps lifetimes and keys onto the segments of another scene by index (research R-05).
fn map_segments(root: &mut Element, clip: &Clip, target: &Scene, report: &mut CopyReport) {
    let count = target.segments().len();
    let last = count.saturating_sub(1);
    let index_in_source = |id: &SegmentId| clip.segments.iter().position(|s| s == id);
    let target_id = |index: usize| target.segments()[index.min(last)].id().clone();
    walk_mut(root, &mut |e| {
        for id in [&mut e.lifetime.from, &mut e.lifetime.to]
            .into_iter()
            .flatten()
        {
            *id = target_id(index_in_source(id).unwrap_or(usize::MAX));
        }
        for track in e.tracks.values_mut() {
            let before = track.len();
            track.retain_mut(|key| match index_in_source(&key.seg) {
                Some(index) if index < count => {
                    key.seg = target_id(index);
                    true
                }
                _ => false,
            });
            report.keys_dropped += (before - track.len()) as u32;
        }
        e.tracks.retain(|_, track| !track.is_empty());
    });
}
