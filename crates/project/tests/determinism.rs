use ff2_core::Op;
use ff2_project::open_or_create;
use std::collections::HashSet;
use std::fs;

const MANIFEST: &str = r##"# My talk
schema_version = 7
resolution = [1920, 1080]
scenes = [
    # always first
    "one",
    "two",
]

[defaults]
fill = "#968ae0ff" # house color
"##;

const SCENE_ONE: &str = r##"{
  "schema_version": 7,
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
  "schema_version": 7,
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
            id: ff2_core::ElementId::parse("rect2").unwrap(),
            placement: ff2_core::Placement::at(
                ff2_core::Coord::from_pixels(50),
                ff2_core::Coord::from_pixels(6),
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
