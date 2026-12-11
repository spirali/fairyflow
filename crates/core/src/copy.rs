//! Copies of elements, for duplicate, copy and paste (feature 016).
//!
//! [`snapshot`] captures selected subtrees together with what is needed to place them in another
//! scene. [`instantiate`] turns a [`Clip`] into ready elements with fresh IDs, names that fit
//! their new siblings, mapped segments and a [`CopyReport`] of what had to change. The callers insert the elements
//! with `Op::InsertElement`, so there is no new op. Pure data work, no I/O, so it stays
//! WASM-compatible.

use crate::coord::Coord;
use crate::eval::ResolvedScene;
use crate::ids::{ElementId, SceneId, SegmentId};
use crate::model::{Element, ElementKind, Placement, Scene, VarValue};
use crate::op::OpError;
use crate::track::{PropKey, Property};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt;

/// Where elements currently are, supplied by whoever has an evaluated scene. Points are in the
/// coordinates of the element's parent, as `Placement::Absolute` takes them.
pub trait ResolvedPositions {
    /// The `Absolute` placement that would keep the element where it is now.
    fn placement_point(&self, id: &ElementId) -> Option<(f64, f64)>;
    /// Where the origin of the element's parent is on the slide; `(0, 0)` at the top level.
    fn parent_origin(&self, id: &ElementId) -> (f64, f64);
}

impl ResolvedPositions for ResolvedScene {
    fn placement_point(&self, id: &ElementId) -> Option<(f64, f64)> {
        self.get(id).map(|e| (e.local.x, e.local.y))
    }

    fn parent_origin(&self, id: &ElementId) -> (f64, f64) {
        self.get(id)
            .map_or((0.0, 0.0), |e| self.parent_transform(e).apply(0.0, 0.0))
    }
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
    /// Chosen names that were taken among their new siblings, with the name each became.
    pub names_changed: Vec<(String, String)>,
    pub keys_dropped: u32,
    pub position_tracks_dropped: u32,
    /// Position expressions dropped because the row or column places the copy.
    pub position_bindings_dropped: u32,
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
        match self.names_changed.as_slice() {
            [] => {}
            [(from, to)] => parts.push(format!("name \"{from}\" became \"{to}\" (taken)")),
            names => parts.push(format!(
                "names {} changed (taken)",
                names
                    .iter()
                    .map(|(from, to)| format!("\"{from}\" to \"{to}\""))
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
        if self.position_bindings_dropped > 0 {
            parts.push(format!(
                "{} position {} dropped (the row or column places it)",
                self.position_bindings_dropped,
                plural(self.position_bindings_dropped, "binding", "bindings")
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

fn walk_mut(element: &mut Element, visit: &mut impl FnMut(&mut Element)) {
    visit(element);
    for child in &mut element.children {
        walk_mut(child, visit);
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
            kept_ids.push(*element.id());
        }
    });
    let kept: Vec<&Element> = kept_ids.iter().filter_map(|id| scene.element(id)).collect();

    let mut clip_roots = Vec::new();
    let mut has_drawings = false;
    for root in kept {
        root.walk(&mut |e| has_drawings |= e.is_drawing());
        let (parent, _) = scene
            .locate(root.id())
            .ok_or_else(|| OpError::UnknownElement(root.id().to_string()))?;
        let (x, y) = resolved.placement_point(root.id()).unwrap_or((0.0, 0.0));
        clip_roots.push(ClipRoot {
            element: root.clone(),
            position: (coord(x), coord(y)),
            origin: resolved.parent_origin(root.id()),
            parent: parent.map(|p| *p.id()),
            parent_lays_out: parent.is_some_and(|p| p.kind().lays_out()),
        });
    }
    Ok(Clip {
        source_scene: scene.id().clone(),
        roots: clip_roots,
        segments: scene.segments().iter().map(|s| *s.id()).collect(),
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
    // Where each root lands: its parent, and whether that lays out.
    struct Landing {
        parent: Option<ElementId>,
        origin: (f64, f64),
        stack: bool,
    }
    let mut landings: HashMap<Option<ElementId>, Landing> = HashMap::new();
    let landing_parent = |clip_root: &ClipRoot| -> Option<ElementId> {
        if in_place {
            clip_root.parent
        } else {
            options.parent
        }
    };
    for clip_root in &clip.roots {
        let parent = landing_parent(clip_root);
        landings.entry(parent).or_insert_with(|| Landing {
            origin: if in_place {
                clip_root.origin
            } else {
                options.parent_origin
            },
            stack: parent
                .as_ref()
                .and_then(|p| target.element(p))
                .is_some_and(|e| e.kind().lays_out()),
            parent,
        });
    }
    let mut report = CopyReport::default();
    let mut id_map: HashMap<ElementId, ElementId> = HashMap::new();
    let mut used_names: HashMap<Option<ElementId>, HashSet<String>> = HashMap::new();
    let mut roots: Vec<Element> = Vec::new();

    // IDs and names.
    for clip_root in &clip.roots {
        let mut copy = clip_root.element.clone();
        let mut failure = None;
        // A chosen name is kept where it is free. An element nobody named stays unnamed.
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
            id_map.insert(e.id, fresh);
            e.id = fresh;
        });
        if let Some(error) = failure {
            return Err(error);
        }
        // Children an animated component has only at some moments get fresh IDs too, one per
        // name path across all its stored outputs (R-17).
        walk_mut(&mut copy, &mut |e| {
            if failure.is_some() {
                return;
            }
            if let ElementKind::Component(component) = &mut e.kind
                && let Some(bake) = &mut component.bake
            {
                bake.map_children(&mut |child| {
                    walk_mut(child, &mut |inner| {
                        if failure.is_some() {
                            return;
                        }
                        let fresh = match id_map.get(&inner.id) {
                            Some(fresh) => *fresh,
                            None => match allocator(inner.id.prefix()) {
                                Ok(fresh) => {
                                    id_map.insert(inner.id, fresh);
                                    fresh
                                }
                                Err(error) => {
                                    failure = Some(error);
                                    return;
                                }
                            },
                        };
                        inner.id = fresh;
                    });
                });
            }
        });
        if let Some(error) = failure {
            return Err(error);
        }
        let parent = landing_parent(clip_root);
        let taken = used_names.entry(parent).or_default();
        if let Some(wanted) = copy.name.clone() {
            let mut name = wanted.clone();
            let mut n = 2;
            while taken.contains(&name) || target.name_taken(parent.as_ref(), &name, None) {
                name = format!("{wanted}_{n}");
                n += 1;
            }
            taken.insert(name.clone());
            if name != wanted {
                // Expressions inside the copy that spelled the old name read the copy (R-10).
                rewrite_own_name(&mut copy, &wanted, &name);
                report.names_changed.push((wanted, name.clone()));
            }
            copy.name = Some(name);
        }
        make_names_unique(&mut copy);
        roots.push(copy);
    }

    // `ids.rect4` inside the copy reads the copy of `rect4` when that was copied too. In another
    // scene, any other `rect4` is an unrelated element, maybe the copy itself, so a reference to
    // one that was not copied goes to number 0, which no element has: the property keeps its
    // fallback.
    for root in &mut roots {
        rewrite_ids(root, &|old| {
            let copied = id_map.get(&old).copied();
            copied.or_else(|| (!same_scene).then(|| ElementId::new(old.prefix(), 0)))
        });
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
        if !same_scene {
            map_segments(root, clip, target, &mut report);
        }
    }

    let mut drawing_paths = Vec::new();
    if options.drawings == DrawingsChoice::Copy {
        for root in &mut roots {
            walk_mut(root, &mut |e| {
                if e.is_drawing()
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

/// Replaces the `.kra` paths of the drawings in `roots`, in the order [`Instantiated::drawing_paths`]
/// lists them.
pub fn rewrite_drawing_paths(roots: &mut [Element], new_paths: &[String]) {
    let mut next = new_paths.iter();
    for root in roots {
        walk_mut(root, &mut |e| {
            if e.is_drawing()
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
    let pinned = root.kind.is_pinned_path();
    if target_stack {
        for property in [Property::X, Property::Y] {
            if root.tracks.remove(&property).is_some() {
                report.position_tracks_dropped += 1;
            }
        }
        for key in [PropKey::X, PropKey::Y, PropKey::Pos] {
            if root.exprs.remove(&key).is_some() {
                report.position_bindings_dropped += 1;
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
    {
        let (x, y) = shifted((end.x, end.y), delta);
        *end = crate::path_end::PathEnd::at(x, y);
    }
}

/// Rewrites references that start with `old.` to start with `new.` in the expressions of
/// `element`'s descendants, keeping each fallback.
fn rewrite_own_name(element: &mut Element, old: &str, new: &str) {
    fn replaced(text: &str, old: &str, new: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = String::new();
        let mut i = 0;
        while i < text.len() {
            let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
            if text[i..].starts_with(old)
                && bytes.get(i + old.len()) == Some(&b'.')
                && (i == 0 || (!word(bytes[i - 1]) && bytes[i - 1] != b'.'))
            {
                out.push_str(new);
                i += old.len();
            } else {
                let ch = text[i..].chars().next().unwrap();
                out.push(ch);
                i += ch.len_utf8();
            }
        }
        out
    }
    walk_mut(element, &mut |e| {
        let keys: Vec<_> = e.exprs.keys().copied().collect();
        for key in keys {
            let expr = &e.exprs[&key];
            let text = replaced(expr.text(), old, new);
            if text != expr.text()
                && let Ok(parsed) = crate::expr::Expr::parse(&text, key)
            {
                let fallback = expr.fallback().clone();
                e.exprs.insert(key, parsed.with_fallback(fallback));
            }
        }
    });
}

/// Rewrites `ids.<old>` to `ids.<new>` in the expressions of `element` and its descendants, for
/// every element that was copied and so got a new ID.
pub(crate) fn remap_ids(element: &mut Element, id_map: &HashMap<ElementId, ElementId>) {
    rewrite_ids(element, &|old| id_map.get(&old).copied());
}

/// Rewrites `ids.<old>` in the expressions of `element` and its descendants, for every ID that
/// `renamed` gives a new one.
fn rewrite_ids(element: &mut Element, renamed: &dyn Fn(ElementId) -> Option<ElementId>) {
    fn replaced(text: &str, renamed: &dyn Fn(ElementId) -> Option<ElementId>) -> String {
        let root = format!("{}.", crate::ids::IDS);
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let mut out = String::new();
        let mut i = 0;
        while i < text.len() {
            let rest = &text[i..];
            let boundary = text[..i]
                .chars()
                .next_back()
                .is_none_or(|c| !word(c) && c != '.');
            if boundary && rest.starts_with(&root) {
                let after = &rest[root.len()..];
                let end = after.find(|c: char| !word(c)).unwrap_or(after.len());
                if let Some(new) = ElementId::parse(&after[..end]).ok().and_then(renamed) {
                    out.push_str(&root);
                    out.push_str(&new.to_string());
                    i += root.len() + end;
                    continue;
                }
            }
            let ch = rest.chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
        out
    }
    fn exprs(e: &mut Element, renamed: &dyn Fn(ElementId) -> Option<ElementId>) {
        let keys: Vec<_> = e.exprs.keys().copied().collect();
        for key in keys {
            let expr = &e.exprs[&key];
            let text = replaced(expr.text(), renamed);
            if text != expr.text()
                && let Ok(parsed) = crate::expr::Expr::parse(&text, key)
            {
                let fallback = expr.fallback().clone();
                e.exprs.insert(key, parsed.with_fallback(fallback));
            }
        }
        for variable in e.vars.values_mut() {
            if let VarValue::Expr(expr) = &mut variable.value {
                let text = replaced(expr.text(), renamed);
                if text != expr.text()
                    && let Ok(parsed) =
                        crate::expr::Expr::parse_for_variable(&text, expr.fallback().clone())
                {
                    *expr = parsed;
                }
            }
        }
    }
    walk_mut(element, &mut |e| {
        exprs(e, renamed);
        // The outputs an animated component stores at other moments, too.
        if let ElementKind::Component(component) = &mut e.kind
            && let Some(bake) = &mut component.bake
        {
            bake.map_children(&mut |child| walk_mut(child, &mut |inner| exprs(inner, renamed)));
        }
    });
}

/// Makes the names of an element's children unique, below `element` and at every level, by
/// suffixing the later one. Only needed when two chosen names meet.
fn make_names_unique(element: &mut Element) {
    let mut seen: HashSet<String> = element.vars.keys().cloned().collect();
    for child in &mut element.children {
        if let Some(wanted) = child.name.clone() {
            let mut name = wanted.clone();
            let mut n = 2;
            while !seen.insert(name.clone()) {
                name = format!("{wanted}_{n}");
                n += 1;
            }
            child.name = Some(name);
        }
        make_names_unique(child);
    }
}

/// Maps lifetimes and keys onto the segments of another scene by index (research R-05).
fn map_segments(root: &mut Element, clip: &Clip, target: &Scene, report: &mut CopyReport) {
    let count = target.segments().len();
    let last = count.saturating_sub(1);
    let index_in_source = |id: &SegmentId| clip.segments.iter().position(|s| s == id);
    let target_id = |index: usize| *target.segments()[index.min(last)].id();
    walk_mut(root, &mut |e| {
        // A bake has one entry per segment: by index, the last one repeated for extra segments.
        if let ElementKind::Component(component) = &mut e.kind
            && let Some(bake) = &mut component.bake
            && !bake.segments.is_empty()
        {
            let source = std::mem::take(&mut bake.segments);
            let source_last = source.len() - 1;
            bake.segments = (0..count)
                .map(|i| source[i.min(source_last)].clone())
                .collect();
        }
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
