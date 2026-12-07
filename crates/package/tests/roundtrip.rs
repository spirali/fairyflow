//! Package format 3: round trip, determinism, layout, the manifest and the reader's refusals
//! (contracts/package-format.md; FR-009, FR-010, FR-021, FR-034).

use fairyflow_core::bake::{BakedScene, bake_scene};
use fairyflow_core::eval::NullMeasurer;
use fairyflow_core::expr::{EvalValue, Problem};
use fairyflow_core::format::{SCHEMA_VERSION, write_scene};
use fairyflow_core::{
    CallSite, Calls, Color, ColorRef, ConstValue, Coord, Element, ElementId, ElementKind, Expr,
    Math, Moment, Place, Placement, PropKey, Ratio, Reader, Rect, Scene, SceneId, Settings, Value,
};
use fairyflow_package::{
    Constant, FallbackEntry, FontEntry, FormulaEntry, ImageEntry, ImageFormat, PackageError,
    PackageManifest, PackageSettings, SceneEntry, content_name, read, write,
};
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

struct Constantly;

impl Calls for Constantly {
    fn call(
        &self,
        _: &CallSite,
        _: &str,
        _: &[EvalValue],
        _: Moment,
        _: &mut dyn Reader,
    ) -> Result<EvalValue, Problem> {
        Ok(EvalValue::Number(42.0))
    }

    fn has(&self, _: &str) -> bool {
        true
    }

    fn generation(&self) -> u64 {
        3
    }
}

fn rect(fill: ColorRef) -> Element {
    Element::new(
        ElementId::new("rect", 1),
        Placement::origin(),
        ElementKind::Rect(Rect::new(
            (Coord::from_pixels(10), Coord::from_pixels(10)),
            fill,
            None,
            Coord::ZERO,
        )),
    )
    .with_name("box")
}

fn formula(number: u64, source: &str) -> Element {
    Element::new(
        ElementId::new("math", number),
        Placement::origin(),
        ElementKind::Math(Math::new(source, Default::default())),
    )
}

fn plain() -> Scene {
    Scene::new(
        SceneId::parse("intro").unwrap(),
        "intro".to_string(),
        vec![
            rect(ColorRef::Named("accent".to_string())),
            // Listed out of order, one twice, and an empty one that no table lists.
            formula(1, "b^2"),
            formula(2, "a"),
            formula(3, "b^2"),
            formula(4, ""),
        ],
    )
}

/// A scene that calls a function.
fn calling() -> Scene {
    let expr = Expr::parse("wave(1)", PropKey::Y)
        .unwrap()
        .with_fallback(Value::Number(Ratio::ZERO));
    Scene::new(
        SceneId::parse("results").unwrap(),
        "results".to_string(),
        vec![rect(Color::from_rgba8(1, 2, 3, 255).into()).with_expr(PropKey::Y, expr)],
    )
}

fn settings() -> Settings {
    let background = ColorRef::Named("accent".to_string());
    Settings {
        background,
        // A package carries none.
        styles: Vec::new(),
        constants: vec![
            (
                "accent".to_string(),
                ConstValue::Color(Color::from_rgba8(233, 196, 106, 255)),
            ),
            (
                "spacing".to_string(),
                ConstValue::Number(Ratio::from_f64(24.0).unwrap()),
            ),
            (
                "brand".to_string(),
                ConstValue::Color(Color::from_rgba8(150, 138, 224, 255)),
            ),
            ("on".to_string(), ConstValue::Bool(true)),
            ("who".to_string(), ConstValue::Str("me".to_string())),
            (
                "mid".to_string(),
                ConstValue::Point(Coord::from_pixels(960), Coord::from_pixels(540)),
            ),
        ],
        ..Settings::default()
    }
}

struct Input {
    manifest: PackageManifest,
    scenes: Vec<(String, String)>,
    baked: Vec<(SceneId, BakedScene)>,
    images: Vec<(String, Vec<u8>)>,
    fonts: Vec<(String, Vec<u8>)>,
    formulas: Vec<(String, Vec<u8>)>,
}

impl Input {
    fn write(&self) -> Vec<u8> {
        write(
            &self.manifest,
            &self.scenes,
            &self.baked,
            &self.images,
            &self.fonts,
            &self.formulas,
        )
    }
}

fn input() -> Input {
    let scenes = [plain(), calling()];
    let settings = settings();
    let (mut baked, _) = bake_scene(
        &scenes[1],
        &settings,
        &NullMeasurer,
        &Constantly,
        &Place::alone(&scenes[1]),
        &mut |_, _| {},
    );
    baked.revision = 7;
    let svg = b"<svg/>".to_vec();
    let png = b"\x89PNG not really".to_vec();
    let jpeg = b"jpeg bytes".to_vec();
    let font = b"font bytes".to_vec();
    let svg_name = content_name("images", &svg, "svg");
    let png_name = content_name("images", &png, "png");
    let jpeg_name = content_name("images", &jpeg, "jpeg");
    let font_name = content_name("fonts", &font, "ttf");
    // Two sources with the same drawing share its file.
    let drawing = b"<svg viewBox='0 0 1 1'/>".to_vec();
    let drawing_name = content_name("formulas", &drawing, "svg");
    let entry = |width: f64| FormulaEntry {
        file: drawing_name.clone(),
        width,
        height: 0.893,
        baseline: 0.684,
    };
    let manifest = PackageManifest {
        format_version: fairyflow_package::FORMAT_VERSION,
        schema_version: SCHEMA_VERSION,
        generator: "fairyflow 2.0.0".to_string(),
        resolution: (1920, 1080),
        settings: PackageSettings::from_settings(&settings),
        scenes: scenes
            .iter()
            .enumerate()
            .map(|(i, s)| SceneEntry {
                file: format!("scenes/{i:03}.json"),
                id: s.id().clone(),
                name: s.name().to_string(),
                stops: 2,
                baked: (i == 1).then(|| format!("baked/{}.json", s.id())),
            })
            .collect(),
        images: BTreeMap::from([
            (
                "../shared/logo.svg".to_string(),
                ImageEntry {
                    file: svg_name.clone(),
                    format: ImageFormat::Svg,
                    links: BTreeMap::from([("photo.jpg".to_string(), jpeg_name.clone())]),
                },
            ),
            (
                "assets/drawing.kra".to_string(),
                ImageEntry {
                    file: png_name.clone(),
                    format: ImageFormat::Png,
                    links: BTreeMap::new(),
                },
            ),
        ]),
        fonts: vec![FontEntry {
            file: font_name.clone(),
            index: 0,
            family: "Some Sans".to_string(),
        }],
        generic_families: BTreeMap::from([("sans-serif".to_string(), "Some Sans".to_string())]),
        fallbacks: vec![FallbackEntry {
            script: "Latn".to_string(),
            locale: None,
            families: vec!["Some Sans".to_string()],
        }],
        typst_version: "0.15.1".to_string(),
        formulas: BTreeMap::from([
            ("b^2".to_string(), entry(1.017)),
            ("a".to_string(), entry(0.529)),
        ]),
    };
    Input {
        manifest,
        scenes: scenes
            .iter()
            .enumerate()
            .map(|(i, s)| (format!("scenes/{i:03}.json"), write_scene(s)))
            .collect(),
        baked: vec![(scenes[1].id().clone(), baked)],
        images: vec![(svg_name, svg), (png_name, png), (jpeg_name, jpeg)],
        fonts: vec![(font_name, font)],
        formulas: vec![(drawing_name, drawing)],
    }
}

#[test]
fn a_package_reads_back_as_written() {
    let input = input();
    let package = read(&input.write()).unwrap();
    assert_eq!(package.manifest, input.manifest);
    assert_eq!(package.scenes, [plain(), calling()]);
    // Everything evaluation reads is carried; this fixture changes nothing else.
    assert_eq!(
        package.manifest.settings.to_settings((1920, 1080)),
        settings()
    );
    assert_eq!(package.baked[0], None);
    let baked = package.baked[1].as_ref().unwrap();
    assert_eq!(baked.sites, input.baked[0].1.sites);
    assert_eq!(package.images, input.images.iter().cloned().collect());
    assert_eq!(package.fonts, input.fonts.iter().cloned().collect());
    assert_eq!(package.formulas, input.formulas.iter().cloned().collect());
}

#[test]
fn a_formula_is_listed_and_its_file_present() {
    let bytes = input().write();
    let file = input().formulas[0].0.clone();
    assert_eq!(
        read(&rebuilt(&bytes, &file, |_| None)).unwrap_err(),
        PackageError::Missing(file)
    );
    let mut unlisted = input();
    unlisted.manifest.formulas.remove("a");
    assert_eq!(
        read(&unlisted.write()).unwrap_err(),
        PackageError::Missing("formula \"a\"".to_string())
    );
}

#[test]
fn only_what_evaluation_reads_is_carried() {
    let mut changed = settings();
    changed.styles = Settings::default().styles;
    changed.fonts.paths = vec!["fonts".to_string()];
    changed
        .editors
        .insert("svg".to_string(), vec!["inkscape".to_string()]);
    let read_back = PackageSettings::from_settings(&changed).to_settings((1920, 1080));
    assert_eq!(read_back, settings());
}

#[test]
fn writing_twice_gives_the_same_bytes() {
    assert_eq!(input().write(), input().write());
}

#[test]
fn session_only_fields_of_a_bake_do_not_reach_the_package() {
    let first = input();
    assert_eq!(first.baked[0].1.generations["wave"], 3);
    let mut second = input();
    second.baked[0].1.revision = 99;
    second.baked[0].1.generations.insert("wave".to_string(), 8);
    let bytes = first.write();
    assert_eq!(bytes, second.write());
    let package = read(&bytes).unwrap();
    let baked = package.baked[1].as_ref().unwrap();
    assert_eq!(baked.revision, 0);
    assert_eq!(baked.generations["wave"], 0);
}

#[test]
fn entries_are_sorted_dated_1980_and_compressed_by_kind() {
    let bytes = input().write();
    let mut archive = ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();
    let mut names = Vec::new();
    for index in 0..archive.len() {
        let file = archive.by_index(index).unwrap();
        let name = file.name().unwrap().to_string();
        let date = file.last_modified().unwrap();
        assert_eq!(
            (date.year(), date.month(), date.day()),
            (1980, 1, 1),
            "{name}"
        );
        assert_eq!(
            (date.hour(), date.minute(), date.second()),
            (0, 0, 0),
            "{name}"
        );
        assert_eq!(file.unix_mode().unwrap() & 0o777, 0o644, "{name}");
        assert!(
            file.extra_data().is_none_or(|data| data.is_empty()),
            "{name}"
        );
        let stored = name.ends_with(".png") || name.ends_with(".jpeg");
        let method = if stored {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        assert_eq!(file.compression(), method, "{name}");
        names.push(name);
    }
    let mut ordered = names.clone();
    ordered.sort();
    assert_eq!(names, ordered);
    assert!(names.contains(&"package.json".to_string()));
}

fn text_of(bytes: &[u8], name: &str) -> String {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut text = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

#[test]
fn the_manifest_is_pinned() {
    insta::assert_snapshot!(text_of(&input().write(), "package.json"));
}

#[test]
fn content_names_come_from_the_content() {
    assert_eq!(
        content_name("images", b"abc", "png"),
        "images/ba7816bf8f01cfea.png"
    );
}

/// The package with one entry changed, or removed with `None`.
fn rebuilt(bytes: &[u8], name: &str, change: impl Fn(String) -> Option<String>) -> Vec<u8> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).unwrap();
        let entry = file.name().unwrap().to_string();
        let mut content = Vec::new();
        file.read_to_end(&mut content).unwrap();
        if entry == name {
            match change(String::from_utf8_lossy(&content).into_owned()) {
                Some(text) => content = text.into_bytes(),
                None => continue,
            }
        }
        zip.start_file(entry, SimpleFileOptions::default()).unwrap();
        zip.write_all(&content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn manifest_with(key: &str, value: serde_json::Value) -> Vec<u8> {
    rebuilt(&input().write(), "package.json", |text| {
        let mut json: serde_json::Value = serde_json::from_str(&text).unwrap();
        json[key] = value.clone();
        Some(json.to_string())
    })
}

fn refusal(bytes: &[u8]) -> String {
    read(bytes).unwrap_err().to_string()
}

#[test]
fn another_format_version_is_refused() {
    for version in [2, 1] {
        assert_eq!(
            refusal(&manifest_with("format_version", version.into())),
            format!(
                "this package is format {version}; this player plays format 3 only; \
                 export it again from its project"
            )
        );
    }
}

#[test]
fn another_scene_schema_is_refused_naming_both() {
    let message = refusal(&manifest_with("schema_version", 7.into()));
    assert!(message.contains("scene schema 7"), "{message}");
    assert!(
        message.contains(&format!("scene schema {SCHEMA_VERSION} only")),
        "{message}"
    );
}

#[test]
fn a_missing_entry_is_named() {
    let input = input();
    let bytes = input.write();
    let names = [
        "scenes/000.json".to_string(),
        "baked/results.json".to_string(),
        input.images[0].0.clone(),
        // A linked file.
        input.images[2].0.clone(),
        input.fonts[0].0.clone(),
    ];
    for name in names {
        let damaged = rebuilt(&bytes, &name, |_| None);
        assert_eq!(
            read(&damaged).unwrap_err(),
            PackageError::Missing(name.clone()),
        );
        assert_eq!(
            refusal(&damaged),
            format!("damaged package: {name} is missing")
        );
    }
}

#[test]
fn a_scene_that_calls_functions_needs_its_bake() {
    let mut input = input();
    input.manifest.scenes[1].baked = None;
    assert_eq!(
        refusal(&input.write()),
        "damaged package: scene results calls functions but has no baked results"
    );
}

#[test]
fn other_files_are_not_packages() {
    assert_eq!(refusal(b"not a zip"), "not a valid package");
    let empty = ZipWriter::new(Cursor::new(Vec::new()))
        .finish()
        .unwrap()
        .into_inner();
    assert_eq!(refusal(&empty), "not a valid package");
    let bytes = input().write();
    assert_eq!(
        refusal(&rebuilt(&bytes, "package.json", |_| None)),
        "not a valid package"
    );
}

#[test]
fn unknown_keys_are_ignored() {
    assert!(read(&manifest_with("notes", "later".into())).is_ok());
}

#[test]
fn constants_keep_their_types() {
    for (name, value) in settings().constants {
        let json = serde_json::to_string(&Constant(value.clone())).unwrap();
        let back: Constant = serde_json::from_str(&json).unwrap();
        assert_eq!(back.0, value, "{name}: {json}");
    }
}
