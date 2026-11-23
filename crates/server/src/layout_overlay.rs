//! The row/column overlay and other canvas guides of feature 010 (research R-09).
//!
//! Everything here is computed from the evaluated scene; the browser only draws it
//! (constitution III).

use crate::panel::number;
use crate::protocol::{ElementBounds, OverlayLayout, ReservedSlot};
use crate::session::Session;
use ff2_core::model::ElementKind;
use ff2_core::{Bounds, Direction, ElementId, ResolvedScene, Scene};

/// Space between the last slot and the "+ item" button, in slide units.
const ADD_ITEM_OFFSET: f64 = 12.0;

fn element_bounds(id: &ElementId, b: Bounds) -> ElementBounds {
    ElementBounds {
        id: id.to_string(),
        x: b.x,
        y: b.y,
        w: b.w,
        h: b.h,
    }
}

/// The row or column the overlay shows for a selection: a selected one, or the nearest one
/// holding the first selected element.
pub fn focused_run(scene: &Scene, selection: &[ElementId]) -> Option<ElementId> {
    let first = selection.first()?;
    let mut current = Some(first.clone());
    while let Some(id) = current {
        let element = scene.element(&id)?;
        if let ElementKind::Group(group) = element.kind()
            && group.direction().is_some()
        {
            return Some(id);
        }
        current = scene
            .locate(&id)
            .and_then(|(parent, _)| parent.map(|p| p.id().clone()));
    }
    None
}

/// What a row or column shows on the canvas (wireframe 10a).
pub fn layout_overlay(
    scene: &Scene,
    resolved: &ResolvedScene,
    run: &ElementId,
) -> Option<OverlayLayout> {
    let element = scene.element(run)?;
    let ElementKind::Group(group) = element.kind() else {
        return None;
    };
    let direction = group.direction()?;
    let row = direction == Direction::Row;
    let outline = resolved.bounds_of(run)?;
    let gap = group.gap().to_f64();
    let label = format!(
        "{} {} · gap {}",
        element.label(),
        if row { "→" } else { "↓" },
        number(gap)
    );
    // Children that take up room: the living, and the rest too while reserving.
    let mut laid_out: Vec<(ElementId, Bounds)> = Vec::new();
    let mut reserved = Vec::new();
    for child in element.children() {
        let Some(resolved_child) = resolved.get(child.id()) else {
            continue;
        };
        if !resolved_child.alive && !group.reserve() {
            continue;
        }
        let bounds = resolved_child.bounds;
        if !resolved_child.alive {
            let (first, _) = scene.lifetime_range(child.lifetime());
            reserved.push(ReservedSlot {
                bounds: element_bounds(child.id(), bounds),
                label: format!("reserved · born seg {}", first + 1),
            });
        }
        laid_out.push((child.id().clone(), bounds));
    }
    let gaps = laid_out
        .windows(2)
        .map(|pair| {
            let (a, b) = (&pair[0].1, &pair[1].1);
            let bar = if row {
                Bounds::new(a.x + a.w, outline.y, (b.x - a.x - a.w).max(0.0), outline.h)
            } else {
                Bounds::new(outline.x, a.y + a.h, outline.w, (b.y - a.y - a.h).max(0.0))
            };
            element_bounds(&pair[0].0, bar)
        })
        .collect();
    // "+ item" copies the last child, so an empty run has no button.
    let add_item = if element.children().is_empty() {
        None
    } else {
        Some(match laid_out.last() {
            Some((_, last)) if row => [last.x + last.w + ADD_ITEM_OFFSET, outline.y],
            Some((_, last)) => [outline.x, last.y + last.h + ADD_ITEM_OFFSET],
            None if row => [outline.x + outline.w + ADD_ITEM_OFFSET, outline.y],
            None => [outline.x, outline.y + outline.h + ADD_ITEM_OFFSET],
        })
    };
    Some(OverlayLayout {
        id: run.to_string(),
        outline: element_bounds(run, outline),
        label,
        direction: if row {
            crate::protocol::GroupDirection::Row
        } else {
            crate::protocol::GroupDirection::Column
        },
        gap,
        gaps,
        reserved,
        add_item,
        insertion: None,
    })
}

impl Session {
    /// The row or column in focus: the selected one, or the nearest one holding the selection,
    /// or the one a drag is over.
    pub(crate) fn layout_overlay(&self, resolved: &ResolvedScene) -> Option<OverlayLayout> {
        let scene = self.displayed_scene();
        if let Some((target, line)) = self.drop_target() {
            let mut overlay = layout_overlay(scene, resolved, &target)?;
            overlay.insertion = Some(line);
            return Some(overlay);
        }
        let run = focused_run(scene, &self.selection)?;
        layout_overlay(scene, resolved, &run)
    }

    /// The caret of a new text or code element before its first character.
    pub(crate) fn text_cursor(&self) -> Option<[f64; 3]> {
        self.pending_caret()
    }
}

/// Width and height of the editor-only box an empty row or column gets, in slide units.
pub const PLACEHOLDER_W: f64 = 160.0;
pub const PLACEHOLDER_H: f64 = 90.0;

/// The placeholder box of an empty row or column that is visible now, centered on the run's
/// resolved bounds (feature 018, R-08).
pub fn placeholder_box(scene: &Scene, resolved: &ResolvedScene, id: &ElementId) -> Option<Bounds> {
    let element = scene.element(id)?;
    let ElementKind::Group(group) = element.kind() else {
        return None;
    };
    if group.direction().is_none() || !element.children().is_empty() {
        return None;
    }
    let b = resolved.bounds_of(id)?;
    let (cx, cy) = (b.x + b.w / 2.0, b.y + b.h / 2.0);
    Some(Bounds::new(
        cx - PLACEHOLDER_W / 2.0,
        cy - PLACEHOLDER_H / 2.0,
        PLACEHOLDER_W,
        PLACEHOLDER_H,
    ))
}

/// The editor-only boxes of every empty row and column visible now, in tree order.
pub fn placeholders(scene: &Scene, resolved: &ResolvedScene) -> Vec<ElementBounds> {
    let mut boxes = Vec::new();
    for element in scene.elements() {
        collect_placeholders(scene, resolved, element, &mut boxes);
    }
    boxes
}

fn collect_placeholders(
    scene: &Scene,
    resolved: &ResolvedScene,
    element: &ff2_core::Element,
    boxes: &mut Vec<ElementBounds>,
) {
    if let Some(b) = placeholder_box(scene, resolved, element.id()) {
        boxes.push(element_bounds(element.id(), b));
    }
    for child in element.children() {
        collect_placeholders(scene, resolved, child, boxes);
    }
}

/// A plain click inside the parent of a selected child reaches that parent's child, one level at
/// a time (feature 020, US2). `leaf` is the innermost element under the pointer; the result is
/// the direct child of the shared parent that holds it, or `None` when the usual rules apply:
/// the click is inside the selection, on the parent's own area, or outside the parent.
pub(crate) fn sibling_target(
    scene: &Scene,
    selection: &[ElementId],
    leaf: &ElementId,
) -> Option<ElementId> {
    if selection.iter().any(|s| scene.is_within(leaf, s)) {
        return None;
    }
    for selected in selection {
        let Some((Some(parent), _)) = scene.locate(selected) else {
            continue;
        };
        if leaf == parent.id() || !scene.is_within(leaf, parent.id()) {
            continue;
        }
        let mut current = leaf.clone();
        loop {
            match scene.locate(&current) {
                Some((Some(p), _)) if p.id() == parent.id() => return Some(current),
                Some((Some(p), _)) => current = p.id().clone(),
                _ => break,
            }
        }
    }
    None
}

/// What a click at a point reaches: an empty run's placeholder first (topmost last in tree
/// order), then whatever the slide shows there. `leaf` asks for the innermost element, as a
/// double-click does; otherwise the top-level one, as a click does.
pub fn hit_with_placeholders<M: ff2_core::Measurer + ?Sized>(
    scene: &Scene,
    resolved: &ResolvedScene,
    x: f64,
    y: f64,
    leaf: bool,
    measurer: &M,
) -> Option<ElementId> {
    let inside = |b: &ElementBounds| x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h;
    if let Some(found) = placeholders(scene, resolved)
        .iter()
        .rev()
        .find(|b| inside(b))
        && let Ok(id) = ElementId::parse(&found.id)
    {
        if leaf {
            return Some(id);
        }
        // A click reaches the top-level ancestor.
        let mut top = id;
        while let Some((Some(parent), _)) = scene.locate(&top) {
            top = parent.id().clone();
        }
        return Some(top);
    }
    if leaf {
        resolved.hit_leaf(x, y, measurer).cloned()
    } else {
        resolved.hit_test(x, y, measurer).cloned()
    }
}

impl Session {
    /// `hit_with_placeholders` on the displayed scene and its resolved frame.
    pub(crate) fn hit_at(&self, x: f64, y: f64, leaf: bool) -> Option<ElementId> {
        let resolved = self.resolved();
        hit_with_placeholders(
            self.displayed_scene(),
            &resolved,
            x,
            y,
            leaf,
            &*self.context,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ff2_core::model::{Group, Rect};
    use ff2_core::{Color, Coord, Element, Placement, SceneId};

    fn rect(n: u64) -> Element {
        Element::new(
            ElementId::new("rect", n),
            Placement::at(Coord::ZERO, Coord::ZERO),
            ElementKind::Rect(Rect::new(
                (Coord::from_pixels(10), Coord::from_pixels(10)),
                Color::parse("#fff").unwrap(),
                None,
                Coord::ZERO,
            )),
        )
    }

    fn group(n: u64, children: Vec<Element>) -> Element {
        Element::new(
            ElementId::new("group", n),
            Placement::at(Coord::ZERO, Coord::ZERO),
            ElementKind::Group(Group::default()),
        )
        .with_children(children)
    }

    fn id(prefix: &str, n: u64) -> ElementId {
        ElementId::new(prefix, n)
    }

    /// group1 { rect1 (A), group2 (B) { rect2 (T) } }, and a top-level rect3 (R).
    fn scene() -> Scene {
        let parent = group(1, vec![rect(1), group(2, vec![rect(2)])]);
        Scene::new(
            SceneId::parse("abc").unwrap(),
            "demo".into(),
            vec![parent, rect(3)],
        )
    }

    fn target(selection: &[ElementId], leaf: ElementId) -> Option<ElementId> {
        sibling_target(&scene(), selection, &leaf)
    }

    #[test]
    fn a_click_in_a_sibling_selects_the_direct_child() {
        let a = id("rect", 1);
        assert_eq!(
            target(std::slice::from_ref(&a), id("group", 2)),
            Some(id("group", 2))
        );
        assert_eq!(target(&[a], id("rect", 2)), Some(id("group", 2)));
    }

    #[test]
    fn other_clicks_follow_the_usual_rules() {
        let (a, b) = (id("rect", 1), id("group", 2));
        assert_eq!(target(std::slice::from_ref(&a), a.clone()), None);
        assert_eq!(target(&[a.clone(), b.clone()], b.clone()), None);
        assert_eq!(target(&[a.clone(), b.clone()], id("rect", 2)), None);
        assert_eq!(target(std::slice::from_ref(&a), id("group", 1)), None);
        assert_eq!(target(&[a], id("rect", 3)), None);
        assert_eq!(target(&[id("rect", 3)], b), None);
        assert_eq!(target(&[], id("group", 2)), None);
        // A grandchild's siblings are not the child's.
        assert_eq!(target(&[id("rect", 2)], id("rect", 1)), None);
    }
}
