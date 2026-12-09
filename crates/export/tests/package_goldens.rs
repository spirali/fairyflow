//! A package renders as the editor does, with only what is in it (feature 014, US1; SC-001,
//! SC-006, R-07).

mod support;

use fairyflow_core::{Document, Scene, Settings, evaluate_with, stops};
use fairyflow_raster::{RenderContext, image_cache};
use std::path::Path;
use support::{Project, read};
use tiny_skia::Pixmap;

/// The context a player builds from a package, reading nothing but the package.
fn packaged(package: &fairyflow_package::Package) -> (RenderContext, Settings) {
    let manifest = &package.manifest;
    let fonts: Vec<(Vec<u8>, u32)> = manifest
        .fonts
        .iter()
        .map(|f| (package.fonts[&f.file].clone(), f.index))
        .collect();
    let fallbacks: Vec<_> = manifest
        .fallbacks
        .iter()
        .map(|f| (f.script.clone(), f.locale.clone(), f.families.clone()))
        .collect();
    let context = RenderContext::from_embedded(&fonts, &manifest.generic_families, &fallbacks);
    for (path, image) in &manifest.images {
        let links = image
            .links
            .iter()
            .map(|(href, entry)| (href.clone(), package.images[entry].clone()))
            .collect();
        context.set_svg_links(path, links);
        let file = image_cache::image_file(&context, path);
        let decoded = image_cache::decode_as(
            &context,
            &file,
            image.format.extension(),
            package.images[&image.file].clone(),
        )
        .unwrap();
        image_cache::install(&context, &file, decoded);
    }
    let settings = manifest.settings.to_settings(manifest.resolution);
    (context, settings)
}

fn frame(
    context: &RenderContext,
    settings: &Settings,
    document: &Document,
    scene: &Scene,
    segment: usize,
    ms: f64,
) -> Pixmap {
    let resolved = evaluate_with(
        scene,
        settings,
        segment,
        ms,
        context,
        &fairyflow_core::NoCalls,
        &document.place_for(scene),
        false,
    );
    fairyflow_raster::render(context, &resolved, settings, settings.resolution.0, None)
}

fn golden(name: &str, actual: &Pixmap) {
    let path = support::fixtures()
        .join("golden")
        .join(format!("{name}.png"));
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        actual.save_png(&path).unwrap();
        return;
    }
    let expected =
        Pixmap::load_png(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    if expected.data() != actual.data() {
        let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.actual.png"));
        actual.save_png(&out).unwrap();
        panic!("{name} differs; actual written to {}", out.display());
    }
}

#[test]
fn every_stop_of_the_package_renders_as_in_the_editor() {
    let project = Project::talk();
    let document = project.document();
    let package = read(&project.export().unwrap());
    // The project folder is gone: nothing can be read from it.
    let (editor, _) = RenderContext::for_project(&project.root, &document.settings().fonts, true);
    let wanted: Vec<Pixmap> = stops(&document)
        .iter()
        .map(|stop| {
            let scene = &document.scenes()[stop.scene];
            frame(
                &editor,
                document.settings(),
                &document,
                scene,
                stop.segment,
                stop.ms,
            )
        })
        .collect();
    std::fs::remove_dir_all(project.dir.path()).unwrap();

    let (context, settings) = packaged(&package);
    let talk = Document::new(settings.clone(), package.scenes.clone()).unwrap();
    let all = stops(&talk);
    assert_eq!(all.len(), 9);
    for (number, (stop, wanted)) in all.iter().zip(&wanted).enumerate() {
        let scene = &talk.scenes()[stop.scene];
        let actual = frame(&context, &settings, &talk, scene, stop.segment, stop.ms);
        assert!(
            actual.data() == wanted.data(),
            "stop {} ({}) differs from the editor's frame",
            number + 1,
            scene.name()
        );
        // The code scene's symbol is drawn in a font of the system's choosing, so only the
        // other scenes have images that are the same on every machine.
        if scene.name() != "code" {
            golden(&format!("export_talk_stop{}", number + 1), &actual);
        }
    }
}
