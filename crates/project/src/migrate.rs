//! Stepwise schema migration, from version N to N+1.
//!
//! Version 0 was never released. It exists so the migration path is exercised
//! before a real older version does: its scene files call `elements` `items`.

use ff2_core::format::SCHEMA_VERSION;
use serde_json::Value;

/// Brings a parsed scene file to the current version.
pub fn migrate_scene(value: &mut Value, mut version: u32) -> Result<(), String> {
    while version < SCHEMA_VERSION {
        match version {
            0 => {
                let object = value.as_object_mut().ok_or("scene is not an object")?;
                let items = object
                    .remove("items")
                    .ok_or("version 0 scene has no items")?;
                object.insert("elements".to_string(), items);
            }
            // Version 2 only added element kinds and relative placement.
            1 => {}
            // Version 3 only added segments, lifetimes and keyframes.
            2 => {}
            // Version 4 merged stacks into groups with a direction.
            3 => {
                let object = value.as_object_mut().ok_or("scene is not an object")?;
                if let Some(Value::Array(elements)) = object.get_mut("elements") {
                    for element in elements {
                        stacks_to_groups(element)?;
                    }
                }
            }
            other => return Err(format!("no migration from version {other}")),
        }
        version += 1;
    }
    if let Some(object) = value.as_object_mut() {
        object.insert("schema_version".to_string(), SCHEMA_VERSION.into());
    }
    Ok(())
}

/// Rewrites a version 3 stack, and any inside it, as a group with a direction.
fn stacks_to_groups(element: &mut Value) -> Result<(), String> {
    let object = element.as_object_mut().ok_or("element is not an object")?;
    if object.get("kind").and_then(Value::as_str) == Some("stack") {
        object.insert("kind".to_string(), "group".into());
        let row = object.get("direction").and_then(Value::as_str) == Some("row");
        let cross = match object.remove("align").as_ref().and_then(Value::as_str) {
            Some("center") => Some(0.5),
            Some("end") => Some(1.0),
            Some("start") | None => Some(0.0),
            Some(other) => return Err(format!("unknown stack alignment {other}")),
        };
        if let Some(cross) = cross.filter(|c| *c != 0.5) {
            let pair = if row { [0.5, cross] } else { [cross, 0.5] };
            object.insert("align".to_string(), serde_json::json!(pair));
        }
        if object.get("gap").and_then(Value::as_f64) == Some(0.0) {
            object.remove("gap");
        }
        if object.get("reserve").and_then(Value::as_bool) == Some(true) {
            object.remove("reserve");
        }
    }
    if let Some(Value::Array(children)) = object.get_mut("children") {
        for child in children {
            stacks_to_groups(child)?;
        }
    }
    Ok(())
}
