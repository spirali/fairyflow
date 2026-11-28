//! Nodes.

use super::*;

/// The moments in one segment at which the given rows have keys, in order.
/// The moments in one segment at which the given rows have keys, in order.
pub fn key_times(scene: &Scene, ids: Option<&[ElementId]>, index: usize) -> BTreeSet<u32> {
    let segment = scene.segments()[index].id();
    let mut times = BTreeSet::new();
    scene.walk(&mut |e| {
        if ids.is_none_or(|ids| ids.contains(e.id())) {
            times.extend(
                e.tracks()
                    .values()
                    .flatten()
                    .filter(|k| &k.seg == segment)
                    .map(|k| k.at),
            );
        }
    });
    times
}

/// The shape a path stores, if it has one.
pub fn static_shape(element: &Element) -> Option<&Shape> {
    match element.kind() {
        ElementKind::Path(p) => Some(p.shape()),
        _ => None,
    }
}

/// The ops changing every shape of an element, static and keyed, the same
/// way, as one transaction (research R-04).
pub(super) fn reshape_everywhere(
    scene: &Scene,
    element: &Element,
    change: impl Fn(&Shape) -> Result<Shape, OpError>,
) -> Result<Vec<Op>, OpError> {
    let shape = static_shape(element).ok_or_else(|| {
        OpError::PropertyNotOnKind("shape".to_string(), element.kind().name().to_string())
    })?;
    let changed = change(shape)?;
    let set_shape = static_op(
        scene,
        element,
        Property::Shape,
        Value::Shape(Arc::new(changed)),
    )?;
    let Some(track) = element.track(Property::Shape) else {
        return Ok(vec![set_shape]);
    };
    // Every op is checked as it applies, so the old keys go before the shape
    // changes, and the new keys come after.
    let mut ops = vec![
        Op::SetTrack {
            scene: scene.id().clone(),
            id: *element.id(),
            property: Property::Shape,
            track: Vec::new(),
        },
        set_shape,
    ];
    {
        let keyed = track
            .iter()
            .map(|key| {
                let shape = key.v.as_shape().ok_or(OpError::InvalidGeometry)?;
                Ok(Key {
                    v: Value::Shape(Arc::new(change(shape)?)),
                    ..key.clone()
                })
            })
            .collect::<Result<Track, OpError>>()?;
        ops.push(Op::SetTrack {
            scene: scene.id().clone(),
            id: *element.id(),
            property: Property::Shape,
            track: keyed,
        });
    }
    Ok(ops)
}

/// Adds a node at parameter `t` of `segment` in an element's shape and every
/// shape key, keeping each one's curve (FR-004, FR-020).
pub fn insert_node(
    scene: &Scene,
    element: &Element,
    segment: usize,
    t: f64,
) -> Result<Vec<Op>, OpError> {
    reshape_everywhere(scene, element, |shape| shape.subdivide(segment, t))
}

/// Removes node `index` from an element's shape and every shape key. Removing an end node
/// makes its neighbour the new end, and a pinned end's attachment stays with it (feature 012,
/// data model). The ops are refused when the pinned path's stored ends would then coincide.
pub fn delete_node(scene: &Scene, element: &Element, index: usize) -> Result<Vec<Op>, OpError> {
    delete_nodes(scene, element, &[index])
}

/// A pinned path's start is where its stored first node is, so when the first node goes the rest
/// shift onto it: the start stays put and the body keeps its shape between the ends.
pub(super) fn keep_first_node(before: &Shape, after: Shape) -> Shape {
    let (old, new) = (&before.nodes()[0], &after.nodes()[0]);
    let delta = (
        old.x().to_f64() - new.x().to_f64(),
        old.y().to_f64() - new.y().to_f64(),
    );
    let count = after.nodes().len();
    after.moved_by(&vec![delta; count])
}

/// Removes several nodes at once from an element's shape and every shape key.
pub fn delete_nodes(
    scene: &Scene,
    element: &Element,
    indexes: &[usize],
) -> Result<Vec<Op>, OpError> {
    let mut sorted = indexes.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let pinned = element.kind().is_pinned_path();
    let first_goes = sorted.first() == Some(&0);
    reshape_everywhere(scene, element, |shape| {
        let after = sorted
            .iter()
            .rev()
            .try_fold(shape.clone(), |shape, &index| shape.delete_node(index))?;
        Ok(if pinned && first_goes {
            keep_first_node(shape, after)
        } else {
            after
        })
    })
}

/// The ops unpinning a path: its end is dropped and the current mapping of its stored nodes is
/// baked into them, so nothing moves (feature 012, research R-02). Refused while the shape or the
/// end is animated, since each key would need its own mapping. A free path gives no ops.
pub fn unpin(
    scene: &Scene,
    element: &Element,
    resolved: &ResolvedScene,
) -> Result<Vec<Op>, OpError> {
    let ElementKind::Path(path) = element.kind() else {
        return Err(OpError::PropertyNotOnKind(
            "end".to_string(),
            element.kind().name().to_string(),
        ));
    };
    if !path.is_pinned() {
        return Ok(Vec::new());
    }
    if [Property::Shape, Property::EndX, Property::EndY]
        .iter()
        .any(|p| element.tracks().contains_key(p))
    {
        return Err(OpError::InvalidBinding(
            "remove the path's shape and end keys before unpinning it".to_string(),
        ));
    }
    let current = resolved
        .get(element.id())
        .ok_or_else(|| OpError::UnknownElement(element.id().to_string()))?;
    let crate::eval::ResolvedKind::Path {
        ends: Some(ends), ..
    } = &current.kind
    else {
        return Err(OpError::InvalidGeometry);
    };
    let shape = path.shape();
    let nodes = shape.nodes();
    let point = crate::shape::Node::point;
    let frame = crate::path_end::stored_frame(
        (point(&nodes[0]), point(&nodes[nodes.len() - 1])),
        (
            kurbo::Point::new(ends.chord.0.0, ends.chord.0.1),
            kurbo::Point::new(ends.chord.1.0, ends.chord.1.1),
        ),
    )
    .ok_or(OpError::InvalidGeometry)?;
    let coord = |v: f64| Coord::from_f64(v).map_err(OpError::from);
    let handle = |h: Option<(Coord, Coord)>| -> Result<Option<(Coord, Coord)>, OpError> {
        h.map(|(x, y)| {
            let v = frame * kurbo::Point::new(x.to_f64(), y.to_f64()) - frame * kurbo::Point::ZERO;
            Ok((coord(v.x)?, coord(v.y)?))
        })
        .transpose()
    };
    let baked = nodes
        .iter()
        .map(|n| {
            let p = frame * point(n);
            Ok(crate::shape::Node::new(
                (coord(p.x)?, coord(p.y)?),
                handle(n.in_handle())?,
                handle(n.out_handle())?,
                n.is_smooth(),
            ))
        })
        .collect::<Result<Vec<_>, OpError>>()?;
    let mut free = path.clone();
    free.set_shape(Shape::new(baked, shape.is_closed()));
    free.set_end(None);
    Ok(vec![Op::SetElementKind {
        scene: scene.id().clone(),
        id: *element.id(),
        kind: ElementKind::Path(free),
    }])
}

/// Whether changing a path's shape on the slide from `before` to `after` moves an end of a
/// pinned path, which `move_pinned_nodes` handles instead of a plain shape change (FR-007a):
/// the same nodes, with the first or last one moved.
pub fn moves_pinned_end(element: &Element, before: &Shape, after: &Shape) -> bool {
    let count = before.nodes().len();
    if !element.kind().is_pinned_path() || count == 0 || after.nodes().len() != count {
        return false;
    }
    [0, count - 1].iter().any(|&i| {
        let (a, b) = (&before.nodes()[i], &after.nodes()[i]);
        (a.x().to_f64() - b.x().to_f64()).hypot(a.y().to_f64() - b.y().to_f64()) > 0.005
    })
}

/// The ops giving a pinned path the node positions of `slide_shape`, which is its shape on the
/// slide with some nodes moved (feature 012, FR-007a, research R-07). A moved first or last node
/// moves that end: the start's placement becomes the point (detaching it) and the end becomes a
/// fixed point there. Every other node and every handle keeps its position on the slide, so only
/// the dragged end moves. Refused while the path's position, end or shape is animated.
pub fn move_pinned_nodes(
    scene: &Scene,
    element: &Element,
    resolved: &ResolvedScene,
    slide_shape: &Shape,
) -> Result<Vec<Op>, OpError> {
    let ElementKind::Path(path) = element.kind() else {
        return Err(OpError::InvalidGeometry);
    };
    if path.end().is_none() {
        return Err(OpError::InvalidGeometry);
    }
    if [
        Property::Shape,
        Property::EndX,
        Property::EndY,
        Property::X,
        Property::Y,
    ]
    .iter()
    .any(|p| element.tracks().contains_key(p))
    {
        return Err(OpError::InvalidBinding(
            "an animated path's ends move with `start` and `end`".to_string(),
        ));
    }
    let current = resolved
        .get(element.id())
        .ok_or_else(|| OpError::UnknownElement(element.id().to_string()))?;
    let crate::eval::ResolvedKind::Path {
        ends: Some(ends), ..
    } = &current.kind
    else {
        return Err(OpError::InvalidGeometry);
    };
    let stored = path.shape();
    if slide_shape.nodes().len() != stored.nodes().len() {
        return Err(OpError::ShapeMismatch(element.id().to_string()));
    }
    let world = current.transform;
    let to_parent = resolved
        .parent_transform(current)
        .inverse()
        .ok_or(OpError::InvalidGeometry)?;
    let point = crate::shape::Node::point;
    let slide_point = |(x, y): (f64, f64)| {
        let (sx, sy) = world.apply(x, y);
        kurbo::Point::new(sx, sy)
    };
    let (old_start, old_end) = (slide_point(ends.chord.0), slide_point(ends.chord.1));
    let last = stored.nodes().len() - 1;
    let new_start = point(&slide_shape.nodes()[0]);
    let new_end = point(&slide_shape.nodes()[last]);
    let moved = |a: kurbo::Point, b: kurbo::Point| (a - b).hypot() > 0.005;
    let coord = |v: f64| Coord::from_f64(v).map_err(OpError::from);
    let mut ops = Vec::new();
    let mut changed = path.clone();
    if moved(new_start, old_start) {
        // The origin moves with the start, in the parent's coordinates.
        let (ox, oy) = to_parent.apply(old_start.x, old_start.y);
        let (nx, ny) = to_parent.apply(new_start.x, new_start.y);
        ops.push(Op::SetPlacement {
            scene: scene.id().clone(),
            id: *element.id(),
            placement: Placement::at(
                coord(current.local.x + nx - ox)?,
                coord(current.local.y + ny - oy)?,
            ),
        });
    }
    if moved(new_end, old_end) {
        let (x, y) = to_parent.apply(new_end.x, new_end.y);
        changed.set_end(Some(crate::path_end::PathEnd::at(coord(x)?, coord(y)?)));
    }
    let frame = crate::path_end::stored_frame(
        (point(&stored.nodes()[0]), point(&stored.nodes()[last])),
        (new_start, new_end),
    )
    .ok_or(OpError::InvalidGeometry)?;
    let back = frame.inverse();
    let handle = |h: Option<(Coord, Coord)>| -> Result<Option<(Coord, Coord)>, OpError> {
        h.map(|(x, y)| {
            let v = back * kurbo::Point::new(x.to_f64(), y.to_f64()) - back * kurbo::Point::ZERO;
            Ok((coord(v.x)?, coord(v.y)?))
        })
        .transpose()
    };
    let nodes = slide_shape
        .nodes()
        .iter()
        .zip(stored.nodes())
        .enumerate()
        .map(|(i, (on_slide, kept))| {
            let (x, y) = if i == 0 || i == last {
                (kept.x(), kept.y())
            } else {
                let p = back * point(on_slide);
                (coord(p.x)?, coord(p.y)?)
            };
            Ok(crate::shape::Node::new(
                (x, y),
                handle(on_slide.in_handle())?,
                handle(on_slide.out_handle())?,
                on_slide.is_smooth(),
            ))
        })
        .collect::<Result<Vec<_>, OpError>>()?;
    changed.set_shape(Shape::new(nodes, stored.is_closed()));
    ops.push(Op::SetElementKind {
        scene: scene.id().clone(),
        id: *element.id(),
        kind: ElementKind::Path(changed),
    });
    Ok(ops)
}
