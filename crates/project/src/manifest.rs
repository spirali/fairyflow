//! `project.toml`. Edits keep the user's comments, ordering and formatting.

use ff2_core::format::SCHEMA_VERSION;
use ff2_core::model::Defaults;
use ff2_core::{Color, Coord, Document, SceneId, Settings};
use std::collections::{BTreeMap, HashMap};
use toml_edit::{Array, DocumentMut, Item, Table, Value, value};

/// The values read from a manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestData {
    pub schema_version: u32,
    pub settings: Settings,
    pub scene_names: Vec<String>,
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
    schema_version: u32,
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

fn color(table: &Table, key: &str) -> Result<Option<Color>, String> {
    match table.get(key) {
        None => Ok(None),
        Some(item) => {
            let text = item
                .as_str()
                .ok_or_else(|| format!("{key} must be a color string"))?;
            Color::parse(text).map(Some).map_err(|e| e.to_string())
        }
    }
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

fn read_defaults(table: Option<&Table>) -> Result<Defaults, String> {
    let fallback = Defaults::default();
    let Some(table) = table else {
        return Ok(fallback);
    };
    Ok(Defaults {
        background: color(table, "background")?.unwrap_or(fallback.background),
        fill: color(table, "fill")?.unwrap_or(fallback.fill),
        stroke: color(table, "stroke")?,
        stroke_width: coord(table, "stroke_width", fallback.stroke_width)?,
        corner_radius: coord(table, "corner_radius", fallback.corner_radius)?,
        font: text(table, "font")?,
        code_font: text(table, "code_font")?,
        syntax_theme: text(table, "syntax_theme")?,
        text_size: positive_coord(table, "text_size")?,
        text_color: color(table, "text_color")?,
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

    let font_paths = match document.get("font_paths") {
        None => Vec::new(),
        Some(item) => item
            .as_array()
            .ok_or("font_paths must be a list")?
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| "font_paths must be strings".to_string())
            })
            .collect::<Result<Vec<_>, _>>()?,
    };

    let defaults = read_defaults(document.get("defaults").and_then(Item::as_table))?;
    let editors = read_editors(document.get("editors"))?;
    Ok(ManifestData {
        schema_version,
        settings: Settings {
            resolution,
            defaults,
            font_paths,
            editors,
        },
        scene_names,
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
                schema_version: data.schema_version,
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
        if self.current.settings.font_paths != settings.font_paths {
            let array: Array = settings.font_paths.iter().map(String::as_str).collect();
            self.document["font_paths"] = value(array);
        }
        if self.current.settings.defaults != settings.defaults {
            write_defaults(&mut self.document, &settings.defaults);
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
        if self.current.schema_version != SCHEMA_VERSION {
            self.document["schema_version"] = value(i64::from(SCHEMA_VERSION));
            self.current.schema_version = SCHEMA_VERSION;
        }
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
    table["background"] = value(defaults.background.to_string());
    table["fill"] = value(defaults.fill.to_string());
    match defaults.stroke {
        Some(stroke) => table["stroke"] = value(stroke.to_string()),
        None => {
            if let Some(table) = table.as_table_mut() {
                table.remove("stroke");
            }
        }
    }
    table["stroke_width"] = number_item(defaults.stroke_width);
    table["corner_radius"] = number_item(defaults.corner_radius);
    let Some(table) = table.as_table_mut() else {
        return;
    };
    let mut set = |key: &str, item: Option<Item>| match item {
        Some(item) => table[key] = item,
        None => {
            table.remove(key);
        }
    };
    set("font", defaults.font.as_deref().map(value));
    set("code_font", defaults.code_font.as_deref().map(value));
    set("syntax_theme", defaults.syntax_theme.as_deref().map(value));
    set("text_size", defaults.text_size.map(number_item));
    set(
        "text_color",
        defaults.text_color.map(|c| value(c.to_string())),
    );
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
}

/// The text of a new project's manifest.
pub fn new_manifest_text(scene_name: &str, settings: &Settings) -> String {
    let (width, height) = settings.resolution;
    let defaults = &settings.defaults;
    let mut text = format!(
        "schema_version = {SCHEMA_VERSION}\nresolution = [{width}, {height}]\nscenes = [\"{scene_name}\"]\nfont_paths = []\n\n[defaults]\nbackground = \"{}\"\nfill = \"{}\"\n",
        defaults.background, defaults.fill,
    );
    if let Some(stroke) = defaults.stroke {
        text.push_str(&format!("stroke = \"{stroke}\"\n"));
    }
    text.push_str(&format!(
        "stroke_width = {}\ncorner_radius = {}\n",
        defaults.stroke_width, defaults.corner_radius
    ));
    if let Some(color) = defaults.text_color {
        text.push_str(&format!("text_color = \"{color}\"\n"));
    }
    if let Some(theme) = &defaults.syntax_theme {
        text.push_str(&format!("syntax_theme = \"{theme}\"\n"));
    }
    text
}
