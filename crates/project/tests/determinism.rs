use fairyflow_core::Op;
use fairyflow_project::open_or_create;
use std::collections::HashSet;
use std::fs;

const MANIFEST: &str = r##"# My talk
schema_version = 9
resolution = [1920, 1080]
scenes = [
    # always first
    "one",
    "two",
]

[styles.shape]
fill = "#968ae0ff" # house color
"##;

const SCENE_ONE: &str = r##"{
  "schema_version": 9,
  "id": "sceneone",
  "elements": [
    {
      "id": "rect1",
      "name": "rect1",
      "kind": "rect",
      "x": 1,
      "y": 2,
      "w": 3,
      "h": 4,
      "fill": "#112233ff",
      "corner_radius": 0
    },
    {
      "id": "rect2",
      "name": "rect2",
      "kind": "rect",
      "x": 5,
      "y": 6,
      "w": 7,
      "h": 8,
      "fill": "#112233ff",
      "corner_radius": 0
    }
  ]
}
"##;
const SCENE_TWO: &str = r##"{
  "schema_version": 9,
  "id": "scenetwo",
  "elements": []
}
"##;

fn make() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("scenes")).unwrap();
    fs::write(dir.path().join("project.toml"), MANIFEST).unwrap();
    fs::write(dir.path().join("scenes/one.json"), SCENE_ONE).unwrap();
    fs::write(dir.path().join("scenes/two.json"), SCENE_TWO).unwrap();
    dir
}

#[test]
fn saving_an_unchanged_project_changes_nothing() {
    let dir = make();
    let mut project = open_or_create(dir.path()).ok().unwrap();
    let all: HashSet<_> = project
        .document
        .scenes()
        .iter()
        .map(|s| s.id().clone())
        .collect();
    project.files.sync(&project.document, &all).unwrap();
    assert_eq!(
        fs::read_to_string(dir.path().join("project.toml")).unwrap(),
        MANIFEST
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("scenes/one.json")).unwrap(),
        SCENE_ONE
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("scenes/two.json")).unwrap(),
        SCENE_TWO
    );
}

#[test]
fn moving_one_element_changes_only_its_entry_in_one_file() {
    let dir = make();
    let mut project = open_or_create(dir.path()).ok().unwrap();
    let scene = project.document.scenes()[0].id().clone();
    project
        .document
        .apply(Op::SetPlacement {
            scene: scene.clone(),
            id: fairyflow_core::ElementId::parse("rect2").unwrap(),
            placement: fairyflow_core::Placement::at(
                fairyflow_core::Coord::from_pixels(50),
                fairyflow_core::Coord::from_pixels(6),
            ),
        })
        .unwrap();
    project
        .files
        .sync(&project.document, &[scene].into_iter().collect())
        .unwrap();
    assert_eq!(
        fs::read_to_string(dir.path().join("project.toml")).unwrap(),
        MANIFEST
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("scenes/two.json")).unwrap(),
        SCENE_TWO
    );
    let text = fs::read_to_string(dir.path().join("scenes/one.json")).unwrap();
    assert_eq!(text, SCENE_ONE.replace("\"x\": 5", "\"x\": 50"));
}

#[test]
fn comments_survive_a_reorder() {
    let dir = make();
    let mut project = open_or_create(dir.path()).ok().unwrap();
    let id = project.document.scenes()[0].id().clone();
    project
        .document
        .apply(Op::MoveScene { id, index: 1 })
        .unwrap();
    project
        .files
        .sync(&project.document, &HashSet::new())
        .unwrap();
    let text = fs::read_to_string(dir.path().join("project.toml")).unwrap();
    for needle in ["# My talk", "# always first", "# house color"] {
        assert!(text.contains(needle), "{needle} lost from:\n{text}");
    }
    let reopened = open_or_create(dir.path()).ok().unwrap();
    assert_eq!(reopened.document.scenes()[0].name(), "two");
}

#[test]
fn reordering_a_one_line_list_keeps_normal_spacing() {
    let dir = make();
    let text = MANIFEST.replace(
        "scenes = [\n    # always first\n    \"one\",\n    \"two\",\n]",
        "scenes = [\"one\", \"two\"]",
    );
    fs::write(dir.path().join("project.toml"), &text).unwrap();
    let mut project = open_or_create(dir.path()).ok().unwrap();
    let id = project.document.scenes()[0].id().clone();
    let inverse = project
        .document
        .apply(Op::MoveScene { id, index: 1 })
        .unwrap();
    project
        .files
        .sync(&project.document, &HashSet::new())
        .unwrap();
    let moved = fs::read_to_string(dir.path().join("project.toml")).unwrap();
    assert!(moved.contains("scenes = [\"two\", \"one\"]"), "{moved}");
    project.document.apply(inverse).unwrap();
    project
        .files
        .sync(&project.document, &HashSet::new())
        .unwrap();
    assert_eq!(
        fs::read_to_string(dir.path().join("project.toml")).unwrap(),
        text
    );
}

/// Every file under `root`, with its bytes.
fn files_under(root: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(root).unwrap().to_path_buf();
                found.push((name, fs::read(path).unwrap()));
            }
        }
    }
    found.sort();
    found
}

#[test]
fn tracked_projects_without_dashes_save_byte_for_byte() {
    // Feature 027, SC-004: the documentation's example project, and one with solid strokes.
    let tracked = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for project in ["docs/example-project", "tests/fixtures/roundtrip_project"] {
        let source = tracked.join(project);
        let dir = tempfile::tempdir().unwrap();
        for (name, bytes) in files_under(&source) {
            let to = dir.path().join(name);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::write(to, bytes).unwrap();
        }
        let mut loaded = open_or_create(dir.path()).ok().unwrap();
        let scenes = loaded.document.scenes().iter();
        let all: HashSet<_> = scenes.map(|s| s.id().clone()).collect();
        loaded.files.sync(&loaded.document, &all).unwrap();
        for (name, bytes) in files_under(&source) {
            let saved = fs::read(dir.path().join(&name)).unwrap();
            assert!(saved == bytes, "{project}: {} changed", name.display());
        }
    }
}
