//! The relations drawn on the canvas for the selection: each one a dashed line from the point it
//! refers to, to the element's own anchor, and the same for what directly follows the selection.

use crate::path_ends::{end_relation, readable_expression, target_bounds};
use crate::protocol::{ArrowSide, OverlayRelation};
use ff2_core::eval::Bounds;
use ff2_core::{
    Anchor, Element, ElementId, ElementKind, Reference, Relative, ResolvedKind, ResolvedScene,
    Scene,
};

/// The relations of the selected elements, then those of elements that refer to one of them.
pub fn relations(
    scene: &Scene,
    resolved: &ResolvedScene,
    selection: &[ElementId],
    resolution: (f64, f64),
) -> Vec<OverlayRelation> {
    let mut lines = Vec::new();
    for id in selection {
        if let Some(element) = scene.element(id) {
            lines.extend(of_element(element, resolved, resolution, false));
        }
    }
    scene.walk(&mut |element| {
        if selection.contains(element.id()) {
            return;
        }
        let follows = sides(element).iter().any(|side| {
            end_relation(element, *side)
                .and_then(|r| r.reference.element_id())
                .is_some_and(|target| selection.contains(target))
        });
        if follows {
            lines.extend(
                of_element(element, resolved, resolution, true)
                    .into_iter()
                    .filter(|line| refers_to_selection(element, line.end, selection)),
            );
        }
    });
    lines
}

fn sides(element: &Element) -> &'static [ArrowSide] {
    match element.kind() {
        ElementKind::Path(_) => &[ArrowSide::Start, ArrowSide::End],
        _ => &[ArrowSide::Start],
    }
}

fn refers_to_selection(element: &Element, end: Option<ArrowSide>, selection: &[ElementId]) -> bool {
    end_relation(element, end.unwrap_or(ArrowSide::Start))
        .and_then(|r| r.reference.element_id())
        .is_some_and(|target| selection.contains(target))
}

/// One element's relations: its position's, or an arrow's two ends'.
fn of_element(
    element: &Element,
    resolved: &ResolvedScene,
    resolution: (f64, f64),
    follower: bool,
) -> Vec<OverlayRelation> {
    let id = element.id();
    let Some(current) = resolved.get(id) else {
        return Vec::new();
    };
    let ends = match &current.kind {
        ResolvedKind::Path {
            ends: Some(ends), ..
        } => Some(ends),
        _ => None,
    };
    // `from` is the point referred to when the caller knows it; otherwise it is the anchor of
    // the box referred to.
    let line =
        |relative: &Relative, end: Option<ArrowSide>, from: Option<(f64, f64)>, to: (f64, f64)| {
            let target = target_bounds(resolved, &relative.reference);
            let from = match (from, &relative.reference, &target) {
                (Some(point), _, _) => point,
                (None, Reference::Slide, _) => {
                    Bounds::new(0.0, 0.0, resolution.0, resolution.1).anchor(relative.anchor)
                }
                (None, _, Some(t)) => Bounds::new(t.x, t.y, t.w, t.h).anchor(relative.anchor),
                (None, _, None) => return None,
            };
            Some(OverlayRelation {
                id: id.to_string(),
                end,
                from: [from.0, from.1],
                to: [to.0, to.1],
                target,
                label: readable_expression(relative),
                follower,
            })
        };
    match ends {
        // An open path's start and end are its anchors.
        Some(ends) => [(ArrowSide::Start, ends.start), (ArrowSide::End, ends.end)]
            .into_iter()
            .filter_map(|(side, point)| {
                let relative = end_relation(element, side)?;
                line(
                    relative,
                    Some(side),
                    None,
                    current.transform.apply(point.0, point.1),
                )
            })
            .collect(),
        None => {
            let Some(relative) = end_relation(element, ArrowSide::Start) else {
                return Vec::new();
            };
            let Some(bounds) = resolved.bounds_of(id) else {
                return Vec::new();
            };
            let to = bounds.anchor(relative.own_anchor);
            // The point referred to is the anchor of the box referred to, so the line starts on
            // the target even while an animated offset is dragged. Anchors a box does not have
            // (a baseline, a path's start or end) are where the own anchor sits less the offset.
            let from = if box_anchor(relative.anchor) {
                None
            } else {
                let parent = resolved.parent_transform(current);
                let (dx, dy) = (relative.dx.to_f64(), relative.dy.to_f64());
                let offset = (parent.a * dx + parent.c * dy, parent.b * dx + parent.d * dy);
                Some((to.0 - offset.0, to.1 - offset.1))
            };
            line(relative, None, from, to).into_iter().collect()
        }
    }
}

fn box_anchor(anchor: Anchor) -> bool {
    !matches!(anchor, Anchor::Baseline | Anchor::Start | Anchor::End)
}
