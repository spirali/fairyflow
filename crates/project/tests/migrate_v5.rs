//! Schema 4 → 5: lines and arrows become paths (feature 012, FR-005, research R-03).

use ff2_core::{ElementId, ElementKind, Path, Placement};
use ff2_project::migrate::migrate_scene;
use ff2_project::open_or_create;
use std::fs;
use std::path::{Path as FsPath, PathBuf};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/schema4-lines-arrows")
}

fn copy_fixture(target: &FsPath) {
    fs::create_dir_all(target.join("scenes")).unwrap();
    fs::copy(fixture().join("project.toml"), target.join("project.toml")).unwrap();
    fs::copy(
        fixture().join("scenes/scene-1.json"),
        target.join("scenes/scene-1.json"),
    )
    .unwrap();
}

fn path_of(project: &ff2_project::LoadedProject, id: &str) -> Path {
    let scene = &project.document.scenes()[0];
    match scene
        .element(&ElementId::parse(id).unwrap())
        .unwrap()
        .kind()
    {
        ElementKind::Path(path) => path.clone(),
        other => panic!("{id} is a {}", other.name()),
    }
}

#[test]
fn the_migrated_scene_file_renames_only() {
    let text = fs::read_to_string(fixture().join("scenes/scene-1.json")).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    migrate_scene(&mut value, 4, &ff2_core::Defaults::default()).unwrap();
    insta::assert_snapshot!(serde_json::to_string_pretty(&value).unwrap());
}

#[test]
fn every_line_and_arrow_becomes_a_path_with_the_same_values() {
    let original: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(fixture().join("scenes/scene-1.json")).unwrap())
            .unwrap();
    let dir = tempfile::tempdir().unwrap();
    copy_fixture(dir.path());
    let project = open_or_create(dir.path()).ok().expect("the fixture opens");
    let scene = &project.document.scenes()[0];

    let line = path_of(&project, "line1");
    assert!(!line.is_pinned());
    assert!(!line.shows_heads());
    let nodes = line.shape().nodes();
    assert_eq!(nodes.len(), 2);
    let source = original["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == "line1")
        .unwrap();
    assert_eq!(nodes[1].x().to_f64(), source["dx"].as_f64().unwrap());
    assert_eq!(nodes[1].y().to_f64(), source["dy"].as_f64().unwrap());

    for id in ["arrow1", "arrow2", "arrow3"] {
        let arrow = path_of(&project, id);
        assert!(arrow.is_pinned(), "{id} keeps its end");
        assert!(arrow.end_head().is_shown(), "{id} keeps its head");
    }
    let tied = path_of(&project, "arrow2");
    assert!(tied.end().unwrap().is_attached());
    let element = scene.element(&ElementId::parse("arrow2").unwrap()).unwrap();
    assert!(matches!(element.placement(), Placement::Relative(_)));

    let moving = scene.element(&ElementId::parse("arrow3").unwrap()).unwrap();
    for property in ["end_x", "end_y", "shape"] {
        assert!(
            moving.tracks().keys().any(|p| p.name() == property),
            "arrow3 keeps its {property} track"
        );
    }
    // Names and IDs are kept.
    assert_eq!(element.name(), Some("tied"));
}
