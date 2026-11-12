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
        element.name().unwrap_or(run.as_str()),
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
    let add_item = match laid_out.last() {
        Some((_, last)) if row => [last.x + last.w + ADD_ITEM_OFFSET, outline.y],
        Some((_, last)) => [outline.x, last.y + last.h + ADD_ITEM_OFFSET],
        None if row => [outline.x + outline.w + ADD_ITEM_OFFSET, outline.y],
        None => [outline.x, outline.y + outline.h + ADD_ITEM_OFFSET],
    };
    Some(OverlayLayout {
        id: run.to_string(),
        outline: element_bounds(run, outline),
        label,
        direction: if row { "row" } else { "column" }.to_string(),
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
