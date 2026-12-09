//! Exporting the talk fixture as a package (feature 014, US1; FR-001 to FR-011).

mod support;

use fairyflow_core::{
    Color, ColorRef, ConstValue, Coord, ElementId, NoCalls, NumberRef, Ratio, SceneId, Settings,
    evaluate_with,
};
use fairyflow_export::{ExportError, MissingKind};
use fairyflow_package::ImageFormat;
use fairyflow_raster::RenderContext;
use support::{Project, flattened, read};

const LOGO: &str = "../export_talk_shared/logo.svg";

fn missing(error: ExportError) -> Vec<String> {
    match error {
        ExportError::Missing { items, bake } => {
            assert!(bake.is_empty());
            items.iter().map(ToString::to_string).collect()
        }
        other => panic!("{other}"),
    }
}

#[test]
fn the_package_holds_every_scene_with_its_stops() {
    let project = Project::talk();
    let report = project.export().unwrap();
    assert_eq!(report.path, project.root.join("export/export_talk.ffpkg"));
    assert_eq!((report.scenes, report.stops, report.calls), (3, 9, 0));
    assert_eq!(report.warnings, []);
    assert_eq!(report.bytes, std::fs::metadata(&report.path).unwrap().len());
    let package = read(&report);
    let stops: Vec<(&str, usize)> = package
        .manifest
        .scenes
        .iter()
        .map(|s| (s.name.as_str(), s.stops))
        .collect();
    assert_eq!(stops, [("intro", 4), ("code", 3), ("outro", 2)]);
    assert_eq!(package.scenes, flattened(&project.document()));
    assert!(package.baked.iter().all(Option::is_none));
}

#[test]
fn every_face_used_is_embedded_and_names_resolve() {
    let project = Project::talk();
    let package = read(&project.export().unwrap());
    let families: Vec<&str> = package
        .manifest
        .fonts
        .iter()
        .map(|f| f.family.as_str())
        .collect();
    // The title's face from the project's font folder, the aliased monospace face and the face
    // the symbol fell back to.
    let title = std::fs::read(project.root.join("fonts/DejaVuSans-Bold.ttf")).unwrap();
    assert!(package.fonts.values().any(|data| *data == title));
    assert!(families.contains(&"DejaVu Sans Mono"), "{families:?}");
    assert_eq!(
        package.manifest.generic_families["monospace"],
        "DejaVu Sans Mono"
    );
    let fallback: Vec<&String> = package
        .manifest
        .fallbacks
        .iter()
        .flat_map(|f| &f.families)
        .collect();
    assert!(!fallback.is_empty());
    for family in fallback {
        assert!(families.contains(&family.as_str()), "{family}");
    }
}

#[test]
fn only_the_settings_evaluation_reads_are_carried() {
    let project = Project::talk();
    let settings = read(&project.export().unwrap()).manifest.settings;
    assert_eq!(
        settings.background,
        ColorRef::Literal(Color::from_rgba8(0x14, 0x15, 0x1f, 0xff))
    );
    assert_eq!(settings.background, Settings::default().background);
    let accent = ConstValue::Color(Color::from_rgba8(233, 196, 106, 255));
    let spacing = ConstValue::Number(Ratio::from_f64(24.0).unwrap());
    assert_eq!(
        settings
            .constants
            .iter()
            .map(|(n, v)| (n.as_str(), &v.0))
            .collect::<Vec<_>>(),
        [("accent", &accent), ("spacing", &spacing)]
    );
}

#[test]
fn images_are_stored_once_as_they_are_shown() {
    let project = Project::talk();
    let package = read(&project.export().unwrap());
    let images = &package.manifest.images;
    // The logo is used twice and listed once.
    assert_eq!(
        images.keys().collect::<Vec<_>>(),
        [LOGO, "assets/drawing1.kra"]
    );
    let logo = &images[LOGO];
    assert_eq!(logo.format, ImageFormat::Svg);
    let original = std::fs::read(project.root.join(LOGO)).unwrap();
    assert_eq!(package.images[&logo.file], original);
    // The file the SVG links is an entry of its own.
    let photo = std::fs::read(project.root.join("../export_talk_shared/photo.png")).unwrap();
    assert_eq!(logo.links.keys().collect::<Vec<_>>(), ["photo.png"]);
    assert_eq!(package.images[&logo.links["photo.png"]], photo);
    // A Krita drawing is its merged image.
    let drawing = &images["assets/drawing1.kra"];
    assert_eq!(drawing.format, ImageFormat::Png);
    assert!(package.images[&drawing.file].starts_with(b"\x89PNG"));
    assert_eq!(package.images.len(), 3);
}

#[test]
fn identical_images_under_two_names_are_stored_once() {
    let project = Project::talk();
    std::fs::copy(
        project.root.join(LOGO),
        project.root.join("assets/same.svg"),
    )
    .unwrap();
    std::fs::copy(
        project.root.join("../export_talk_shared/photo.png"),
        project.root.join("assets/photo.png"),
    )
    .unwrap();
    project.edit(
        "scenes/outro.json",
        &format!("\"{LOGO}\",\n      \"w\": 300"),
        "\"assets/same.svg\",\n      \"w\": 300",
    );
    let package = read(&project.export().unwrap());
    let images = &package.manifest.images;
    assert_eq!(images.len(), 3);
    assert_eq!(images[LOGO].file, images["assets/same.svg"].file);
    assert_eq!(package.images.len(), 3);
}

#[test]
fn a_second_export_is_byte_identical() {
    let project = Project::talk();
    let path = project.export().unwrap().path;
    let first = std::fs::read(&path).unwrap();
    project.export().unwrap();
    assert!(first == std::fs::read(&path).unwrap());
}

#[test]
fn a_missing_image_stops_the_export_and_leaves_the_old_file() {
    let project = Project::talk();
    let path = project.export().unwrap().path;
    let before = std::fs::read(&path).unwrap();
    let logo = project.root.join(LOGO);
    std::fs::rename(&logo, logo.with_extension("away")).unwrap();
    assert_eq!(
        missing(project.export().unwrap_err()),
        [format!("image \"{LOGO}\": not found (scenes: outro)")]
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn a_missing_linked_file_stops_the_export() {
    let project = Project::talk();
    std::fs::remove_file(project.root.join("../export_talk_shared/photo.png")).unwrap();
    assert_eq!(
        missing(project.export().unwrap_err()),
        [format!(
            "image \"photo.png\" (linked from \"{LOGO}\"): not found (scenes: outro)"
        )]
    );
    assert!(!project.root.join("export").exists());
}

#[test]
fn an_undecodable_image_is_reported() {
    let project = Project::talk();
    std::fs::write(project.root.join("assets/drawing1.kra"), b"not a drawing").unwrap();
    assert_eq!(
        missing(project.export().unwrap_err()),
        ["image \"assets/drawing1.kra\": could not be decoded (scenes: outro)"]
    );
}

#[test]
fn a_missing_font_stops_the_export() {
    let project = Project::talk();
    project.edit("scenes/intro.json", "\"DejaVu Sans\"", "\"No Such Font\"");
    let error = project.export().unwrap_err();
    let ExportError::Missing { items, .. } = &error else {
        panic!("{error}");
    };
    assert_eq!(items[0].kind, MissingKind::Font);
    assert_eq!(
        missing(error),
        ["font \"No Such Font\": font not found (scenes: intro)"]
    );
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_written_gives_a_write_error() {
    use std::os::unix::fs::PermissionsExt;
    let project = Project::talk();
    let path = project.export().unwrap().path;
    let before = std::fs::read(&path).unwrap();
    let folder = path.parent().unwrap();
    let set = |mode| {
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    set(0o555);
    let result = project.export();
    set(0o755);
    let error = result.unwrap_err();
    assert!(matches!(&error, ExportError::Write { path: p, .. } if *p == path));
    assert!(
        error
            .to_string()
            .ends_with("the old file was left unchanged"),
        "{error}"
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn a_cycle_between_bindings_is_a_warning_and_the_talk_is_exported() {
    let project = Project::talk();
    // The bar's x reads its width and its width reads its x.
    project.edit(
        "scenes/intro.json",
        "\"=\": \"spacing * 4\",\n          \"fallback\": 0\n        }",
        "\"=\": \"bar.w\",\n          \"fallback\": 0\n        },\n        \"w\": {\n          \
         \"=\": \"bar.x\",\n          \"fallback\": 600\n        }",
    );
    let report = project.export().unwrap();
    assert_eq!(
        report.warnings,
        [(
            "intro".to_string(),
            "cycle between the bindings of bar.w and bar.x".to_string()
        )]
    );
    assert!(read(&report).scenes[0].id() == &SceneId::parse("intro").unwrap());
}

#[test]
fn an_interrupted_export_writes_nothing() {
    let project = Project::talk();
    let document = project.document();
    // Interrupted at each of the first few places the export asks.
    for after in [0usize, 1, 3, 8] {
        let asked = std::cell::Cell::new(0);
        let result = fairyflow_export::export_package(&fairyflow_export::Request {
            document: &document,
            root: &project.root,
            target: None,
            calls: &fairyflow_core::NoCalls,
            stale: &[],
            interrupted: &|| {
                asked.set(asked.get() + 1);
                asked.get() > after
            },
            system_fonts: true,
        });
        assert_eq!(result.unwrap_err(), ExportError::Interrupted, "{after}");
        assert!(!project.root.join("export").exists());
    }
}

/// Feature 028, FR-023: a package carries no styles and still looks as the editor does.
#[test]
fn a_styled_element_is_exported_with_its_look_and_without_its_style() {
    let project = Project::talk();
    project.edit(
        "project.toml",
        "spacing = 24\n",
        "spacing = 24\nbig = 120\n\n[styles.loud]\nsize = \"big\"\ncolor = \"accent\"\n",
    );
    project.edit(
        "scenes/intro.json",
        "\"size\": 96,\n      \"weight\": 700,\n      \"italic\": false,\n      \"color\": \"#ffffffff\",",
        "\"style\": \"loud\",\n      \"weight\": 700,",
    );
    let document = project.document();
    let report = project.export().unwrap();
    let package = read(&report);

    let mut archive = zip::ZipArchive::new(std::fs::File::open(&report.path).unwrap()).unwrap();
    let mut manifest = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("package.json").unwrap(), &mut manifest)
        .unwrap();
    assert!(!manifest.contains("\"styles\""), "{manifest}");
    let title = ElementId::new("text", 1);
    let packed = package.scenes[0].element(&title).unwrap();
    assert_eq!(packed.style(), None);
    assert_eq!(
        packed.own().size,
        Some(NumberRef::Literal(Coord::from_pixels(120)))
    );

    let context = RenderContext::new(&[project.root.join("fonts")], true);
    let settings = package
        .manifest
        .settings
        .to_settings(package.manifest.resolution);
    let original = &document.scenes()[0];
    let place = document.place_for(original);
    for segment in [1, 2] {
        let resolve = |scene, settings| {
            evaluate_with(
                scene, settings, segment, 0.0, &context, &NoCalls, &place, false,
            )
        };
        let ours = resolve(&package.scenes[0], &settings);
        let theirs = resolve(original, document.settings());
        assert_eq!(ours.elements, theirs.elements, "segment {segment}");
    }
}
