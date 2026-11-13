//! Schema 3 → 4: stacks become groups with a direction (feature 011, FR-003).

use ff2_core::{Direction, ElementId, ElementKind, Group, Ratio};
use ff2_project::migrate::migrate_scene;
use ff2_project::open_or_create;
use std::fs;
use std::path::{Path, PathBuf};

fn copy_fixture(target: &Path) {
    let source =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/schema3-stacks");
    fs::create_dir_all(target.join("scenes")).unwrap();
    fs::copy(source.join("project.toml"), target.join("project.toml")).unwrap();
    fs::copy(
        source.join("scenes/scene-1.json"),
        target.join("scenes/scene-1.json"),
    )
    .unwrap();
}

fn ratio(value: f64) -> Ratio {
    Ratio::from_f64(value).unwrap()
}

fn group_of(project: &ff2_project::LoadedProject, id: &str) -> Group {
    let scene = &project.document.scenes()[0];
    match scene
        .element(&ElementId::parse(id).unwrap())
        .unwrap()
        .kind()
    {
        ElementKind::Group(group) => group.clone(),
        other => panic!("{id} is a {}", other.name()),
    }
}

#[test]
fn every_stack_becomes_a_group_with_the_same_layout() {
    let dir = tempfile::tempdir().unwrap();
    copy_fixture(dir.path());
    let project = open_or_create(dir.path()).ok().expect("the fixture opens");

    let bullets = group_of(&project, "stack1");
    assert_eq!(bullets.direction(), Some(Direction::Column));
    assert_eq!(bullets.align(), (ratio(0.5), ratio(0.5)));
    assert_eq!(bullets.gap().to_f64(), 24.0);
    assert!(bullets.reserve());

    let logos = group_of(&project, "stack2");
    assert_eq!(logos.direction(), Some(Direction::Row));
    assert_eq!(logos.align(), (ratio(0.5), ratio(0.0)));
    assert!(!logos.reserve());

    let inner = group_of(&project, "stack3");
    assert_eq!(inner.align(), (ratio(1.0), ratio(0.5)));

    let outer = group_of(&project, "stack4");
    assert_eq!(outer.align(), (ratio(0.0), ratio(0.5)));
    assert_eq!(group_of(&project, "group1").direction(), None);
}

#[test]
fn opening_leaves_the_files_alone_and_an_edit_writes_the_current_schema() {
    let dir = tempfile::tempdir().unwrap();
    copy_fixture(dir.path());
    let scene_file = dir.path().join("scenes/scene-1.json");
    let before = fs::read_to_string(&scene_file).unwrap();
    let mut project = open_or_create(dir.path()).ok().unwrap();
    assert_eq!(fs::read_to_string(&scene_file).unwrap(), before);

    let scene = project.document.scenes()[0].id().clone();
    project
        .document
        .apply(ff2_core::Op::RenameElement {
            scene: scene.clone(),
            id: ElementId::parse("stack1").unwrap(),
            name: Some("points".to_string()),
        })
        .unwrap();
    project
        .files
        .sync(&project.document, &[scene].into_iter().collect())
        .unwrap();
    let text = fs::read_to_string(&scene_file).unwrap();
    assert!(text.contains(&format!(
        "\"schema_version\": {}",
        ff2_core::format::SCHEMA_VERSION
    )));
    assert!(!text.contains("\"kind\": \"stack\""));
    assert!(
        text.contains("\"id\": \"stack1\""),
        "saved IDs are never renamed"
    );
}

#[test]
fn the_step_maps_alignment_per_axis_and_drops_defaults() {
    let mut value = serde_json::json!({
        "schema_version": 3,
        "id": "abc",
        "elements": [
            {"id": "stack1", "kind": "stack", "x": 0, "y": 0, "direction": "row",
             "align": "end", "gap": 0, "reserve": true, "children": [
                {"id": "stack2", "kind": "stack", "x": 0, "y": 0, "direction": "column",
                 "align": "center", "gap": 8, "reserve": false}
            ]}
        ]
    });
    migrate_scene(&mut value, 3, &ff2_core::Defaults::default()).unwrap();
    let outer = &value["elements"][0];
    assert_eq!(outer["kind"], "group");
    assert_eq!(outer["align"], serde_json::json!([0.5, 1.0]));
    assert!(outer.get("gap").is_none() && outer.get("reserve").is_none());
    let inner = &outer["children"][0];
    assert_eq!(inner["kind"], "group");
    assert!(
        inner.get("align").is_none(),
        "center on both axes is the default"
    );
    assert_eq!(inner["reserve"], false);
    assert_eq!(value["schema_version"], ff2_core::format::SCHEMA_VERSION);
}
