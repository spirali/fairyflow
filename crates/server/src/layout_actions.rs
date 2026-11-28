//! Layout actions as console commands (research R-01, contracts/ws-protocol.md).
//!
//! Wrapping, "+ item", Arrange in grid and Stagger births are built into console text here
//! and run as GUI-origin console jobs, so the console's rules and messages apply and the echo
//! is exactly what ran.

use crate::echo;
use crate::panel::number;
use crate::protocol::{LayoutAction, LayoutActionState};
use crate::python::literal;
use fairyflow_core::{ElementId, PropKey, ResolvedScene, Scene};

fn parse_ids(texts: &[String]) -> Result<Vec<ElementId>, String> {
    texts
        .iter()
        .map(|text| ElementId::parse(text).map_err(|_| format!("unknown element {text}")))
        .collect()
}

fn known(scene: &Scene, ids: &[ElementId]) -> Result<(), String> {
    match ids.iter().find(|id| scene.element(id).is_none()) {
        Some(id) => Err(format!("no element called {id}")),
        None => Ok(()),
    }
}

/// `scene.pick("a", "b")` even for one element, so the console gets a collection.
fn collection(ids: &[ElementId]) -> String {
    let quoted: Vec<String> = ids.iter().map(|id| format!("\"{id}\"")).collect();
    format!("scene.pick({})", quoted.join(", "))
}

fn pair(a: f64, b: f64) -> String {
    format!("({}, {})", number(a), number(b))
}

/// The elements in order along a run, and the gap that keeps their current spacing:
/// the median of the gaps between neighbours, rounded, never below 0 (research R-13).
pub fn wrap_order(resolved: &ResolvedScene, ids: &[ElementId], row: bool) -> (Vec<ElementId>, f64) {
    let mut boxes: Vec<(ElementId, fairyflow_core::Bounds)> = ids
        .iter()
        .filter_map(|id| resolved.bounds_of(id).map(|b| (*id, b)))
        .collect();
    boxes.sort_by(|(_, a), (_, b)| {
        let key = |r: &fairyflow_core::Bounds| if row { (r.x, r.y) } else { (r.y, r.x) };
        key(a)
            .partial_cmp(&key(b))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut gaps: Vec<f64> = boxes
        .windows(2)
        .map(|pair| {
            let (a, b) = (&pair[0].1, &pair[1].1);
            if row {
                b.x - (a.x + a.w)
            } else {
                b.y - (a.y + a.h)
            }
        })
        .collect();
    gaps.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = match gaps.len() {
        0 => 0.0,
        n if n % 2 == 1 => gaps[n / 2],
        n => (gaps[n / 2 - 1] + gaps[n / 2]) / 2.0,
    };
    (
        boxes.into_iter().map(|(id, _)| id).collect(),
        median.round().max(0.0),
    )
}

/// Whether any of these elements has an expression on its position, which joining a row or
/// column or being placed by a grid removes (FR-017).
pub fn relation_notice_targets(scene: &Scene, ids: &[ElementId]) -> bool {
    ids.iter().any(|id| {
        scene.element(id).is_some_and(|e| {
            [PropKey::X, PropKey::Y, PropKey::Pos]
                .iter()
                .any(|key| e.expr(*key).is_some())
        })
    })
}

/// Whether an element is a row or a column.
pub fn is_run(scene: &Scene, id: &ElementId) -> bool {
    scene.element(id).is_some_and(|e| e.kind().lays_out())
}

/// Whether each layout action would be accepted for the selection, asked of the core rather than
/// repeated (feature 024, FR-012).
pub fn states(scene: &Scene, selection: &[ElementId]) -> Vec<LayoutActionState> {
    let state = |id: &str, verdict: Result<(), String>| LayoutActionState {
        id: id.to_string(),
        enabled: verdict.is_ok(),
        reason: verdict.err(),
    };
    let group = if selection.is_empty() {
        Err("A group needs at least one element — select some first.".to_string())
    } else {
        fairyflow_core::layout::group_ops(scene, selection, ElementId::new("group", 0), None)
            .map(|_| ())
            .map_err(|error| error.to_string())
    };
    // Wrapping takes any elements, children of a row in their slot.
    let wrap = if selection.is_empty() {
        Err("Select one or more elements.".to_string())
    } else {
        known(scene, selection)
    };
    let expand = if selection.is_empty() {
        Err("Select one or more elements.".to_string())
    } else {
        known(scene, selection).and_then(|()| {
            let all = selection.iter().all(|id| {
                scene
                    .element(id)
                    .is_some_and(|e| fairyflow_core::layout::can_expand(e.kind()))
            });
            if !all {
                return Err("Only rectangles, ellipses, images and groups can expand.".to_string());
            }
            if let Some(name) = selection
                .iter()
                .find_map(|id| fairyflow_core::op::component_above(scene, id, false))
            {
                return Err(fairyflow_core::OpError::InsideComponent(name).to_string());
            }
            // A row or column sets its children's positions, so they cannot be placed.
            let in_run = selection.iter().any(|id| {
                scene
                    .locate(id)
                    .and_then(|(parent, _)| parent)
                    .is_some_and(|parent| parent.kind().lays_out())
            });
            if in_run {
                return Err("In a row or column, use stretch across instead.".to_string());
            }
            Ok(())
        })
    };
    vec![
        state("group", group),
        state("wrap_column", wrap.clone()),
        state("wrap_row", wrap),
        state("expand", expand),
    ]
}

/// The console text for a layout action.
pub fn command(
    scene: &Scene,
    resolved: &ResolvedScene,
    action: &LayoutAction,
) -> Result<String, String> {
    match action {
        LayoutAction::Wrap { ids, direction } => {
            let ids = parse_ids(ids)?;
            known(scene, &ids)?;
            if ids.is_empty() {
                return Err("Select one or more elements.".to_string());
            }
            let (constructor, row) = match direction.as_str() {
                "row" => ("Row", true),
                "column" => ("Column", false),
                _ => return Err(format!("unknown direction {direction}")),
            };
            let (ordered, gap) = wrap_order(resolved, &ids, row);
            let mut arguments: Vec<String> = ordered.iter().map(ToString::to_string).collect();
            if gap > 0.0 {
                arguments.push(format!("gap={}", number(gap)));
            }
            Ok(format!("{constructor}({})", arguments.join(", ")))
        }
        LayoutAction::Group { ids } => {
            let ids = parse_ids(ids)?;
            known(scene, &ids)?;
            let names: Vec<String> = ids.iter().map(ToString::to_string).collect();
            Ok(format!("Group({})", names.join(", ")))
        }
        LayoutAction::Expand { ids } => {
            let ids = parse_ids(ids)?;
            known(scene, &ids)?;
            if ids.is_empty() {
                return Err("Select one or more elements.".to_string());
            }
            Ok(format!("{}.expand()", collection(&ids)))
        }
        LayoutAction::InsertRun { direction } => match direction.as_str() {
            "column" => Ok("Column()".to_string()),
            "row" => Ok("Row()".to_string()),
            _ => Err(format!("unknown direction {direction}")),
        },
        LayoutAction::Component { .. } => {
            Err("the Component command is built by the session".to_string())
        }
        LayoutAction::AddItem { group } => {
            let group = ElementId::parse(group).map_err(|_| format!("unknown element {group}"))?;
            known(scene, std::slice::from_ref(&group))?;
            Ok(format!("{group}.add_item()"))
        }
        LayoutAction::Grid {
            targets,
            source,
            cols,
            rows,
            gap,
            cell,
            at,
            order,
            by,
            group,
        } => {
            let ids = parse_ids(targets)?;
            known(scene, &ids)?;
            let first = match source.as_str() {
                "copies" => match ids.as_slice() {
                    [one] => one.to_string(),
                    _ => return Err("Copies need exactly one element.".to_string()),
                },
                "selection" => {
                    if ids.is_empty() {
                        return Err("Select the elements to arrange.".to_string());
                    }
                    collection(&ids)
                }
                _ => return Err(format!("unknown source {source}")),
            };
            if *cols < 1 || *rows < 1 {
                return Err("A grid needs at least one row and one column.".to_string());
            }
            let finite = |v: f64| v.is_finite();
            if !gap.iter().copied().all(finite) || !at.iter().copied().all(finite) {
                return Err("The grid's numbers must be finite.".to_string());
            }
            let mut arguments = vec![first, cols.to_string(), rows.to_string()];
            if gap[0] == gap[1] {
                if gap[0] != 0.0 {
                    arguments.push(format!("gap={}", number(gap[0])));
                }
            } else {
                arguments.push(format!("gap={}", pair(gap[0], gap[1])));
            }
            arguments.push(format!("at={}", pair(at[0], at[1])));
            if let Some([w, h]) = cell {
                arguments.push(format!("cell={}", pair(*w, *h)));
            }
            match order.as_str() {
                "rows" => {}
                "columns" => arguments.push(format!("order={}", literal(order))),
                _ => return Err(format!("unknown order {order}")),
            }
            match by.as_str() {
                "position" => {}
                "id" => arguments.push(format!("by={}", literal(by))),
                _ => return Err(format!("unknown order {by}")),
            }
            if *group {
                arguments.push("group=True".to_string());
            }
            Ok(format!("grid({})", arguments.join(", ")))
        }
        LayoutAction::Stagger {
            ids,
            start,
            order,
            fade,
            cues,
        } => {
            let ids = parse_ids(ids)?;
            known(scene, &ids)?;
            if ids.len() < 2 {
                return Err("Select two or more elements.".to_string());
            }
            if !matches!(order.as_str(), "top" | "left" | "id") {
                return Err(format!("unknown order {order}"));
            }
            let mut arguments = vec![
                format!("start={start}"),
                format!("order={}", literal(order)),
            ];
            if *fade {
                arguments.push("fade=0.3".to_string());
            }
            if *cues {
                arguments.push("cues=True".to_string());
            }
            Ok(format!(
                "{}.stagger_births({})",
                collection(&ids),
                arguments.join(", ")
            ))
        }
    }
}

/// How many rows a grid of a selection adds beyond `rows` (spec edge case).
pub fn extra_rows(action: &LayoutAction) -> u32 {
    match action {
        LayoutAction::Grid {
            targets,
            source,
            cols,
            rows,
            ..
        } if source == "selection" && *cols > 0 => {
            let needed = (targets.len() as u32).div_ceil(*cols);
            needed.saturating_sub(*rows)
        }
        _ => 0,
    }
}

/// Echo of a single element target, for the drop and reorder commands.
pub fn target(id: &ElementId) -> String {
    echo::target(std::slice::from_ref(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairyflow_core::expr::Expr;
    use fairyflow_core::{Color, Coord, Element, ElementKind, Placement, Rect, SceneId, Value};

    #[test]
    fn a_position_binding_is_what_joining_a_row_removes() {
        let rect = |n: u64| {
            Element::new(
                ElementId::new("rect", n),
                Placement::at(Coord::ZERO, Coord::ZERO),
                ElementKind::Rect(Rect::new(
                    (Coord::from_pixels(10), Coord::from_pixels(10)),
                    Color::from_rgba8(1, 2, 3, 255),
                    None,
                    Coord::ZERO,
                )),
            )
        };
        let bound = rect(2).with_expr(
            PropKey::Pos,
            Expr::parse("rect1.center", PropKey::Pos)
                .unwrap()
                .with_fallback(Value::Point(Coord::ZERO, Coord::ZERO)),
        );
        let scene = Scene::new(
            SceneId::parse("s").unwrap(),
            "s".to_string(),
            vec![rect(1), bound],
        );
        assert!(!relation_notice_targets(
            &scene,
            &[ElementId::new("rect", 1)]
        ));
        assert!(relation_notice_targets(
            &scene,
            &[ElementId::new("rect", 2)]
        ));
    }
}
