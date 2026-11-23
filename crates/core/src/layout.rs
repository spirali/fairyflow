//! Turning a group's layout on and off, as ops (feature 011, R-11).

use crate::coord::{Coord, Ratio};
use crate::eval::ResolvedScene;
use crate::ids::ElementId;
use crate::model::{Direction, Element, ElementKind, Group, Placement, Scene};
use crate::op::{Op, OpError, SideEffect};
use crate::track::{PropKey, Property};

/// The ops that give group `id` a direction (or none), and how many children lost a binding.
///
/// Without a direction the children keep where they are shown, as positions of their own. With
/// one the group places them, so their bindings are dropped; a child with position keys is
/// refused, as a row or column decides its position.
pub fn direction_ops(
    scene: &Scene,
    resolved: &ResolvedScene,
    id: &ElementId,
    direction: Option<Direction>,
) -> Result<(Vec<Op>, Vec<SideEffect>), OpError> {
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
        return Ok((Vec::new(), Vec::new()));
    }
    let mut ops = Vec::new();
    let mut dropped = Vec::new();
    for child in element.children() {
        if group.direction().is_some() && direction.is_none() {
            let local = resolved
                .get(child.id())
                .map_or((0.0, 0.0), |e| (e.local.x, e.local.y));
            ops.push(Op::SetPlacement {
                scene: scene.id().clone(),
                id: child.id().clone(),
                placement: Placement::at(Coord::from_f64(local.0)?, Coord::from_f64(local.1)?),
            });
        } else if group.direction().is_none() && direction.is_some() {
            if child.has_position_track() {
                return Err(OpError::PlacementInStack);
            }
            // A row or column places its children, so a binding of the position would be
            // ignored: drop it, and let the group place the child.
            let mut lost = false;
            for key in [PropKey::X, PropKey::Y, PropKey::Pos] {
                if child.expr(key).is_some() {
                    lost = true;
                    dropped.push(SideEffect::BindingDropped {
                        element: child.id().clone(),
                        member: key.name().to_string(),
                    });
                    ops.push(Op::SetExpression {
                        scene: scene.id().clone(),
                        element: child.id().clone(),
                        key,
                        expr: None,
                    });
                }
            }
            if lost {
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
                Coord::from_f64(x.to_f64() + start.0)?,
                Coord::from_f64(y.to_f64() + start.1)?,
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

/// Whether `expand()` accepts an element of this kind: one with a size it can fill the slide with.
pub fn can_expand(kind: &ElementKind) -> bool {
    matches!(
        kind,
        ElementKind::Rect(_)
            | ElementKind::Ellipse(_)
            | ElementKind::Image(_)
            | ElementKind::Group(_)
    )
}

fn refused(reason: &str) -> OpError {
    OpError::InvalidValue {
        member: "group",
        reason: reason.to_string(),
    }
}

/// The ops that put `ids` in a new group `group` (feature 024, FR-012). The group takes the place
/// of the topmost element, at the origin of its parent, so nothing moves. Children of a row or
/// column cannot be grouped, as the row places them.
pub fn group_ops(
    scene: &Scene,
    ids: &[ElementId],
    group: ElementId,
    name: Option<String>,
) -> Result<Vec<Op>, OpError> {
    if ids.is_empty() {
        return Err(refused("a group needs at least one element"));
    }
    let mut places = Vec::new();
    for id in ids {
        let (parent, index) = scene
            .locate(id)
            .ok_or_else(|| OpError::UnknownElement(id.to_string()))?;
        places.push((parent.map(|p| p.id().clone()), index, id.clone()));
    }
    let parent = places[0].0.clone();
    if places.iter().any(|(p, _, _)| *p != parent) {
        return Err(refused("elements with different parents cannot be grouped"));
    }
    if let Some(parent) = &parent
        && scene.element(parent).is_some_and(|p| p.kind().lays_out())
    {
        return Err(refused("the children of a row or column cannot be grouped"));
    }
    // In painting order; the group goes after the topmost.
    places.sort_by_key(|(_, index, _)| *index);
    let index = places.last().map_or(0, |(_, index, _)| index + 1);
    let scene_id = scene.id().clone();
    let mut ops = vec![Op::InsertElement {
        scene: scene_id.clone(),
        parent: parent.clone(),
        index,
        element: Element::new(
            group.clone(),
            Placement::at(Coord::ZERO, Coord::ZERO),
            ElementKind::Group(Group::default()),
        ),
    }];
    if let Some(name) = name {
        ops.push(Op::RenameElement {
            scene: scene_id.clone(),
            id: group.clone(),
            name: Some(name),
        });
    }
    for (slot, (_, _, id)) in places.into_iter().enumerate() {
        ops.push(Op::ReparentElement {
            scene: scene_id.clone(),
            id,
            parent: Some(group.clone()),
            index: slot,
        });
    }
    Ok(ops)
}

/// The ops that dissolve the group (or other container) `id`: its children take its place, at the
/// positions they have on the slide's side of the group. A scaled, rotated or animated group
/// cannot be dissolved, since its children cannot carry those; a group's opacity is baked into
/// the children's own.
pub fn ungroup_ops(
    scene: &Scene,
    resolved: &ResolvedScene,
    id: &ElementId,
) -> Result<Vec<Op>, OpError> {
    let element = scene
        .element(id)
        .ok_or_else(|| OpError::UnknownElement(id.to_string()))?;
    let is_group = matches!(element.kind(), ElementKind::Group(_));
    let transform = element.transform();
    if is_group
        && (transform.scale_x() != Ratio::ONE
            || transform.scale_y() != Ratio::ONE
            || transform.rotation() != Coord::ZERO)
    {
        return Err(refused(
            "a scaled or rotated group cannot be ungrouped, because its children cannot carry \
             those transforms; reset them first",
        ));
    }
    if is_group
        && let Some(property) = [
            Property::X,
            Property::Y,
            Property::ScaleX,
            Property::ScaleY,
            Property::Rotation,
            Property::Opacity,
        ]
        .into_iter()
        .find(|p| element.track(*p).is_some())
    {
        return Err(refused(&format!(
            "an animated group cannot be ungrouped, because its children cannot carry its {} track",
            property.name()
        )));
    }
    let (parent, index) = scene
        .locate(id)
        .ok_or_else(|| OpError::UnknownElement(id.to_string()))?;
    let parent = parent.map(|p| p.id().clone());
    let scene_id = scene.id().clone();
    let origin = resolved
        .get(id)
        .map_or((0.0, 0.0), |shown| (shown.local.x, shown.local.y));
    let mut ops = Vec::new();
    for (offset, child) in element.children().iter().enumerate() {
        if is_group && transform.opacity() != Ratio::ONE {
            let own = child.transform().opacity();
            let mut baked = *child.transform();
            baked.opacity = Ratio::from_f64(own.to_f64() * transform.opacity().to_f64())?;
            ops.push(Op::SetTransform {
                scene: scene_id.clone(),
                id: child.id().clone(),
                transform: baked,
            });
        }
        // Read before anything moves: a row or column lays out again as each child leaves.
        let local = resolved
            .get(child.id())
            .map_or((0.0, 0.0), |shown| (shown.local.x, shown.local.y));
        ops.push(Op::ReparentElement {
            scene: scene_id.clone(),
            id: child.id().clone(),
            parent: parent.clone(),
            index: index + offset,
        });
        ops.push(Op::SetPlacement {
            scene: scene_id.clone(),
            id: child.id().clone(),
            placement: Placement::at(
                Coord::from_f64(origin.0 + local.0)?,
                Coord::from_f64(origin.1 + local.1)?,
            ),
        });
    }
    ops.push(Op::RemoveElement {
        scene: scene_id,
        id: id.clone(),
    });
    Ok(ops)
}
