//! Turning a group's layout on and off, as ops (feature 011, R-11).

use crate::coord::Coord;
use crate::eval::ResolvedScene;
use crate::ids::ElementId;
use crate::model::{Direction, ElementKind, Placement, Scene};
use crate::op::{Op, OpError};
use crate::track::Property;

/// The ops that give group `id` a direction (or none), and how many children lost a relation.
///
/// Without a direction the children keep where they are shown, as positions of their own. With
/// one the group places them, so their relations are dropped; a child with position keys is
/// refused, as a row or column decides its position.
pub fn direction_ops(
    scene: &Scene,
    resolved: &ResolvedScene,
    id: &ElementId,
    direction: Option<Direction>,
) -> Result<(Vec<Op>, usize), OpError> {
    let element = scene
        .element(id)
        .ok_or_else(|| OpError::UnknownElement(id.to_string()))?;
    let ElementKind::Group(group) = element.kind() else {
        return Err(OpError::PropertyNotOnKind(
            "direction".to_string(),
            element.kind().name().to_string(),
        ));
    };
    if group.direction() == direction {
        return Ok((Vec::new(), 0));
    }
    let mut ops = Vec::new();
    let mut dropped = 0;
    for child in element.children() {
        if group.direction().is_some() && direction.is_none() {
            let local = resolved
                .get(child.id())
                .map_or((0.0, 0.0), |e| (e.local.x, e.local.y));
            ops.push(Op::SetPlacement {
                scene: scene.id().clone(),
                id: child.id().clone(),
                placement: Placement::at(
                    Coord::from_f64(local.0).map_err(|_| OpError::InvalidGeometry)?,
                    Coord::from_f64(local.1).map_err(|_| OpError::InvalidGeometry)?,
                ),
            });
        } else if group.direction().is_none() && direction.is_some() {
            if child.track(Property::X).is_some() || child.track(Property::Y).is_some() {
                return Err(OpError::PlacementInStack);
            }
            if child.placement().is_relative() {
                dropped += 1;
                ops.push(Op::SetPlacement {
                    scene: scene.id().clone(),
                    id: child.id().clone(),
                    placement: Placement::Auto { align: None },
                });
            }
        }
    }
    // A free group of placed children becomes a run that starts where they were (R-10).
    if group.direction().is_none()
        && direction.is_some()
        && let Placement::Absolute { x, y } = element.placement()
        && let Some(start) = children_top_left(resolved, element.children())
    {
        ops.push(Op::SetPlacement {
            scene: scene.id().clone(),
            id: id.clone(),
            placement: Placement::at(
                Coord::from_f64(x.to_f64() + start.0).map_err(|_| OpError::InvalidGeometry)?,
                Coord::from_f64(y.to_f64() + start.1).map_err(|_| OpError::InvalidGeometry)?,
            ),
        });
    }
    ops.push(Op::SetElementKind {
        scene: scene.id().clone(),
        id: id.clone(),
        kind: ElementKind::Group(group.clone().with_direction(direction)),
    });
    Ok((ops, dropped))
}

/// The top left of children's boxes, in their parent's coordinates.
fn children_top_left(
    resolved: &ResolvedScene,
    children: &[crate::model::Element],
) -> Option<(f64, f64)> {
    children
        .iter()
        .filter_map(|child| resolved.get(child.id()))
        .map(|e| (e.local.x + e.local_bounds.x, e.local.y + e.local_bounds.y))
        .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1)))
}
