//! The package format (`.ffpkg`, format 3): a deterministic zip holding a talk's scenes, the
//! settings evaluation reads, baked function results, images, fonts and the drawings of
//! formulas (specs/014-export-player/contracts/package-format.md, and
//! specs/031-math-typesetting/contracts/package-format.md for what format 3 adds).
//!
//! Reading and writing work in memory, with no file system, threads or clocks, so a web player
//! can read packages too.

use fairyflow_core::bake::{BakedScene, has_calls};
use fairyflow_core::format::{SCHEMA_VERSION, scene_from_value};
use fairyflow_core::{Color, ColorRef, ConstValue, Coord, Ratio, Scene, SceneId, Settings};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use thiserror::Error;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

/// The package format this crate writes, and the only one it reads.
pub const FORMAT_VERSION: u32 = 3;

const MANIFEST: &str = "package.json";
const DEFLATE_LEVEL: i64 = 6;

/// `package.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackageManifest {
    pub format_version: u32,
    /// The scene schema of `scenes/*.json`.
    pub schema_version: u32,
    /// For diagnostics only; readers ignore it.
    pub generator: String,
    pub resolution: (u32, u32),
    pub settings: PackageSettings,
    /// In the talk's order.
    pub scenes: Vec<SceneEntry>,
    /// By image path as the scenes write it.
    pub images: BTreeMap<String, ImageEntry>,
    pub fonts: Vec<FontEntry>,
    /// How each generic family the talk uses resolved.
    pub generic_families: BTreeMap<String, String>,
    pub fallbacks: Vec<FallbackEntry>,
    /// The version of Typst that made the formulas' drawings. For diagnostics only.
    pub typst_version: String,
    /// By formula source as the scenes write it. Empty sources are never listed.
    pub formulas: BTreeMap<String, FormulaEntry>,
}

/// What evaluation and rendering read from the project settings, and nothing more. Scenes are
/// written with every element's appearance set on itself, so no styles are needed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackageSettings {
    /// May name a color constant.
    pub background: ColorRef,
    pub constants: Vec<(String, Constant)>,
}

impl PackageSettings {
    pub fn from_settings(settings: &Settings) -> PackageSettings {
        PackageSettings {
            background: settings.background.clone(),
            constants: settings
                .constants
                .iter()
                .map(|(name, value)| (name.clone(), Constant(value.clone())))
                .collect(),
        }
    }

    /// Settings for playing: everything the package does not carry has its built-in value.
    pub fn to_settings(&self, resolution: (u32, u32)) -> Settings {
        Settings {
            resolution,
            background: self.background.clone(),
            constants: self
                .constants
                .iter()
                .map(|(name, value)| (name.clone(), value.0.clone()))
                .collect(),
            styles: Vec::new(),
            ..Settings::default()
        }
    }
}

/// A project constant: a number, a bool or a string as it is, and any other type named, as in
/// `project.toml`: `{"color": "#rrggbbaa"}`, `{"point": [x, y]}` or `{"dash": [..]}`.
#[derive(Debug, Clone, PartialEq)]
pub struct Constant(pub ConstValue);

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum ConstantFile {
    Bool(bool),
    Number(Ratio),
    Text(String),
    Typed(TypedConstant),
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum TypedConstant {
    Color(Color),
    Point(Coord, Coord),
    Dash(Vec<Coord>),
}

impl Serialize for Constant {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match &self.0 {
            ConstValue::Bool(b) => ConstantFile::Bool(*b),
            ConstValue::Number(n) => ConstantFile::Number(*n),
            ConstValue::Str(s) => ConstantFile::Text(s.clone()),
            ConstValue::Color(c) => ConstantFile::Typed(TypedConstant::Color(*c)),
            ConstValue::Point(x, y) => ConstantFile::Typed(TypedConstant::Point(*x, *y)),
            ConstValue::Dash(d) => ConstantFile::Typed(TypedConstant::Dash(d.clone())),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Constant {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Constant, D::Error> {
        Ok(Constant(match ConstantFile::deserialize(deserializer)? {
            ConstantFile::Bool(b) => ConstValue::Bool(b),
            ConstantFile::Number(n) => ConstValue::Number(n),
            ConstantFile::Text(text) => ConstValue::Str(text),
            ConstantFile::Typed(TypedConstant::Color(c)) => ConstValue::Color(c),
            ConstantFile::Typed(TypedConstant::Point(x, y)) => ConstValue::Point(x, y),
            ConstantFile::Typed(TypedConstant::Dash(d)) => ConstValue::Dash(d),
        }))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneEntry {
    pub file: String,
    pub id: SceneId,
    pub name: String,
    /// The number of stops: cues + 2.
    pub stops: usize,
    /// Present exactly when the scene calls Python functions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baked: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageFormat {
    Png,
    Jpeg,
    Svg,
    Ora,
}

impl ImageFormat {
    /// The file extension of an entry in this format.
    pub fn extension(self) -> &'static str {
        match self {
            ImageFormat::Png => "png",
            ImageFormat::Jpeg => "jpeg",
            ImageFormat::Svg => "svg",
            ImageFormat::Ora => "ora",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageEntry {
    pub file: String,
    pub format: ImageFormat,
    /// For an SVG that links files: each href, as written, to its entry.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<String, String>,
}

/// A formula's finished drawing: the SVG the typesetter made, which the player draws.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FormulaEntry {
    pub file: String,
    /// In em, as is `height`.
    pub width: f64,
    pub height: f64,
    /// From the top down to the main baseline, in em.
    pub baseline: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FontEntry {
    pub file: String,
    pub index: u32,
    pub family: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FallbackEntry {
    pub script: String,
    pub locale: Option<String>,
    pub families: Vec<String>,
}

/// A package read into memory.
#[derive(Debug, Clone)]
pub struct Package {
    pub manifest: PackageManifest,
    /// In the manifest's order.
    pub scenes: Vec<Scene>,
    /// For each scene, its baked results if it calls functions.
    pub baked: Vec<Option<BakedScene>>,
    /// Image entries, linked files included, by entry name.
    pub images: BTreeMap<String, Vec<u8>>,
    /// Font files by entry name.
    pub fonts: BTreeMap<String, Vec<u8>>,
    /// Formula drawings by entry name.
    pub formulas: BTreeMap<String, Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PackageError {
    #[error("not a valid package")]
    NotAPackage,
    #[error(
        "this package is format {0}; this player plays format {FORMAT_VERSION} only; \
         export it again from its project"
    )]
    Format(u64),
    #[error(
        "this package has scene schema {0}; this player plays scene schema {SCHEMA_VERSION} \
         only; export it again from its project"
    )]
    Schema(u64),
    #[error("damaged package: {0} is missing")]
    Missing(String),
    #[error("damaged package: scene {0} calls functions but has no baked results")]
    NoBake(String),
    #[error("damaged package: {0}")]
    Damaged(String),
}

/// The entry for a file stored under its content: `dir/<hash>.ext`.
pub fn content_name(dir: &str, bytes: &[u8], extension: &str) -> String {
    let hash: String = Sha256::digest(bytes)[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("{dir}/{hash}.{extension}")
}

/// The name of a scene's baked entry.
pub fn baked_name(scene: &SceneId) -> String {
    format!("baked/{scene}.json")
}

/// A value with the keys of every object sorted.
fn sorted(value: serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match value {
        Value::Object(object) => {
            let ordered: BTreeMap<String, Value> =
                object.into_iter().map(|(k, v)| (k, sorted(v))).collect();
            Value::Object(ordered.into_iter().collect())
        }
        Value::Array(items) => Value::Array(items.into_iter().map(sorted).collect()),
        other => other,
    }
}

fn json(value: &impl Serialize) -> serde_json::Value {
    sorted(serde_json::to_value(value).expect("package data always serializes"))
}

/// Writes a package. `scenes`, `images`, `fonts` and `formulas` are `(entry name, content)`;
/// each scene's content is what `fairyflow_core::format::write_scene` gives. The same input
/// always gives the same bytes.
pub fn write(
    manifest: &PackageManifest,
    scenes: &[(String, String)],
    baked: &[(SceneId, BakedScene)],
    images: &[(String, Vec<u8>)],
    fonts: &[(String, Vec<u8>)],
    formulas: &[(String, Vec<u8>)],
) -> Vec<u8> {
    // Sorted by name, and each name once.
    let mut entries: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let text = serde_json::to_string_pretty(&json(manifest)).expect("JSON values serialize");
    entries.insert(MANIFEST.to_string(), text.into_bytes());
    for (name, scene) in scenes {
        entries.insert(name.clone(), scene.clone().into_bytes());
    }
    for (scene, results) in baked {
        let mut results = results.clone();
        // Both depend on the editor session, not on the document.
        results.revision = 0;
        results.generations.values_mut().for_each(|g| *g = 0);
        let text = serde_json::to_string(&json(&results)).expect("JSON values serialize");
        entries.insert(baked_name(scene), text.into_bytes());
    }
    for (name, bytes) in images.iter().chain(fonts).chain(formulas) {
        entries.insert(name.clone(), bytes.clone());
    }

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in &entries {
        let compressed = !(name.ends_with(".png") || name.ends_with(".jpeg"));
        let options = SimpleFileOptions::default()
            .compression_method(if compressed {
                CompressionMethod::Deflated
            } else {
                CompressionMethod::Stored
            })
            .compression_level(compressed.then_some(DEFLATE_LEVEL))
            // 1980-01-01 00:00:00.
            .last_modified_time(DateTime::default())
            .unix_permissions(0o644);
        zip.start_file(name.as_str(), options)
            .and_then(|()| Ok(zip.write_all(bytes)?))
            .expect("writing a zip in memory cannot fail");
    }
    zip.finish()
        .expect("writing a zip in memory cannot fail")
        .into_inner()
}

type Archive<'a> = ZipArchive<Cursor<&'a [u8]>>;

fn entry(archive: &mut Archive<'_>, name: &str) -> Result<Vec<u8>, PackageError> {
    let mut file = archive
        .by_name(name)
        .map_err(|_| PackageError::Missing(name.to_string()))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|e| PackageError::Damaged(format!("{name} cannot be read: {e}")))?;
    Ok(bytes)
}

fn json_entry(archive: &mut Archive<'_>, name: &str) -> Result<serde_json::Value, PackageError> {
    serde_json::from_slice(&entry(archive, name)?)
        .map_err(|e| PackageError::Damaged(format!("{name}: {e}")))
}

/// Reads a package, checking that it is complete and of the current format and scene schema.
pub fn read(bytes: &[u8]) -> Result<Package, PackageError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| PackageError::NotAPackage)?;
    let value = json_entry(&mut archive, MANIFEST).map_err(|_| PackageError::NotAPackage)?;
    // The versions come first: another format may not parse as this one.
    let version = |key: &str| {
        value
            .get(key)
            .and_then(serde_json::Value::as_u64)
            .ok_or(PackageError::NotAPackage)
    };
    let format = version("format_version")?;
    if format != u64::from(FORMAT_VERSION) {
        return Err(PackageError::Format(format));
    }
    let schema = version("schema_version")?;
    if schema != u64::from(SCHEMA_VERSION) {
        return Err(PackageError::Schema(schema));
    }
    // Unknown keys are ignored: they are additions within this format.
    let manifest: PackageManifest = serde_json::from_value(value)
        .map_err(|e| PackageError::Damaged(format!("{MANIFEST}: {e}")))?;

    // Scenes set all their appearance themselves, so it follows from them alone (R-14).
    let settings = manifest.settings.to_settings(manifest.resolution);
    let mut scenes = Vec::with_capacity(manifest.scenes.len());
    let mut baked = Vec::with_capacity(manifest.scenes.len());
    for listed in &manifest.scenes {
        let value = json_entry(&mut archive, &listed.file)?;
        let found = value
            .get("schema_version")
            .and_then(serde_json::Value::as_u64);
        if let Some(found) = found.filter(|v| *v != u64::from(SCHEMA_VERSION)) {
            return Err(PackageError::Schema(found));
        }
        let scene = scene_from_value(&listed.name, value)
            .map_err(|e| PackageError::Damaged(format!("{}: {e}", listed.file)))?
            .with_appearance(&settings);
        if scene.id() != &listed.id {
            return Err(PackageError::Damaged(format!(
                "{} holds scene {}, not {}",
                listed.file,
                scene.id(),
                listed.id
            )));
        }
        let results = match &listed.baked {
            Some(name) => {
                let value = json_entry(&mut archive, name)?;
                Some(
                    serde_json::from_value::<BakedScene>(value)
                        .map_err(|e| PackageError::Damaged(format!("{name}: {e}")))?,
                )
            }
            None => None,
        };
        if results.is_none() && has_calls(&scene) {
            return Err(PackageError::NoBake(listed.name.clone()));
        }
        scenes.push(scene);
        baked.push(results);
    }
    if scenes.is_empty() {
        return Err(PackageError::Damaged("it has no scenes".to_string()));
    }

    let mut images = BTreeMap::new();
    for image in manifest.images.values() {
        for name in std::iter::once(&image.file).chain(image.links.values()) {
            if !images.contains_key(name) {
                images.insert(name.clone(), entry(&mut archive, name)?);
            }
        }
    }
    let mut fonts = BTreeMap::new();
    for font in &manifest.fonts {
        if !fonts.contains_key(&font.file) {
            fonts.insert(font.file.clone(), entry(&mut archive, &font.file)?);
        }
    }
    let mut formulas = BTreeMap::new();
    for formula in manifest.formulas.values() {
        if !formulas.contains_key(&formula.file) {
            formulas.insert(formula.file.clone(), entry(&mut archive, &formula.file)?);
        }
    }
    // A formula that is not listed could not be drawn, since the player does not typeset.
    for scene in &scenes {
        let mut absent = None;
        for element in scene.elements() {
            element.walk_formulas(&mut |source| {
                if !source.trim().is_empty() && !manifest.formulas.contains_key(source) {
                    absent.get_or_insert_with(|| source.to_string());
                }
            });
        }
        if let Some(source) = absent {
            return Err(PackageError::Missing(format!("formula \"{source}\"")));
        }
    }
    Ok(Package {
        manifest,
        scenes,
        baked,
        images,
        fonts,
        formulas,
    })
}
