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
            other => return Err(format!("no migration from version {other}")),
        }
        version += 1;
    }
    if let Some(object) = value.as_object_mut() {
        object.insert("schema_version".to_string(), SCHEMA_VERSION.into());
    }
    Ok(())
}
