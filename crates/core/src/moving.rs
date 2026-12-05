//! Moving elements by a distance: one rule for a drag on the canvas and for `move()` in the
//! console, so that the console command a drag echoes does what the drag did.
//!
//! Each axis is decided on its own. An axis an expression holds changes only the number the
//! expression ends in (feature 017, FR-044), and is driven where it has none; this holds even
//! when the other axis is animated or record is on. An axis that reads where another moved
//! element is follows that element, and keeps its expression. The other axes of an animated
//! position, or of any position with record on, are edited as other animated properties are.

use crate::coord::{Coord, Ratio};
use crate::expr::edit::{DragOffset, drag_offset};
use crate::expr::scope::positions_read;
use crate::ids::ElementId;
use crate::model::{Element, ElementKind, Placement, Scene};
use crate::op::{Op, OpError};
use crate::path_end::PathEnd;
use crate::timeline::value_at;
use crate::track::{PropKey, Property, Value};

/// One element to move, as it is before the move.
#[derive(Debug, Clone)]
pub struct Mover {
    pub id: ElementId,
    /// The distance, in its parent's coordinates.
    pub delta: (f64, f64),
    /// Where it is shown, in its parent's coordinates.
    pub shown: (f64, f64),
}

/// What a move changes.
#[derive(Debug, Default)]
pub struct Move {
    /// Placements, expressions and path ends.
    pub ops: Vec<Op>,
    /// New values of animated positions at the playhead, for `timeline::edit_properties`.
    pub keys: Vec<(ElementId, Property, Value)>,
    /// The axes, of any element, that an expression keeps where they are.
    pub driven: Vec<&'static str>,
}

/// The move of `movers`, all taken from the scene as it is: their order changes nothing. `at` is
/// the playhead, and with `record` a fixed position is keyed like an animated one.
pub fn move_elements(
    scene: &Scene,
    movers: &[Mover],
    at: (usize, f64),
    record: bool,
) -> Result<Move, OpError> {
    let moving: Vec<ElementId> = movers.iter().map(|m| m.id).collect();
    let mut made = Move::default();
    for mover in movers {
        let element = scene
            .element(&mover.id)
            .ok_or_else(|| OpError::UnknownElement(mover.id.to_string()))?;
        let held = held_axes(scene, element, mover.delta, &moving, &mut made);
        if record || element.has_position_track() {
            animated(scene, element, mover, held, at, &mut made)?;
        } else {
            placed(scene, element, mover, held, &mut made)?;
        }
    }
    Ok(made)
}

/// Whether an expression holds an open path's end, which then stays with what it is attached to.
fn end_held(element: &Element) -> bool {
    [PropKey::End, PropKey::EndX, PropKey::EndY]
        .into_iter()
        .any(|key| element.expr(key).is_some())
}

/// Where an automatically placed element is shown is the only position it has.
fn is_automatic(element: &Element) -> bool {
    matches!(element.placement(), Placement::Auto { .. })
}

fn coord(value: f64) -> Result<Coord, OpError> {
    Coord::from_f64(value).map_err(|_| OpError::InvalidBinding("out of range".to_string()))
}

/// The axes (`x`, `y`) an expression holds, after making their ops: the number each ends in
/// changes by the distance, or the axis is driven, or it follows a moved element.
fn held_axes(
    scene: &Scene,
    element: &Element,
    (dx, dy): (f64, f64),
    moving: &[ElementId],
    made: &mut Move,
) -> (bool, bool) {
    let mut held = (false, false);
    let pair = element.expr(PropKey::Pos).is_some();
    let keys: &[(PropKey, (f64, f64), &[&str])] = if pair {
        &[(PropKey::Pos, (dx, dy), &["x", "y"])]
    } else {
        &[
            (PropKey::X, (dx, 0.0), &["x"]),
            (PropKey::Y, (dy, 0.0), &["y"]),
        ]
    };
    for &(key, delta, axes) in keys {
        let Some(expr) = element.expr(key) else {
            continue;
        };
        match key {
            PropKey::X => held.0 = true,
            PropKey::Y => held.1 = true,
            _ => held = (true, true),
        }
        if delta == (0.0, 0.0) || follows(scene, &element.id, key, moving) {
            continue;
        }
        match drag_offset(expr, key, delta) {
            DragOffset::Rewritten(next) => made.ops.push(Op::SetExpression {
                scene: scene.id().clone(),
                element: element.id,
                key,
                expr: Some(next),
            }),
            DragOffset::Driven => {
                for axis in axes {
                    if !made.driven.contains(axis) {
                        made.driven.push(axis);
                    }
                }
            }
        }
    }
    held
}

/// The position's keys: each moved axis no expression holds, and a fixed end's, from their
/// values now.
fn animated(
    scene: &Scene,
    element: &Element,
    mover: &Mover,
    held: (bool, bool),
    at: (usize, f64),
    made: &mut Move,
) -> Result<(), OpError> {
    let value = |property| {
        value_at(scene, element, property, at, &[])
            .as_number()
            .unwrap_or_default()
    };
    let shown = is_automatic(element) && !element.has_position_track();
    let (x, y) = if shown {
        mover.shown
    } else {
        (value(Property::X), value(Property::Y))
    };
    let (dx, dy) = mover.delta;
    let pinned = matches!(element.kind(), ElementKind::Path(path) if path.end().is_some());
    let mut axes = Vec::new();
    if !held.0 {
        axes.push((Property::X, x, dx));
    }
    if !held.1 {
        axes.push((Property::Y, y, dy));
    }
    if pinned && !end_held(element) {
        axes.push((Property::EndX, value(Property::EndX), dx));
        axes.push((Property::EndY, value(Property::EndY), dy));
    }
    for (property, from, delta) in axes {
        if delta != 0.0 {
            let to = Ratio::from_f64(from + delta)
                .map_err(|_| OpError::InvalidBinding("out of range".to_string()))?;
            made.keys.push((element.id, property, Value::Number(to)));
        }
    }
    Ok(())
}

/// A position without keys: its placement on the axes no expression holds, and a fixed end.
fn placed(
    scene: &Scene,
    element: &Element,
    mover: &Mover,
    held: (bool, bool),
    made: &mut Move,
) -> Result<(), OpError> {
    let (dx, dy) = mover.delta;
    let bound = held.0 || held.1;
    // What the placement moves by: nothing on an axis an expression holds.
    let free = (
        if held.0 { 0.0 } else { dx },
        if held.1 { 0.0 } else { dy },
    );
    // A move fixes an unbound element where it ends up, even one that goes nowhere.
    if !bound || free != (0.0, 0.0) {
        // The stored position, which on a bound axis may differ from the one shown.
        let (x, y) = match element.placement() {
            Placement::Absolute { x, y } => (x.to_f64(), y.to_f64()),
            Placement::Auto { .. } => mover.shown,
        };
        made.ops.push(Op::SetPlacement {
            scene: scene.id().clone(),
            id: element.id,
            placement: Placement::at(coord(x + free.0)?, coord(y + free.1)?),
        });
    }
    // A pinned path moves whole: a fixed end goes with its start.
    if let ElementKind::Path(path) = element.kind()
        && let Some(end) = path.end()
        && !end_held(element)
        && (dx, dy) != (0.0, 0.0)
    {
        let mut moved = path.clone();
        moved.set_end(Some(PathEnd::at(
            coord(end.x.to_f64() + dx)?,
            coord(end.y.to_f64() + dy)?,
        )));
        made.ops.push(Op::SetElementKind {
            scene: scene.id().clone(),
            id: element.id,
            kind: ElementKind::Path(moved),
        });
    }
    Ok(())
}

/// Whether the expression of `element`'s `key` reads where a moved element is, itself or through
/// the positions it reads.
fn follows(scene: &Scene, element: &ElementId, key: PropKey, moving: &[ElementId]) -> bool {
    let mut seen = vec![*element];
    let mut next = positions_read(scene, element, key);
    while let Some(id) = next.pop() {
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        if moving.iter().any(|m| *m == id || scene.is_within(&id, m)) {
            return true;
        }
        for key in [PropKey::Pos, PropKey::X, PropKey::Y] {
            next.extend(positions_read(scene, &id, key));
        }
    }
    false
}
