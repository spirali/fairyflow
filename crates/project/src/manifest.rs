//! `project.toml`. Edits keep the user's comments, ordering and formatting.

use fairyflow_core::format::SCHEMA_VERSION;
use fairyflow_core::ids::is_valid_element_name;
use fairyflow_core::model::{FontSettings, GENERIC_FAMILIES};
use fairyflow_core::{
    Color, ColorRef, ConstValue, Coord, Document, Ease, Ratio, SceneId, Settings, Style,
};
use serde_json::Value as Json;
use std::collections::{BTreeMap, HashMap};
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, TableLike, Value, value};

/// The values read from a manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestData {
    pub schema_version: u32,
    pub settings: Settings,
    pub scene_names: Vec<String>,
    /// Values that could not be used; each fell back on its own (feature 015).
    pub problems: Vec<String>,
}

/// The manifest as text structure, with each scene entry tied to its scene.
pub struct Manifest {
    document: DocumentMut,
    entries: Vec<(SceneId, Value)>,
    /// Entries of removed scenes, so an undo restores them with their comments.
    removed: HashMap<SceneId, Value>,
    current: ManifestSettings,
}

#[derive(PartialEq, Eq)]
struct ManifestSettings {
    settings: Settings,
}

fn number(item: &Item) -> Option<f64> {
    item.as_float()
        .or_else(|| item.as_integer().map(|i| i as f64))
}

/// `[fonts]`: `paths`, and aliases from generic family names to fonts.
fn read_fonts(item: Option<&Item>, problems: &mut Vec<String>) -> Result<FontSettings, String> {
    let mut fonts = FontSettings::default();
    let Some(item) = item else {
        return Ok(fonts);
    };
    let table = item.as_table_like().ok_or("fonts must be a table")?;
    for (key, item) in table.iter() {
        if key == "paths" {
            fonts.paths = string_list(item, "fonts.paths")?;
        } else if !GENERIC_FAMILIES.contains(&key) {
            problems.push(format!(
                "fonts: \"{key}\" is not a generic font family; use one of {}",
                GENERIC_FAMILIES.join(", ")
            ));
        } else {
            match item.as_str() {
                Some(font) if !font.trim().is_empty() => {
                    fonts.aliases.insert(key.to_string(), font.to_string());
                }
                _ => problems.push(format!("fonts.{key} must name a font")),
            }
        }
    }
    Ok(fonts)
}

/// A list of numbers of 0 or more, as a dash pattern.
fn lengths(item: &toml_edit::Value) -> Option<Vec<Coord>> {
    item.as_array()?
        .iter()
        .map(|v| {
            let n = v.as_float().or_else(|| v.as_integer().map(|i| i as f64))?;
            Coord::from_f64(n).ok().filter(|n| *n >= Coord::ZERO)
        })
        .collect()
}

/// The value of a `[constants]` entry. Its type comes only from how it is written: a number,
/// bool or string is itself, and any other type is a table naming it (FR-017a).
fn constant_from(item: &Item) -> Result<ConstValue, String> {
    let unusable = || format!("{} is not a constant", item.to_string().trim());
    if let Some(b) = item.as_bool() {
        return Ok(ConstValue::Bool(b));
    }
    if let Some(n) = number(item) {
        return Ratio::from_f64(n)
            .map(ConstValue::Number)
            .map_err(|_| "is out of range".to_string());
    }
    if let Some(text) = item.as_str() {
        return Ok(ConstValue::Str(text.to_string()));
    }
    const FORMS: &str = "write { point = [...] } or { dash = [...] }";
    if item.as_array().is_some() {
        return Err(FORMS.to_string());
    }
    let table = item.as_table_like().ok_or_else(unusable)?;
    if let Some((key, _)) = table
        .iter()
        .find(|(key, _)| !["color", "point", "dash"].contains(key))
    {
        return Err(format!("unknown key \"{key}\""));
    }
    let mut entries = table.iter();
    let (Some((kind, value)), None) = (entries.next(), entries.next()) else {
        return Err("write one of color, point or dash".to_string());
    };
    let value = value.as_value().ok_or_else(unusable)?;
    match kind {
        "color" => value
            .as_str()
            .and_then(|text| Color::parse(text).ok())
            .map(ConstValue::Color)
            .ok_or_else(|| format!("{} is not a color", value.to_string().trim())),
        "point" => {
            let pair = value.as_array().filter(|a| a.len() == 2);
            let part = |i: usize| {
                let v = pair?.get(i)?;
                let n = v.as_float().or_else(|| v.as_integer().map(|v| v as f64))?;
                Coord::from_f64(n).ok()
            };
            match (part(0), part(1)) {
                (Some(x), Some(y)) => Ok(ConstValue::Point(x, y)),
                _ => Err("a point is two numbers".to_string()),
            }
        }
        _ => lengths(value)
            .map(ConstValue::Dash)
            .ok_or_else(|| "a dash pattern is a list of numbers of 0 or more".to_string()),
    }
}

/// `[constants]`, in file order. A bad entry is a problem and is skipped.
fn read_constants(
    item: Option<&Item>,
    problems: &mut Vec<String>,
) -> Result<Vec<(String, ConstValue)>, String> {
    let Some(item) = item else {
        return Ok(Vec::new());
    };
    let table = item.as_table_like().ok_or("constants must be a table")?;
    let mut constants: Vec<(String, ConstValue)> = Vec::new();
    for (name, value) in table.iter() {
        // Color fields take names and colors alike, so a constant is never named like a color.
        let problem = if name == "none" || Color::parse(name).is_ok() {
            Some(format!("constants: \"{name}\" is a color name"))
        } else if !is_valid_element_name(name) {
            Some(format!("constants: \"{name}\" is not a valid name"))
        } else {
            match constant_from(value) {
                Ok(constant) => {
                    constants.push((name.to_string(), constant));
                    None
                }
                Err(reason) => Some(format!("constants.{name}: {reason}")),
            }
        };
        problems.extend(problem);
    }
    Ok(constants)
}

/// A TOML value in the form scene files write properties.
fn json_of(value: &toml_edit::Value) -> Option<Json> {
    Some(match value {
        Value::String(s) => Json::from(s.value().as_str()),
        Value::Integer(n) => Json::from(*n.value()),
        Value::Float(n) => Json::from(*n.value()),
        Value::Boolean(b) => Json::from(*b.value()),
        Value::Array(array) => Json::Array(array.iter().map(json_of).collect::<Option<_>>()?),
        // A gradient fill (feature 033): `{ linear = { angle = …, stops = […] } }`.
        Value::InlineTable(table) => Json::Object(
            table
                .iter()
                .map(|(key, value)| Some((key.to_string(), json_of(value)?)))
                .collect::<Option<_>>()?,
        ),
        Value::Datetime(_) => return None,
    })
}

/// The `[styles.<name>]` tables, in file order. A bad key is a problem and is skipped; names of
/// constants are kept, and checked with the whole of the settings.
fn read_styles(
    item: Option<&Item>,
    problems: &mut Vec<String>,
) -> Result<Vec<(String, Style)>, String> {
    let Some(item) = item else {
        return Ok(Vec::new());
    };
    let table = item.as_table_like().ok_or("styles must be a table")?;
    let mut styles = Vec::new();
    for (name, item) in table.iter() {
        // The built-in styles have names that elements cannot take.
        if !fairyflow_core::style::is_builtin(name) && !is_valid_element_name(name) {
            problems.push(format!("styles: \"{name}\" is not a valid name"));
            continue;
        }
        let Some(entries) = item.as_table_like() else {
            problems.push(format!("styles.{name}: not a table"));
            continue;
        };
        let mut style = Style::default();
        for (key, item) in entries.iter() {
            if key == "base" {
                match item.as_str() {
                    Some(base) => style.base = Some(base.to_string()),
                    None => problems.push(format!("styles.{name}.base: write a style's name")),
                }
                continue;
            }
            if fairyflow_core::style::property_name(key).is_none() {
                problems.push(format!("styles.{name}.{key}: not a style property"));
                continue;
            }
            let Some(value) = item.as_value().and_then(json_of) else {
                problems.push(format!("styles.{name}.{key}: not a value it can take"));
                continue;
            };
            if let Err(error) = style.props.set(key, value) {
                problems.push(format!("styles.{name}.{error}"));
            }
        }
        styles.push((name.to_string(), style));
    }
    Ok(styles)
}

fn string_list(item: &Item, key: &str) -> Result<Vec<String>, String> {
    item.as_array()
        .ok_or_else(|| format!("{key} must be a list"))?
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_string)
                .ok_or_else(|| format!("{key} must be strings"))
        })
        .collect()
}

/// The slide background: a color, or a color constant's name.
fn read_background(item: Option<&Item>, fallback: ColorRef) -> Result<ColorRef, String> {
    match item {
        None => Ok(fallback),
        Some(item) => item
            .as_str()
            .ok_or_else(|| "background must be a color string".to_string())
            .and_then(|text| ColorRef::parse(text).map_err(|e| format!("background: {e}"))),
    }
}

fn read_transition_ms(item: Option<&Item>, fallback: u32) -> Result<u32, String> {
    match item {
        None => Ok(fallback),
        Some(item) => item
            .as_integer()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| "transition_ms must be a whole number of milliseconds".to_string()),
    }
}

fn read_transition_ease(item: Option<&Item>, fallback: Ease) -> Result<Ease, String> {
    match item {
        None => Ok(fallback),
        Some(item) => item
            .as_str()
            .and_then(|text| serde_json::from_value(Json::from(text)).ok())
            .ok_or_else(|| format!("{} is not a known easing", item.to_string().trim())),
    }
}

/// The `[editors]` table: a program, or a program and its arguments, per extension.
fn read_editors(item: Option<&Item>) -> Result<BTreeMap<String, Vec<String>>, String> {
    let Some(item) = item else {
        return Ok(BTreeMap::new());
    };
    let table = item.as_table_like().ok_or("editors must be a table")?;
    let mut editors = BTreeMap::new();
    for (key, value) in table.iter() {
        let extension = fairyflow_core::model::normalize_extension(key)
            .ok_or_else(|| format!("editors: \"{key}\" is not a file extension"))?;
        let program: Vec<String> = match value.as_value() {
            Some(Value::String(s)) => vec![s.value().clone()],
            Some(Value::Array(array)) => array
                .iter()
                .map(|v| v.as_str().map(str::to_string))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| format!("editors.{key} must be a list of strings"))?,
            _ => return Err(format!("editors.{key} must be a program or a list")),
        };
        if program.is_empty() || program[0].is_empty() {
            return Err(format!("editors.{key} must name a program"));
        }
        editors.insert(extension, program);
    }
    Ok(editors)
}

fn write_editors(document: &mut DocumentMut, editors: &BTreeMap<String, Vec<String>>) {
    if editors.is_empty() {
        document.remove("editors");
        return;
    }
    if !document.contains_table("editors") {
        document["editors"] = Item::Table(Table::new());
    }
    let table = document["editors"]
        .as_table_mut()
        .expect("editors is a table");
    let stale: Vec<String> = table
        .iter()
        .map(|(k, _)| k.to_string())
        .filter(|k| !editors.contains_key(k))
        .collect();
    for key in stale {
        table.remove(&key);
    }
    for (extension, program) in editors {
        let item = match program.as_slice() {
            [one] => value(one.as_str()),
            many => value(many.iter().map(String::as_str).collect::<Array>()),
        };
        let unchanged = table
            .get(extension)
            .is_some_and(|old| old.to_string().trim() == item.to_string().trim());
        if !unchanged {
            table[extension.as_str()] = item;
        }
    }
}

fn read_positive(value: Option<&Value>) -> Result<u32, String> {
    let n = value
        .and_then(Value::as_integer)
        .ok_or("resolution must be two integers")?;
    u32::try_from(n)
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| "resolution must be positive".to_string())
}

/// Every fixed setting the manifest reader understands, as dotted paths. The new-project template
/// lists each of them, and a key outside this list (and outside `MANIFEST_FREE_TABLES`) is
/// reported as unknown.
pub const MANIFEST_OPTIONS: &[&str] = &[
    "schema_version",
    "resolution",
    "scenes",
    "background",
    "transition_ms",
    "transition_ease",
    "fonts.paths",
];

/// Tables whose keys are checked by their own readers: constants and styles, which the user
/// names, external editors, and fonts, whose keys are generic families.
pub const MANIFEST_FREE_TABLES: &[&str] = &["constants", "styles", "fonts", "editors"];

/// Tables of earlier schema versions, which styles and constants replaced.
const REPLACED_TABLES: [&str; 2] = ["defaults", "colors"];

/// Reports every key that is not a known setting. Loading is unaffected.
fn report_unknown_keys(document: &DocumentMut, problems: &mut Vec<String>) {
    for (key, _) in document.as_table().iter() {
        if REPLACED_TABLES.contains(&key) {
            problems.push(format!(
                "{key}: not a setting (styles replace it, see [styles])"
            ));
        } else if !MANIFEST_OPTIONS.contains(&key) && !MANIFEST_FREE_TABLES.contains(&key) {
            problems.push(format!("unknown setting \"{key}\""));
        }
    }
}

fn read_data(document: &DocumentMut) -> Result<ManifestData, String> {
    let version = document
        .get("schema_version")
        .and_then(Item::as_integer)
        .ok_or("schema_version is missing")?;
    let schema_version =
        u32::try_from(version).map_err(|_| "schema_version is out of range".to_string())?;

    let resolution = document
        .get("resolution")
        .and_then(Item::as_array)
        .ok_or("resolution is missing")?;
    if resolution.len() != 2 {
        return Err("resolution must be two integers".to_string());
    }
    let resolution = (
        read_positive(resolution.get(0))?,
        read_positive(resolution.get(1))?,
    );

    let scenes = document
        .get("scenes")
        .and_then(Item::as_array)
        .ok_or("scenes is missing")?;
    let scene_names = scenes
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_string)
                .ok_or_else(|| "scenes must be strings".to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;

    let mut problems = Vec::new();
    report_unknown_keys(document, &mut problems);
    let fallback = Settings::default();
    let settings = Settings {
        resolution,
        background: read_background(document.get("background"), fallback.background)?,
        transition_ms: read_transition_ms(document.get("transition_ms"), fallback.transition_ms)?,
        transition_ease: read_transition_ease(
            document.get("transition_ease"),
            fallback.transition_ease,
        )?,
        fonts: read_fonts(document.get("fonts"), &mut problems)?,
        constants: read_constants(document.get("constants"), &mut problems)?,
        styles: read_styles(document.get("styles"), &mut problems)?,
        editors: read_editors(document.get("editors"))?,
    };
    problems.extend(fairyflow_core::style::problems(&settings));
    Ok(ManifestData {
        schema_version,
        settings,
        scene_names,
        problems,
    })
}

/// Parses manifest text without tying it to scenes.
pub fn parse(text: &str) -> Result<(DocumentMut, ManifestData), String> {
    let document: DocumentMut = text.parse().map_err(|e| format!("{e}"))?;
    let data = read_data(&document)?;
    Ok((document, data))
}

impl Manifest {
    /// Ties a parsed manifest to the loaded scenes, given in manifest order.
    pub fn bind(document: DocumentMut, data: &ManifestData, scenes: &[SceneId]) -> Manifest {
        let array = document["scenes"].as_array().expect("validated by parse");
        let entries = scenes.iter().cloned().zip(array.iter().cloned()).collect();
        Manifest {
            document,
            entries,
            removed: HashMap::new(),
            current: ManifestSettings {
                settings: data.settings.clone(),
            },
        }
    }

    pub fn text(&self) -> String {
        self.document.to_string()
    }

    fn update_scenes(&mut self, doc: &Document) {
        let mut remaining = std::mem::take(&mut self.entries);
        let mut entries = Vec::with_capacity(doc.scenes().len());
        for scene in doc.scenes() {
            let existing = remaining
                .iter()
                .position(|(id, _)| id == scene.id())
                .map(|i| remaining.remove(i).1)
                .or_else(|| self.removed.remove(scene.id()));
            let entry = match existing {
                Some(entry) if entry.as_str() == Some(scene.name()) => entry,
                Some(entry) => {
                    let mut renamed = Value::from(scene.name());
                    *renamed.decor_mut() = entry.decor().clone();
                    renamed
                }
                None => Value::from(scene.name()),
            };
            entries.push((scene.id().clone(), entry));
        }
        self.removed.extend(remaining);

        let array = self.document["scenes"]
            .as_array_mut()
            .expect("validated by parse");
        let unchanged = array.len() == entries.len()
            && array.iter().zip(&entries).all(|(a, (_, b))| {
                a.as_str() == b.as_str() && a.decor().prefix() == b.decor().prefix()
            });
        if !unchanged {
            // On one line, spacing belongs to the position rather than the item.
            let one_line = !entries.iter().any(|(_, entry)| {
                entry
                    .decor()
                    .prefix()
                    .and_then(|p| p.as_str())
                    .is_some_and(|p| p.contains('\n'))
            });
            if one_line {
                for (index, (_, entry)) in entries.iter_mut().enumerate() {
                    entry
                        .decor_mut()
                        .set_prefix(if index == 0 { "" } else { " " });
                    entry.decor_mut().set_suffix("");
                }
            }
            array.clear();
            for (_, entry) in &entries {
                array.push_formatted(entry.clone());
            }
        }
        self.entries = entries;
    }

    fn update_settings(&mut self, settings: &Settings) {
        let old = &self.current.settings;
        let (width, height) = settings.resolution;
        if old.resolution != settings.resolution {
            let mut array = Array::new();
            array.push(i64::from(width));
            array.push(i64::from(height));
            self.document["resolution"] = value(array);
        }
        let root = self.document.as_table_mut();
        if old.background != settings.background {
            set_kept(
                root,
                "background",
                Some(value(settings.background.to_string())),
            );
        }
        if old.transition_ms != settings.transition_ms {
            let item = value(i64::from(settings.transition_ms));
            set_kept(root, "transition_ms", Some(item));
        }
        if old.transition_ease != settings.transition_ease {
            let name = serde_json::to_value(settings.transition_ease)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default();
            set_kept(root, "transition_ease", Some(value(name)));
        }
        if old.fonts != settings.fonts {
            write_fonts(&mut self.document, &settings.fonts);
        }
        if old.constants != settings.constants {
            write_constants(&mut self.document, &old.constants, &settings.constants);
        }
        if old.styles != settings.styles {
            write_styles(&mut self.document, &old.styles, &settings.styles);
        }
        if old.editors != settings.editors {
            write_editors(&mut self.document, &settings.editors);
        }
        self.current.settings = settings.clone();
    }

    /// Brings the manifest up to date with `doc` and returns its text.
    pub fn update(&mut self, doc: &Document) -> String {
        self.update_scenes(doc);
        self.update_settings(doc.settings());
        self.text()
    }
}

fn number_item(coord: Coord) -> Item {
    if coord.hundredths() % 100 == 0 {
        value(i64::from(coord.hundredths() / 100))
    } else {
        value(coord.to_f64())
    }
}

/// A value's text without its comments and spacing.
fn bare(item: &Item) -> String {
    match item.as_value() {
        Some(value) => {
            let mut value = value.clone();
            value.decor_mut().clear();
            value.to_string()
        }
        None => item.to_string().trim().to_string(),
    }
}

/// Sets `key` to `item`, or removes it for `None`, leaving an equal value (and its comment)
/// untouched.
fn set_kept(table: &mut Table, key: &str, item: Option<Item>) {
    match item {
        Some(item) => {
            let unchanged = table.get(key).is_some_and(|old| bare(old) == bare(&item));
            if !unchanged {
                // A changed value keeps the comment that followed it.
                let decor = table
                    .get(key)
                    .and_then(Item::as_value)
                    .map(|old| old.decor().clone());
                table[key] = item;
                if let (Some(decor), Some(new)) = (decor, table[key].as_value_mut()) {
                    *new.decor_mut() = decor;
                }
            }
        }
        None => {
            table.remove(key);
        }
    }
}

fn write_fonts(document: &mut DocumentMut, fonts: &FontSettings) {
    if !document.get("fonts").is_some_and(Item::is_table_like) {
        document["fonts"] = toml_edit::table();
    }
    let Some(table) = document["fonts"].as_table_mut() else {
        return;
    };
    let paths: Array = fonts.paths.iter().map(String::as_str).collect();
    set_kept(table, "paths", Some(value(paths)));
    let stale: Vec<String> = table
        .iter()
        .map(|(k, _)| k.to_string())
        .filter(|k| k != "paths" && !fonts.aliases.contains_key(k))
        .collect();
    for key in stale {
        table.remove(&key);
    }
    for (generic, font) in &fonts.aliases {
        set_kept(table, generic, Some(value(font.as_str())));
    }
}

fn number_array(lengths: &[Coord]) -> Array {
    lengths
        .iter()
        .filter_map(|l| number_item(*l).into_value().ok())
        .collect()
}

/// A constant as `[constants]` writes it: types other than numbers, bools and text are named.
fn constant_item(constant: &ConstValue) -> Item {
    let typed = |key: &str, item: Value| {
        let mut table = InlineTable::new();
        table.insert(key, item);
        value(table)
    };
    match constant {
        ConstValue::Number(n) => match n.ten_thousandths() {
            whole if whole % 10_000 == 0 => value(i64::from(whole / 10_000)),
            _ => value(n.to_f64()),
        },
        ConstValue::Bool(b) => value(*b),
        ConstValue::Str(s) => value(s.as_str()),
        ConstValue::Color(c) => typed("color", Value::from(c.to_string())),
        ConstValue::Point(x, y) => typed("point", Value::Array(number_array(&[*x, *y]))),
        ConstValue::Dash(lengths) => typed("dash", Value::Array(number_array(lengths))),
    }
}

/// Writes the constants that changed from `old` to `new`; entries the editor could not read
/// stay as written.
fn write_constants(
    document: &mut DocumentMut,
    old: &[(String, ConstValue)],
    new: &[(String, ConstValue)],
) {
    if !document.get("constants").is_some_and(Item::is_table_like) {
        if new.is_empty() {
            return;
        }
        document["constants"] = Item::Table(Table::new());
    }
    let Some(table) = document["constants"].as_table_like_mut() else {
        return;
    };
    for (name, _) in old {
        if !new.iter().any(|(n, _)| n == name) {
            table.remove(name);
        }
    }
    for (name, constant) in new {
        // A value that already reads as the same constant stays as written.
        let same = table
            .get(name)
            .and_then(|item| constant_from(item).ok())
            .as_ref()
            == Some(constant);
        if !same {
            table.insert(name, constant_item(constant));
        }
    }
    if table.is_empty() {
        document.remove("constants");
    }
}

/// A style property in the form `project.toml` writes it.
fn property_item(value: &Json) -> Option<Value> {
    Some(match value {
        Json::String(s) => Value::from(s.as_str()),
        Json::Bool(b) => Value::from(*b),
        Json::Number(n) => match n.as_i64() {
            Some(whole) => Value::from(whole),
            None => Value::from(n.as_f64()?),
        },
        Json::Array(items) => Value::Array(items.iter().filter_map(property_item).collect()),
        // A gradient fill (feature 033), as an inline table, keys in the order given.
        Json::Object(entries) => {
            let mut table = toml_edit::InlineTable::new();
            for (key, value) in entries {
                table.insert(key, property_item(value)?);
            }
            Value::InlineTable(table)
        }
        Json::Null => return None,
    })
}

/// A style's keys with their values, `base` first.
fn style_entries(style: &Style) -> Vec<(&'static str, Option<Value>)> {
    let base = style.base.as_deref().map(Value::from);
    std::iter::once(("base", base))
        .chain(fairyflow_core::style::PROPERTIES.into_iter().map(|name| {
            let item = style.props.get(name).as_ref().and_then(property_item);
            (name, item)
        }))
        .collect()
}

/// Writes the keys of a style that differ from `old`.
fn write_style(table: &mut dyn TableLike, old: &Style, new: &Style) {
    let before = style_entries(old);
    for ((key, item), (_, was)) in style_entries(new).into_iter().zip(before) {
        let unchanged = item.as_ref().map(Value::to_string) == was.as_ref().map(Value::to_string);
        if unchanged {
            continue;
        }
        match item {
            Some(mut item) => {
                // A changed value keeps the comment that followed it.
                if let Some(old) = table.get(key).and_then(Item::as_value) {
                    *item.decor_mut() = old.decor().clone();
                }
                table.insert(key, Item::Value(item));
            }
            None => {
                table.remove(key);
            }
        }
    }
}

/// Writes the styles that changed from `old` to `new`, leaving other keys, tables and comments
/// as they are.
fn write_styles(document: &mut DocumentMut, old: &[(String, Style)], new: &[(String, Style)]) {
    if !document.get("styles").is_some_and(Item::is_table_like) {
        let mut styles = Table::new();
        styles.set_implicit(true);
        document["styles"] = Item::Table(styles);
    }
    let Some(styles) = document["styles"].as_table_mut() else {
        return;
    };
    let find = |list: &[(String, Style)], name: &str| {
        list.iter()
            .find(|(n, _)| n == name)
            .map(|(_, style)| style.clone())
    };
    // A style that took another's place with its properties was renamed: its table moves, with
    // its comments.
    let mut renamed: HashMap<&str, (Item, Style)> = HashMap::new();
    for (index, (name, style)) in old.iter().enumerate() {
        if find(new, name).is_some() {
            continue;
        }
        let removed = styles.remove(name);
        if let Some((to, new_style)) = new.get(index)
            && find(old, to).is_none()
            && new_style.props == style.props
            && let Some(item) = removed
        {
            renamed.insert(to, (item, style.clone()));
        }
    }
    for (name, style) in new {
        let was = match renamed.remove(name.as_str()) {
            Some((item, was)) => {
                styles.insert(name, item);
                was
            }
            None => match find(old, name) {
                Some(was) => was,
                None => {
                    styles.insert(name, Item::Table(Table::new()));
                    Style::default()
                }
            },
        };
        if &was == style && styles.contains_key(name) {
            continue;
        }
        if let Some(table) = styles.get_mut(name).and_then(Item::as_table_like_mut) {
            write_style(table, &was, style);
        }
    }
}

/// The commented reference that ends a new manifest: `(table, description, key, example)`.
/// The description is at most two comment lines, and an example may carry an inline `# …` note.
const OPTIONS_REFERENCE: &[(&str, &str, &str, &str)] = &[
    (
        "fonts",
        "Map a generic family to an installed font. Folders with font files go in paths.",
        "sans-serif",
        "\"DejaVu Sans\"",
    ),
    ("fonts", "", "monospace", "\"DejaVu Sans Mono\""),
    (
        "constants",
        "Named values for styles, expressions and the console. A color constant is a project\n\
         color: use its name anywhere a color goes.",
        "accent",
        "{ color = \"#f0a030\" }",
    ),
    ("constants", "", "margin", "24"),
    ("constants", "", "dashed", "{ dash = [12, 6] }"),
    (
        "styles.connector",
        "A style of your own. Elements that name it follow every change to it.",
        "base",
        "\"line\"",
    ),
    ("styles.connector", "", "stroke_color", "\"accent\""),
    ("styles.connector", "", "stroke_width", "4"),
    (
        "editors",
        "The program that \"Open in\" starts for each image file extension.",
        "svg",
        "\"inkscape\"",
    ),
];

/// The reference block for a new manifest. Tables the manifest already writes are shown
/// without their header.
fn options_reference() -> String {
    let mut text = String::from(
        "# ── Options you can set ─────────────────────────────────────────────\n\
         # Uncomment a line to use it. More in docs/guides/project-files.md.\n",
    );
    let mut table = "";
    for (entry_table, description, key, example) in OPTIONS_REFERENCE {
        if *entry_table != table {
            table = entry_table;
            text.push_str(&format!("\n# [{table}]\n"));
        }
        for line in description.lines() {
            text.push_str(&format!("# {line}\n"));
        }
        text.push_str(&format!("# {key} = {example}\n"));
    }
    text
}

/// The text of a new project's manifest.
pub fn new_manifest_text(scene_name: &str, settings: &Settings) -> String {
    let (width, height) = settings.resolution;
    let mut text = format!(
        "schema_version = {SCHEMA_VERSION}\nresolution = [{width}, {height}]\nscenes = [\"{scene_name}\"]\n\
         # The background of slides that set none: a color or a color constant's name.\n\
         background = \"{}\"\n\
         # Time and easing of transitions between segments, in milliseconds.\n\
         # transition_ms = 300\n\
         # transition_ease = \"ease_out\"   # linear, ease_in, ease_out, ease_in_out or step\n",
        settings.background,
    );
    text.push_str("\n[fonts]\npaths = []\n");
    for (name, style) in &settings.styles {
        text.push_str(&format!("\n[styles.{name}]\n"));
        for (key, item) in style_entries(style) {
            if let Some(item) = item {
                text.push_str(&format!("{key} = {item}\n"));
            }
        }
    }
    text.push('\n');
    text.push_str(&options_reference());
    text
}
