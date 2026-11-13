//! Stepwise schema migration, from version N to N+1.
//!
//! Version 0 was never released. It exists so the migration path is exercised
//! before a real older version does: its scene files call `elements` `items`.

use ff2_core::format::SCHEMA_VERSION;
use ff2_core::model::{
    BUILTIN_CODE_FONT, BUILTIN_CODE_SIZE, BUILTIN_TEXT_COLOR, BUILTIN_TEXT_FONT, BUILTIN_TEXT_SIZE,
    BUILTIN_THEME, BUILTIN_WEIGHT, Defaults, theme_foreground,
};
use serde_json::Value;
use toml_edit::{DocumentMut, Item, Table};

/// Brings a parsed scene file to the current version. `defaults` are the project's defaults
/// (from a manifest already migrated), which older text and code elements fell back to.
pub fn migrate_scene(
    value: &mut Value,
    mut version: u32,
    defaults: &Defaults,
) -> Result<(), String> {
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
            // Version 5 merged lines and arrows into paths (feature 012).
            4 => {
                let object = value.as_object_mut().ok_or("scene is not an object")?;
                if let Some(Value::Array(elements)) = object.get_mut("elements") {
                    for element in elements {
                        lines_and_arrows_to_paths(element)?;
                    }
                }
            }
            // Version 6 gives every text and code element its own complete style (feature 015).
            5 => {
                let object = value.as_object_mut().ok_or("scene is not an object")?;
                if let Some(Value::Array(elements)) = object.get_mut("elements") {
                    for element in elements {
                        bake_text_style(element, defaults)?;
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

/// Rewrites a version 4 line or arrow, and any inside a group, as a path. Only names change:
/// every value is kept, so the evaluator draws the same picture (research R-03).
fn lines_and_arrows_to_paths(element: &mut Value) -> Result<(), String> {
    let object = element.as_object_mut().ok_or("element is not an object")?;
    match object.get("kind").and_then(Value::as_str) {
        Some("line") => {
            let dx = object.remove("dx").unwrap_or_else(|| 0.into());
            let dy = object.remove("dy").unwrap_or_else(|| 0.into());
            object.insert("kind".to_string(), "path".into());
            object.insert(
                "shape".to_string(),
                serde_json::json!({
                    "closed": false,
                    "nodes": [{"x": 0, "y": 0}, {"x": dx, "y": dy}],
                }),
            );
        }
        Some("arrow") => {
            object.insert("kind".to_string(), "path".into());
            let body = object.remove("body").ok_or("an arrow has no body")?;
            object.insert("shape".to_string(), body);
        }
        _ => {}
    }
    if let Some(Value::Array(children)) = object.get_mut("children") {
        for child in children {
            lines_and_arrows_to_paths(child)?;
        }
    }
    Ok(())
}

/// Fills a schema 5 text or code element's missing style with what it rendered with: its own
/// value, else the project default, else the built-in value; then its children.
fn bake_text_style(element: &mut Value, defaults: &Defaults) -> Result<(), String> {
    let object = element.as_object_mut().ok_or("element is not an object")?;
    let kind = object
        .get("kind")
        .and_then(Value::as_str)
        .map(str::to_string);
    let mut fill = |key: &str, value: Value| {
        if !object.contains_key(key) {
            object.insert(key.to_string(), value);
        }
    };
    match kind.as_deref() {
        Some("text") => {
            let d = &defaults.text;
            fill(
                "font",
                d.font
                    .clone()
                    .unwrap_or_else(|| BUILTIN_TEXT_FONT.into())
                    .into(),
            );
            fill(
                "size",
                size(d.size.map(|s| s.to_f64()).unwrap_or(BUILTIN_TEXT_SIZE)),
            );
            fill("weight", BUILTIN_WEIGHT.into());
            fill("italic", false.into());
            let color = d
                .color
                .as_ref()
                .map_or_else(|| BUILTIN_TEXT_COLOR.to_string(), ToString::to_string);
            fill("color", color.into());
        }
        Some("code") => {
            let d = &defaults.code;
            let theme = object
                .get("theme")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| d.theme.clone())
                .unwrap_or_else(|| BUILTIN_THEME.into());
            let mut fill = |key: &str, value: Value| {
                if !object.contains_key(key) {
                    object.insert(key.to_string(), value);
                }
            };
            fill("theme", theme.clone().into());
            fill(
                "font",
                d.font
                    .clone()
                    .unwrap_or_else(|| BUILTIN_CODE_FONT.into())
                    .into(),
            );
            fill("size", size(BUILTIN_CODE_SIZE));
            fill("weight", BUILTIN_WEIGHT.into());
            fill("italic", false.into());
            // Plain-text code was drawn in its theme's foreground.
            fill("color", theme_foreground(&theme).to_string().into());
        }
        _ => {}
    }
    if let Some(Value::Array(children)) = object.get_mut("children") {
        for child in children {
            bake_text_style(child, defaults)?;
        }
    }
    Ok(())
}

fn size(value: f64) -> Value {
    if value.fract() == 0.0 {
        (value as i64).into()
    } else {
        value.into()
    }
}

/// Brings a manifest to the current layout in place, keeping comments with the keys they belong
/// to. Version 6 moves the text defaults into `[defaults.text]` and `[defaults.code]`, and
/// `font_paths` into `[defaults.fonts] paths` (feature 015).
pub fn migrate_manifest(document: &mut DocumentMut, version: u32) {
    if version >= 6 {
        return;
    }
    let paths = document.remove_entry("font_paths");
    let moves: [(&str, &str, &str); 5] = [
        ("font", "text", "font"),
        ("text_size", "text", "size"),
        ("text_color", "text", "color"),
        ("code_font", "code", "font"),
        ("syntax_theme", "code", "theme"),
    ];
    let defaults = document["defaults"].or_insert(toml_edit::table());
    let Some(defaults) = defaults.as_table_mut() else {
        return;
    };
    for (old, table, new) in moves {
        let Some((key, item)) = defaults.remove_entry(old) else {
            continue;
        };
        let target = sub_table(defaults, table);
        let mut key = key.clone();
        key = toml_edit::Key::new(new).with_leaf_decor(key.leaf_decor().clone());
        target.insert_formatted(&key, item);
    }
    if let Some((key, item)) = paths {
        let target = sub_table(defaults, "fonts");
        let key = toml_edit::Key::new("paths").with_leaf_decor(key.leaf_decor().clone());
        target.insert_formatted(&key, item);
    }
}

fn sub_table<'a>(defaults: &'a mut Table, name: &str) -> &'a mut Table {
    if !defaults.get(name).is_some_and(Item::is_table) {
        defaults.insert(name, toml_edit::table());
    }
    defaults[name].as_table_mut().expect("just made a table")
}
