//! Formats GUI edits as equivalent console commands.

use ff2_core::{Coord, Direction, ElementId, Lifetime, Rect};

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

/// Putting elements into a new group, row or column.
#[allow(dead_code)] // For the GUI's grouping actions (feature 010), which echo through it.
pub fn group(direction: Option<Direction>, ids: &[ElementId]) -> String {
    let constructor = match direction {
        Some(Direction::Row) => "Row",
        Some(Direction::Column) => "Column",
        None => "Group",
    };
    let names: Vec<String> = ids.iter().map(ElementId::to_string).collect();
    format!("{constructor}({})", names.join(", "))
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

pub fn rename_cue(index: usize, name: Option<&str>) -> String {
    match name {
        Some(name) => format!("scene.segments[{index}].cue = \"{name}\""),
        None => format!("scene.segments[{index}].cue = None"),
    }
}

pub fn delete_cue(index: usize) -> String {
    format!("scene.segments[{index}].delete_cue()")
}

/// Fixed changes to a lifetime, with numbers as the console counts them.
pub fn lifetime(
    id: &ElementId,
    old: &Lifetime,
    new: &Lifetime,
    from: Option<u32>,
    to: Option<u32>,
) -> String {
    let number = |index: Option<u32>| index.map_or("None".to_string(), |i| (i + 1).to_string());
    let mut lines = Vec::new();
    if old.from != new.from {
        lines.push(format!("{id}.born = {}", number(from)));
    }
    if old.to != new.to {
        lines.push(format!("{id}.dies = {}", number(to)));
    }
    lines.join("\n")
}

pub fn born_here(ids: &[ElementId], fade: bool) -> String {
    let argument = if fade { "" } else { "fade=None" };
    format!("{}.born_here({argument})", target(ids))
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

/// Opening an image in its program.
pub fn edit(id: &ElementId) -> String {
    format!("{id}.edit()")
}

/// Creating a drawing from the dialog, centered on the slide.
pub fn new_drawing(name: Option<&str>, w: f64, h: f64) -> String {
    let size = format!(
        "w={}, h={}",
        Coord::from_f64(w).unwrap_or_default(),
        Coord::from_f64(h).unwrap_or_default()
    );
    match name {
        Some(name) => format!("Drawing(\"{name}\", {size})"),
        None => format!("Drawing({size})"),
    }
}

#[cfg(test)]
mod group_tests {
    use super::*;

    #[test]
    fn groups_echo_as_their_constructor() {
        let ids = [ElementId::new("rect", 1), ElementId::new("text", 2)];
        assert_eq!(group(None, &ids), "Group(rect1, text2)");
        assert_eq!(group(Some(Direction::Row), &ids), "Row(rect1, text2)");
        assert_eq!(group(Some(Direction::Column), &ids), "Column(rect1, text2)");
    }
}
