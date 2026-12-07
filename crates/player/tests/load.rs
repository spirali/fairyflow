//! Loading a package into a talk (feature 014, US2; FR-010, FR-021, FR-034, FR-037).

mod support;

use fairyflow_core::{Color, ColorRef, ElementId, ElementKind};
use fairyflow_player::{LoadedTalk, PlayerError};
use std::io::{Cursor, Read, Write};
use support::{Project, extras_package, talk_package};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

#[test]
fn the_talk_has_the_scenes_stops_and_places_of_the_original() {
    let (project, bytes) = talk_package();
    let document = project.document();
    let talk = LoadedTalk::from_bytes(&bytes).unwrap();
    assert_eq!(talk.scenes(), support::fixtures::flattened(&document));
    assert_eq!(talk.stops(), fairyflow_core::stops(&document));
    assert_eq!(talk.stops().len(), 9);
    for (index, scene) in document.scenes().iter().enumerate() {
        assert_eq!(Some(talk.place(index)), document.place_of(scene.id()));
    }
    // No system fonts: only the families the package holds.
    assert!(talk.context().has_family("DejaVu Sans Mono"));
    assert!(!talk.context().has_family("DejaVu Serif"));
}

#[test]
fn color_names_and_constants_resolve_as_in_the_editor() {
    let (project, bytes) = talk_package();
    let talk = LoadedTalk::from_bytes(&bytes).unwrap();
    let document = project.document();
    let settings = talk.settings();
    assert_eq!(
        settings.resolve(&ColorRef::Named("accent".to_string())),
        Color::from_rgba8(233, 196, 106, 255)
    );
    assert_eq!(settings.constants, document.settings().constants);
    // The bar's position is bound to the constant, its fill is the color name.
    let bar = talk.evaluate(0, 0, 0.0);
    let bar = bar.get(&ElementId::new("rect", 1)).unwrap();
    assert_eq!(bar.local_bounds.x, 0.0);
    assert_eq!(bar.transform.apply_bounds(bar.local_bounds).x, 96.0);
}

#[test]
fn nothing_is_read_from_the_project_folder() {
    let (project, bytes) = talk_package();
    let talk = LoadedTalk::from_bytes(&bytes).unwrap();
    let outro = talk.stops()[7];
    let wanted = talk.still(outro, 640, 360);
    drop(project);
    // The same image paths in a talk loaded after the project is gone.
    let talk = LoadedTalk::from_bytes(&bytes).unwrap();
    let frame = talk.still(outro, 640, 360);
    assert!(frame.data() == wanted.data());
    let images: Vec<String> = talk.scenes()[2]
        .elements()
        .iter()
        .filter_map(|e| match e.kind() {
            ElementKind::Image(image) => Some(image.path().to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(images.len(), 3);
    for path in images {
        assert!(
            fairyflow_raster::image_cache::load_image_checked(talk.context(), &path).is_ok(),
            "{path}"
        );
        assert!(!std::path::Path::new(&path).exists());
    }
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

fn manifest(bytes: &[u8], change: impl Fn(&mut serde_json::Value)) -> Vec<u8> {
    rebuilt(bytes, "package.json", |text| {
        let mut json: serde_json::Value = serde_json::from_str(&text).unwrap();
        change(&mut json);
        Some(json.to_string())
    })
}

fn refusal(bytes: &[u8]) -> String {
    match LoadedTalk::from_bytes(bytes) {
        Ok(_) => panic!("loaded"),
        Err(error) => {
            assert_eq!(error.exit_code(), 2);
            error.to_string()
        }
    }
}

#[test]
fn a_package_that_cannot_be_played_is_refused_with_the_reason() {
    let (_project, bytes) = talk_package();
    assert!(
        refusal(&manifest(&bytes, |m| m["format_version"] = 1.into()))
            .starts_with("this package is format 1; this player plays format 3 only")
    );
    assert!(
        refusal(&manifest(&bytes, |m| m["schema_version"] = 3.into()))
            .starts_with("this package has scene schema 3")
    );
    assert_eq!(
        refusal(&rebuilt(&bytes, "scenes/001.json", |_| None)),
        "damaged package: scenes/001.json is missing"
    );
    assert_eq!(
        refusal(&manifest(&bytes, |m| {
            m["images"]
                .as_object_mut()
                .unwrap()
                .remove("assets/drawing1.kra");
        })),
        "damaged package: image \"assets/drawing1.kra\" is missing"
    );
    assert_eq!(refusal(b"hello"), "not a valid package");

    let (_project, extras) = extras_package();
    assert_eq!(
        refusal(&manifest(&extras, |m| {
            m["scenes"][0].as_object_mut().unwrap().remove("baked");
        })),
        "damaged package: scene waves calls functions but has no baked results"
    );
}

#[test]
fn the_start_is_checked_before_any_window_opens() {
    let project = Project::talk();
    let path = project.export().unwrap().path;
    assert_eq!(
        fairyflow_player::load(&path, None, None)
            .unwrap()
            .position
            .scene,
        0
    );
    assert_eq!(
        fairyflow_player::load(&path, Some(3), None)
            .unwrap()
            .position
            .scene,
        2
    );
    for scene in [-1, 0, 4, 9] {
        let error = fairyflow_player::load(&path, Some(scene), None)
            .err()
            .unwrap();
        assert!(matches!(error, PlayerError::SceneRange { .. }));
        assert_eq!(
            error.to_string(),
            format!("--scene must be 1 to 3, got {scene}")
        );
    }
    let player = fairyflow_player::load(&path, Some(1), Some(1)).unwrap();
    assert_eq!(player.frame_moment().segment, 0);
    let count = player.talk.scenes()[0].segments().len();
    // The stop before the segment: the end of the previous one, so Next plays it.
    let player = fairyflow_player::load(&path, Some(1), Some(count as i64)).unwrap();
    let previous = f64::from(player.talk.scenes()[0].durations()[count - 2]);
    assert_eq!(
        (player.frame_moment().segment, player.frame_moment().ms),
        (count - 2, previous)
    );
    for segment in [0, count as i64 + 1] {
        let error = fairyflow_player::load(&path, Some(1), Some(segment))
            .err()
            .unwrap();
        assert_eq!(
            error.to_string(),
            format!("--segment must be 1 to {count}, got {segment}")
        );
    }
    let nowhere = project.root.join("no.ffpkg");
    let error = fairyflow_player::load(&nowhere, None, None)
        .err()
        .unwrap()
        .to_string();
    assert!(
        error.starts_with(&format!("cannot open {}: ", nowhere.display())),
        "{error}"
    );
    let text = project.root.join("project.toml");
    assert_eq!(
        fairyflow_player::load(&text, None, None)
            .err()
            .unwrap()
            .to_string(),
        format!("{} is not a valid package", text.display())
    );
}
