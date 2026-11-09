//! Formats GUI edits as equivalent console commands.

use ff2_core::{Coord, ElementId, Rect};

/// The expression naming these elements of the current scene.
pub fn target(ids: &[ElementId]) -> String {
    match ids {
        [one] => one.to_string(),
        many => {
            let quoted: Vec<String> = many.iter().map(|id| format!("\"{id}\"")).collect();
            format!("scene.pick({})", quoted.join(", "))
        }
    }
}

pub fn move_elements(ids: &[ElementId], dx: Coord, dy: Coord) -> String {
    format!("{}.move({dx}, {dy})", target(ids))
}

/// Fixing a related element in place, in slide coordinates.
pub fn place(id: &ElementId, x: Coord, y: Coord) -> String {
    format!("{id}.place({x}, {y})")
}

pub fn draw(x: Coord, y: Coord, rect: &Rect) -> String {
    format!("Rect(x={x}, y={y}, w={}, h={})", rect.w(), rect.h())
}

pub fn rename_element(id: &ElementId, name: Option<&str>) -> String {
    match name {
        Some(name) => format!("{id}.name = \"{name}\""),
        None => format!("{id}.name = None"),
    }
}

pub fn add_scene(name: &str) -> String {
    format!("project.add_scene(\"{name}\")")
}

fn scene(name: &str) -> String {
    format!("project.scenes[\"{name}\"]")
}

pub fn duplicate_scene(source: &str, name: &str, with_history: bool) -> String {
    let history = if with_history { ", history=True" } else { "" };
    format!("{}.duplicate(\"{name}\"{history})", scene(source))
}

pub fn rename_scene(old: &str, new: &str) -> String {
    format!("{}.name = \"{new}\"", scene(old))
}

pub fn move_scene(name: &str, index: usize) -> String {
    format!("{}.move_to({index})", scene(name))
}

pub fn delete_scene(name: &str) -> String {
    format!("{}.delete()", scene(name))
}
