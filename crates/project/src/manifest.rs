//! `project.toml`. Edits keep the user's comments, ordering and formatting.

use ff2_core::format::SCHEMA_VERSION;
use ff2_core::model::{Defaults, FontSettings, GENERIC_FAMILIES, StyleDefaults};
use ff2_core::{Color, ColorRef, Coord, Document, LineCap, SceneId, Settings};
use std::collections::{BTreeMap, HashMap};
use toml_edit::{Array, DocumentMut, Item, Table, Value, value};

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

fn coord(table: &Table, key: &str, fallback: Coord) -> Result<Coord, String> {
    match table.get(key) {
        None => Ok(fallback),
        Some(item) => {
            let n = number(item).ok_or_else(|| format!("{key} must be a number"))?;
            Coord::from_f64(n).map_err(|_| format!("{key} is out of range"))
        }
    }
}

fn color(table: &Table, key: &str, colors: &[(String, Color)]) -> Result<Option<ColorRef>, String> {
    match table.get(key) {
        None => Ok(None),
        Some(item) => {
            let text = item
                .as_str()
                .ok_or_else(|| format!("{key} must be a color string"))?;
            let color = ColorRef::parse(text).map_err(|e| e.to_string())?;
            if color.resolve(colors).is_none() {
                return Err(format!("{key}: \"{text}\" is not a project color"));
            }
            Ok(Some(color))
        }
    }
}

/// A weight as markup accepts it: 1 to 1000, `normal` or `bold`.
pub fn parse_weight(item: &Item) -> Option<u16> {
    match item.as_str() {
        Some("normal") => Some(400),
        Some("bold") => Some(700),
        Some(_) => None,
        None => item
            .as_integer()
            .and_then(|n| u16::try_from(n).ok())
            .filter(|w| (1..=1000).contains(w)),
    }
}

/// `[defaults.text]` or `[defaults.code]`. A bad value is a problem, and that key falls back to the
/// built-in value.
fn read_style(
    table: Option<&Table>,
    name: &str,
    colors: &[(String, Color)],
    problems: &mut Vec<String>,
) -> StyleDefaults {
    let mut style = StyleDefaults::default();
    let Some(table) = table else {
        return style;
    };
    let mut report = |error: String| problems.push(format!("defaults.{name}: {error}"));
    match text(table, "font") {
        Ok(Some(font)) if font.trim().is_empty() => report("font must not be empty".into()),
        Ok(font) => style.font = font,
        Err(e) => report(e),
    }
    match positive_coord(table, "size") {
        Ok(size) => style.size = size,
        Err(e) => report(e),
    }
    if let Some(item) = table.get("weight") {
        match parse_weight(item) {
            Some(weight) => style.weight = Some(weight),
            None => report(format!(
                "weight {} is not 1 to 1000, \"normal\" or \"bold\"",
                item.to_string().trim()
            )),
        }
    }
    if let Some(item) = table.get("italic") {
        match item.as_bool() {
            Some(italic) => style.italic = Some(italic),
            None => report("italic must be true or false".into()),
        }
    }
    match color(table, "color", colors) {
        Ok(color) => style.color = color,
        Err(e) => report(e),
    }
    if name == "code" {
        match text(table, "theme") {
            Ok(theme) => style.theme = theme,
            Err(e) => report(e),
        }
    }
    style
}

/// `[defaults.fonts]`: `paths`, and aliases from generic family names to fonts.
fn read_fonts(table: Option<&Table>, problems: &mut Vec<String>) -> Result<FontSettings, String> {
    let mut fonts = FontSettings::default();
    let Some(table) = table else {
        return Ok(fonts);
    };
    for (key, item) in table.iter() {
        if key == "paths" {
            fonts.paths = string_list(item, "defaults.fonts.paths")?;
        } else if !GENERIC_FAMILIES.contains(&key) {
            problems.push(format!(
                "defaults.fonts: \"{key}\" is not a generic font family; use one of {}",
                GENERIC_FAMILIES.join(", ")
            ));
        } else {
            match item.as_str() {
                Some(font) if !font.trim().is_empty() => {
                    fonts.aliases.insert(key.to_string(), font.to_string());
                }
                _ => problems.push(format!("defaults.fonts.{key} must name a font")),
            }
        }
    }
    Ok(fonts)
}

/// The value of a `[constants]` entry: number, `#` color, bool, string or a pair of numbers.
fn constant_from(item: &Item) -> Option<ff2_core::ConstValue> {
    use ff2_core::ConstValue;
    if let Some(b) = item.as_bool() {
        return Some(ConstValue::Bool(b));
    }
    if let Some(n) = number(item) {
        return ff2_core::Ratio::from_f64(n).ok().map(ConstValue::Number);
    }
    if let Some(text) = item.as_str() {
        if text.starts_with('#') {
            return Color::parse(text).ok().map(ConstValue::Color);
        }
        return Some(ConstValue::Str(text.to_string()));
    }
    let array = item.as_array()?;
    if array.len() != 2 {
        return None;
    }
    let pair = |i: usize| {
        let value = array.get(i)?;
        value
            .as_float()
            .or_else(|| value.as_integer().map(|v| v as f64))
    };
    Some(ConstValue::Point(
        Coord::from_f64(pair(0)?).ok()?,
        Coord::from_f64(pair(1)?).ok()?,
    ))
}

/// `[constants]`, in file order. A bad entry is a problem and is skipped.
fn read_constants(
    item: Option<&Item>,
    colors: &[(String, Color)],
    problems: &mut Vec<String>,
) -> Result<Vec<(String, ff2_core::ConstValue)>, String> {
    let Some(item) = item else {
        return Ok(Vec::new());
    };
    let table = item.as_table_like().ok_or("constants must be a table")?;
    let mut constants: Vec<(String, ff2_core::ConstValue)> = Vec::new();
    for (name, value) in table.iter() {
        let problem = if !ff2_core::ids::is_valid_element_name(name) {
            Some(format!("constants: \"{name}\" is not a valid name"))
        } else if colors.iter().any(|(n, _)| n == name) {
            Some(format!("constants: \"{name}\" is also a color"))
        } else if constants.iter().any(|(n, _)| n == name) {
            Some(format!("constants: \"{name}\" is defined twice"))
        } else {
            match constant_from(value) {
                Some(constant) => {
                    constants.push((name.to_string(), constant));
                    None
                }
                None => Some(format!(
                    "constants.{name}: {} is not a number, color, bool, string or point",
                    value.to_string().trim()
                )),
            }
        };
        problems.extend(problem);
    }
    Ok(constants)
}

/// `[colors]`, in file order. A bad entry is a problem: a name that existed in `previous` keeps
/// its old value, so references survive a typo; a new one is skipped (feature 015, R-09).
fn read_colors(
    item: Option<&Item>,
    previous: &[(String, Color)],
    problems: &mut Vec<String>,
) -> Result<Vec<(String, Color)>, String> {
    let Some(item) = item else {
        return Ok(Vec::new());
    };
    let table = item.as_table_like().ok_or("colors must be a table")?;
    let mut colors: Vec<(String, Color)> = Vec::new();
    for (name, value) in table.iter() {
        let problem = if !ff2_core::color::is_color_name(name) {
            Some(format!(
                "colors: \"{name}\" is not a valid name (lowercase letters, digits, _ and -)"
            ))
        } else if Color::parse(name).is_ok() {
            Some(format!(
                "colors: \"{name}\" is a standard color name and cannot be redefined"
            ))
        } else if colors.iter().any(|(n, _)| n == name) {
            Some(format!("colors: \"{name}\" is defined twice"))
        } else {
            match value.as_str().map(Color::parse) {
                Some(Ok(color)) => {
                    colors.push((name.to_string(), color));
                    None
                }
                _ => {
                    let kept = previous.iter().find(|(n, _)| n == name).cloned();
                    let message = format!(
                        "colors.{name}: {} is not a color{}",
                        value.to_string().trim(),
                        if kept.is_some() {
                            "; it keeps its previous value"
                        } else {
                            ""
                        }
                    );
                    colors.extend(kept);
                    Some(message)
                }
            }
        };
        problems.extend(problem);
    }
    Ok(colors)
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

fn text(table: &Table, key: &str) -> Result<Option<String>, String> {
    match table.get(key) {
        None => Ok(None),
        Some(item) => item
            .as_str()
            .map(|s| Some(s.to_string()))
            .ok_or_else(|| format!("{key} must be a string")),
    }
}

fn positive_coord(table: &Table, key: &str) -> Result<Option<Coord>, String> {
    if table.get(key).is_none() {
        return Ok(None);
    }
    let size = coord(table, key, Coord::ZERO)?;
    if size > Coord::ZERO {
        Ok(Some(size))
    } else {
        Err(format!("{key} must be positive"))
    }
}

/// `defaults.dash`: the lengths of a new stroke's dash pattern; absent is solid.
fn read_dash(table: &Table) -> Result<Vec<Coord>, String> {
    let Some(item) = table.get("dash") else {
        return Ok(Vec::new());
    };
    let wrong = || "defaults.dash must be a list of numbers of 0 or more".to_string();
    item.as_array()
        .ok_or_else(wrong)?
        .iter()
        .map(|v| {
            let n = v.as_float().or_else(|| v.as_integer().map(|i| i as f64));
            n.and_then(|n| Coord::from_f64(n).ok())
                .filter(|length| *length >= Coord::ZERO)
                .ok_or_else(wrong)
        })
        .collect()
}

fn read_defaults(
    table: Option<&Table>,
    colors: &[(String, Color)],
    problems: &mut Vec<String>,
) -> Result<Defaults, String> {
    let fallback = Defaults::default();
    let Some(table) = table else {
        return Ok(fallback);
    };
    let sub = |name: &str| table.get(name).and_then(Item::as_table);
    Ok(Defaults {
        background: color(table, "background", colors)?.unwrap_or(fallback.background),
        fill: color(table, "fill", colors)?.unwrap_or(fallback.fill),
        stroke: color(table, "stroke", colors)?,
        stroke_width: coord(table, "stroke_width", fallback.stroke_width)?,
        dash: read_dash(table)?,
        line_cap: match table.get("line_cap") {
            None => fallback.line_cap,
            Some(item) => item
                .as_str()
                .and_then(LineCap::parse)
                .ok_or("defaults.line_cap must be \"flat\", \"round\" or \"square\"")?,
        },
        corner_radius: coord(table, "corner_radius", fallback.corner_radius)?,
        text: read_style(sub("text"), "text", colors, problems),
        code: read_style(sub("code"), "code", colors, problems),
        transition_ms: match table.get("transition_ms") {
            None => fallback.transition_ms,
            Some(item) => item
                .as_integer()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or("transition_ms must be a whole number of milliseconds")?,
        },
        transition_ease: match table.get("transition_ease").and_then(Item::as_str) {
            None => fallback.transition_ease,
            Some(text) => serde_json::from_value(serde_json::Value::String(text.to_string()))
                .map_err(|_| format!("{text} is not a known easing"))?,
        },
    })
}

/// The `[editors]` table: a program, or a program and its arguments, per extension.
fn read_editors(item: Option<&Item>) -> Result<BTreeMap<String, Vec<String>>, String> {
    let Some(item) = item else {
        return Ok(BTreeMap::new());
    };
    let table = item.as_table_like().ok_or("editors must be a table")?;
    let mut editors = BTreeMap::new();
    for (key, value) in table.iter() {
        let extension = ff2_core::model::normalize_extension(key)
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
    "defaults.background",
    "defaults.fill",
    "defaults.stroke",
    "defaults.stroke_width",
    "defaults.dash",
    "defaults.line_cap",
    "defaults.corner_radius",
    "defaults.transition_ms",
    "defaults.transition_ease",
    "defaults.text.font",
    "defaults.text.size",
    "defaults.text.weight",
    "defaults.text.italic",
    "defaults.text.color",
    "defaults.code.font",
    "defaults.code.size",
    "defaults.code.weight",
    "defaults.code.italic",
    "defaults.code.color",
    "defaults.code.theme",
    "defaults.fonts.paths",
];

/// Tables whose keys the user names: colors, constants and external editors. The generic-family
/// aliases of `defaults.fonts` are checked by `read_fonts`.
pub const MANIFEST_FREE_TABLES: &[&str] = &["colors", "constants", "editors"];

/// Reports every key that is not a known setting. Loading is unaffected.
fn report_unknown_keys(document: &DocumentMut, problems: &mut Vec<String>) {
    fn walk(table: &Table, path: &str, problems: &mut Vec<String>) {
        for (key, item) in table.iter() {
            let dotted = if path.is_empty() {
                key.to_string()
            } else {
                format!("{path}.{key}")
            };
            if MANIFEST_FREE_TABLES.contains(&dotted.as_str()) || dotted == "defaults.fonts" {
                continue;
            }
            let known = MANIFEST_OPTIONS.contains(&dotted.as_str());
            let on_the_way = MANIFEST_OPTIONS
                .iter()
                .any(|option| option.starts_with(&format!("{dotted}.")));
            match item.as_table() {
                Some(inner) if on_the_way => walk(inner, &dotted, problems),
                _ if known => {}
                _ => problems.push(format!("unknown setting \"{dotted}\"")),
            }
        }
    }
    walk(document.as_table(), "", problems);
}

fn read_data(document: &DocumentMut, previous: &[(String, Color)]) -> Result<ManifestData, String> {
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
    let colors = read_colors(document.get("colors"), previous, &mut problems)?;
    let constants = read_constants(document.get("constants"), &colors, &mut problems)?;
    let defaults_table = document.get("defaults").and_then(Item::as_table);
    let fonts = read_fonts(
        defaults_table
            .and_then(|t| t.get("fonts"))
            .and_then(Item::as_table),
        &mut problems,
    )?;
    let defaults = read_defaults(defaults_table, &colors, &mut problems)?;
    let editors = read_editors(document.get("editors"))?;
    Ok(ManifestData {
        schema_version,
        settings: Settings {
            resolution,
            defaults,
            fonts,
            colors,
            constants,
            editors,
        },
        scene_names,
        problems,
    })
}

/// Parses manifest text without tying it to scenes.
pub fn parse(text: &str) -> Result<(DocumentMut, ManifestData), String> {
    parse_with_previous(text, &[])
}

/// As [`parse`], where `previous` are the project colors before this version of the file, so a
/// color whose new value is invalid keeps its old one.
pub fn parse_with_previous(
    text: &str,
    previous: &[(String, Color)],
) -> Result<(DocumentMut, ManifestData), String> {
    let document: DocumentMut = text.parse().map_err(|e| format!("{e}"))?;
    let data = read_data(&document, previous)?;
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
        let (width, height) = settings.resolution;
        if self.current.settings.resolution != settings.resolution {
            let mut array = Array::new();
            array.push(i64::from(width));
            array.push(i64::from(height));
            self.document["resolution"] = value(array);
        }
        if self.current.settings.defaults != settings.defaults {
            write_defaults(&mut self.document, &settings.defaults);
        }
        if self.current.settings.fonts != settings.fonts {
            write_fonts(&mut self.document, &settings.fonts);
        }
        if self.current.settings.colors != settings.colors {
            write_colors(&mut self.document, &settings.colors);
        }
        if self.current.settings.constants != settings.constants {
            write_constants(&mut self.document, &settings.constants);
        }
        if self.current.settings.editors != settings.editors {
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

fn write_defaults(document: &mut DocumentMut, defaults: &Defaults) {
    let table = document["defaults"].or_insert(toml_edit::table());
    let Some(table) = table.as_table_mut() else {
        return;
    };
    // A color still written as the same CSS color (such as "orange") stays as written.
    let color_item = |table: &Table, key: &str, color: &ColorRef| {
        let same = table
            .get(key)
            .and_then(Item::as_str)
            .and_then(|text| ColorRef::parse(text).ok())
            .is_some_and(|old| &old == color);
        if same {
            table.get(key).cloned()
        } else {
            Some(value(color.to_string()))
        }
    };
    let background = color_item(table, "background", &defaults.background);
    set_kept(table, "background", background);
    let fill = color_item(table, "fill", &defaults.fill);
    set_kept(table, "fill", fill);
    let stroke = defaults
        .stroke
        .as_ref()
        .and_then(|stroke| color_item(table, "stroke", stroke));
    set_kept(table, "stroke", stroke);
    set_kept(
        table,
        "stroke_width",
        Some(number_item(defaults.stroke_width)),
    );
    set_kept(
        table,
        "corner_radius",
        Some(number_item(defaults.corner_radius)),
    );
    // Written only when they are not the usual ones, or already in the file; a value that reads
    // the same stays as written.
    let dash = if read_dash(table).is_ok_and(|old| old == defaults.dash) {
        table.get("dash").cloned()
    } else {
        let lengths = defaults.dash.iter().map(|l| number_item(*l));
        let lengths: Array = lengths.filter_map(|i| i.into_value().ok()).collect();
        (!defaults.dash.is_empty() || table.contains_key("dash")).then(|| value(lengths))
    };
    set_kept(table, "dash", dash);
    let cap = (defaults.line_cap != LineCap::Flat || table.contains_key("line_cap"))
        .then(|| value(defaults.line_cap.name()));
    set_kept(table, "line_cap", cap);
    let mut set = |key: &str, item: Option<Item>| set_kept(table, key, item);
    let fallback = Defaults::default();
    set(
        "transition_ms",
        (defaults.transition_ms != fallback.transition_ms)
            .then(|| value(i64::from(defaults.transition_ms))),
    );
    set(
        "transition_ease",
        (defaults.transition_ease != fallback.transition_ease).then(|| {
            let name = serde_json::to_value(defaults.transition_ease)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default();
            value(name)
        }),
    );
    write_style(table, "text", &defaults.text);
    write_style(table, "code", &defaults.code);
}

/// Writes `[defaults.<name>]`, keeping keys that did not change as they are.
fn write_style(defaults: &mut Table, name: &str, style: &StyleDefaults) {
    if *style == StyleDefaults::default() {
        defaults.remove(name);
        return;
    }
    if !defaults.get(name).is_some_and(Item::is_table) {
        defaults[name] = toml_edit::table();
    }
    let table = defaults[name].as_table_mut().expect("just made a table");
    let entries: [(&str, Option<Item>); 6] = [
        ("font", style.font.as_deref().map(value)),
        ("size", style.size.map(number_item)),
        ("weight", style.weight.map(|w| value(i64::from(w)))),
        ("italic", style.italic.map(value)),
        ("color", style.color.as_ref().map(|c| value(c.to_string()))),
        ("theme", style.theme.as_deref().map(value)),
    ];
    for (key, item) in entries {
        set_kept(table, key, item);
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
    let defaults = document["defaults"].or_insert(toml_edit::table());
    let Some(defaults) = defaults.as_table_mut() else {
        return;
    };
    if !defaults.get("fonts").is_some_and(Item::is_table) {
        defaults["fonts"] = toml_edit::table();
    }
    let table = defaults["fonts"].as_table_mut().expect("just made a table");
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

fn write_colors(document: &mut DocumentMut, colors: &[(String, Color)]) {
    if colors.is_empty() {
        document.remove("colors");
        return;
    }
    if !document.contains_table("colors") {
        document["colors"] = Item::Table(Table::new());
    }
    let table = document["colors"]
        .as_table_mut()
        .expect("colors is a table");
    let stale: Vec<String> = table
        .iter()
        .map(|(k, _)| k.to_string())
        .filter(|k| !colors.iter().any(|(n, _)| n == k))
        .collect();
    for key in stale {
        table.remove(&key);
    }
    for (name, color) in colors {
        // A value written as a CSS name stays as written while it means the same color.
        let same = table
            .get(name)
            .and_then(Item::as_str)
            .and_then(|text| Color::parse(text).ok())
            == Some(*color);
        if !same {
            table[name.as_str()] = value(color.to_string());
        }
    }
}

fn constant_item(constant: &ff2_core::ConstValue) -> Item {
    use ff2_core::ConstValue;
    match constant {
        ConstValue::Number(n) => value(n.to_f64()),
        ConstValue::Color(c) => value(c.to_string()),
        ConstValue::Bool(b) => value(*b),
        ConstValue::Str(s) => value(s.as_str()),
        ConstValue::Point(x, y) => {
            let mut array = Array::new();
            array.push(x.to_f64());
            array.push(y.to_f64());
            value(array)
        }
    }
}

fn write_constants(document: &mut DocumentMut, constants: &[(String, ff2_core::ConstValue)]) {
    if constants.is_empty() {
        document.remove("constants");
        return;
    }
    if !document.contains_table("constants") {
        document["constants"] = Item::Table(Table::new());
    }
    let table = document["constants"]
        .as_table_mut()
        .expect("constants is a table");
    let stale: Vec<String> = table
        .iter()
        .map(|(k, _)| k.to_string())
        .filter(|k| !constants.iter().any(|(n, _)| n == k))
        .collect();
    for key in stale {
        table.remove(&key);
    }
    for (name, constant) in constants {
        // A value that already reads as the same constant stays as written.
        let same = table.get(name).and_then(constant_from).as_ref() == Some(constant);
        if !same {
            table[name.as_str()] = constant_item(constant);
        }
    }
}

/// The commented reference that ends a new manifest: `(table, description, key, example)`.
/// An entry whose key the template writes as an active setting is left out. The description is at
/// most two comment lines, and an example may carry an inline `# …` note.
const OPTIONS_REFERENCE: &[(&str, &str, &str, &str)] = &[
    (
        "defaults",
        "Outline color for shapes; used when stroke_width is above 0.",
        "stroke",
        "\"#ffffffff\"",
    ),
    (
        "defaults",
        "Dash pattern and line ends of new outlines and lines; without them, solid and flat.",
        "dash",
        "[8, 4]",
    ),
    (
        "defaults",
        "",
        "line_cap",
        "\"round\"   # flat, round or square",
    ),
    (
        "defaults",
        "Time and easing of transitions between segments, in milliseconds.",
        "transition_ms",
        "300",
    ),
    (
        "defaults",
        "",
        "transition_ease",
        "\"ease_out\"   # linear, ease_in, ease_out, ease_in_out or step",
    ),
    (
        "defaults.text",
        "Copied into each new text when it is created; later changes do not restyle it.",
        "font",
        "\"sans-serif\"",
    ),
    ("defaults.text", "", "size", "48"),
    (
        "defaults.text",
        "",
        "weight",
        "400   # 1 to 1000, or \"normal\" / \"bold\"",
    ),
    ("defaults.text", "", "italic", "false"),
    (
        "defaults.text",
        "",
        "color",
        "\"#ffffffff\"   # a color, or a name from [colors]",
    ),
    (
        "defaults.code",
        "The same keys as [defaults.text], plus the syntax highlighting theme.",
        "font",
        "\"monospace\"",
    ),
    ("defaults.code", "", "size", "32"),
    ("defaults.code", "", "weight", "400"),
    ("defaults.code", "", "italic", "false"),
    ("defaults.code", "", "color", "\"#ffffffff\""),
    ("defaults.code", "", "theme", "\"base16-ocean.dark\""),
    (
        "defaults.fonts",
        "Map a generic family to an installed font. Folders with font files go in paths.",
        "sans-serif",
        "\"DejaVu Sans\"",
    ),
    ("defaults.fonts", "", "monospace", "\"DejaVu Sans Mono\""),
    (
        "colors",
        "Named colors; use the name anywhere a color goes. Changing one recolors every use.",
        "accent",
        "\"#f0a030\"",
    ),
    (
        "constants",
        "Read-only values for expressions and the console, as project.constants.",
        "margin",
        "24",
    ),
    (
        "editors",
        "The program that \"Open in\" starts for each image file extension.",
        "svg",
        "\"inkscape\"",
    ),
];

/// The reference block for a manifest that already writes `active` keys, as `table.key` paths.
fn options_reference(active: &[String]) -> String {
    let mut text = String::from(
        "# ── Options you can set ─────────────────────────────────────────────\n\
         # Uncomment a line to use it. More in docs/guides/project-files.md.\n",
    );
    let mut table = "";
    for (entry_table, description, key, example) in OPTIONS_REFERENCE {
        if active.contains(&format!("{entry_table}.{key}")) {
            continue;
        }
        if *entry_table != table {
            table = entry_table;
            text.push_str(&format!("\n# [{table}]\n"));
        }
        if !description.is_empty() {
            text.push_str(&format!("# {description}\n"));
        }
        text.push_str(&format!("# {key} = {example}\n"));
    }
    text
}

/// The text of a new project's manifest.
pub fn new_manifest_text(scene_name: &str, settings: &Settings) -> String {
    let (width, height) = settings.resolution;
    let defaults = &settings.defaults;
    let mut active: Vec<String> = Vec::new();
    let mut text = format!(
        "schema_version = {SCHEMA_VERSION}\nresolution = [{width}, {height}]\nscenes = [\"{scene_name}\"]\n\n[defaults]\nbackground = \"{}\"\nfill = \"{}\"\n",
        defaults.background, defaults.fill,
    );
    if let Some(stroke) = &defaults.stroke {
        text.push_str(&format!("stroke = \"{stroke}\"\n"));
        active.push("defaults.stroke".to_string());
    }
    text.push_str(&format!(
        "stroke_width = {}\ncorner_radius = {}\n",
        defaults.stroke_width, defaults.corner_radius
    ));
    if let Some(color) = &defaults.text.color {
        text.push_str(&format!("\n[defaults.text]\ncolor = \"{color}\"\n"));
        active.push("defaults.text.color".to_string());
    }
    if let Some(theme) = &defaults.code.theme {
        text.push_str(&format!("\n[defaults.code]\ntheme = \"{theme}\"\n"));
        active.push("defaults.code.theme".to_string());
    }
    text.push_str("\n[defaults.fonts]\npaths = []\n");
    text.push('\n');
    text.push_str(&options_reference(&active));
    text
}
