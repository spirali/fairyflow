use ff2_core::Document;
use ff2_project::{ProjectError, open_or_create};
use std::fs;
use std::path::{Path, PathBuf};

const SCENE: &str = r##"{
  "schema_version": 1,
  "id": "aaaa",
  "elements": []
}
"##;
const MANIFEST: &str = "schema_version = 1\nresolution = [1920, 1080]\nscenes = [\"one\"]\n";

fn project(manifest: &str, scenes: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("scenes")).unwrap();
    fs::write(dir.path().join("project.toml"), manifest).unwrap();
    for (name, text) in scenes {
        fs::write(dir.path().join(format!("scenes/{name}.json")), text).unwrap();
    }
    dir
}

fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = vec![];
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                files.push((path.clone(), fs::read(path).unwrap()));
            }
        }
    }
    files.sort();
    files
}

fn assert_invalid(dir: &tempfile::TempDir, expected_file: &str) {
    let before = snapshot(dir.path());
    match open_or_create(dir.path()) {
        Err(ProjectError::Invalid { file, .. }) => {
            assert!(file.ends_with(expected_file), "{file:?}");
        }
        Err(other) => panic!("unexpected error: {other}"),
        Ok(_) => panic!("project should be invalid"),
    }
    assert_eq!(before, snapshot(dir.path()), "files changed");
}

fn document(root: &Path) -> Document {
    open_or_create(root).ok().unwrap().document
}

#[test]
fn creates_a_project_in_a_missing_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let doc = document(&root);
    assert_eq!(doc.scenes().len(), 1);
    assert_eq!(doc.scenes()[0].name(), "scene-1");
    assert_eq!(doc.settings().resolution, (1920, 1080));
    assert!(root.join("scenes/scene-1.json").exists());
    let again = document(&root);
    assert_eq!(doc, again);
}

#[test]
fn creates_a_project_alongside_other_files() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("notes.txt"), "keep").unwrap();
    document(dir.path());
    assert_eq!(fs::read(dir.path().join("notes.txt")).unwrap(), b"keep");
}

#[test]
fn opening_changes_no_bytes() {
    let dir = project(MANIFEST, &[("one", SCENE)]);
    let before = snapshot(dir.path());
    document(dir.path());
    assert_eq!(before, snapshot(dir.path()));
}

#[test]
fn refuses_a_file_given_as_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file");
    fs::write(&file, "x").unwrap();
    assert!(matches!(
        open_or_create(&file),
        Err(ProjectError::NotAFolder(_))
    ));
}

#[test]
fn invalid_manifest_is_named() {
    assert_invalid(&project("not = [valid", &[("one", SCENE)]), "project.toml");
}

#[test]
fn missing_fields_are_invalid() {
    assert_invalid(&project("schema_version = 1\n", &[]), "project.toml");
}

#[test]
fn empty_scene_list_is_invalid() {
    let manifest = "schema_version = 1\nresolution = [1, 1]\nscenes = []\n";
    assert_invalid(&project(manifest, &[]), "project.toml");
}

#[test]
fn listing_a_name_twice_is_invalid() {
    let manifest = "schema_version = 1\nresolution = [1, 1]\nscenes = [\"one\", \"one\"]\n";
    assert_invalid(&project(manifest, &[("one", SCENE)]), "project.toml");
}

#[test]
fn listed_file_must_exist() {
    assert_invalid(&project(MANIFEST, &[]), "scenes/one.json");
}

#[test]
fn unreadable_scene_is_named() {
    assert_invalid(&project(MANIFEST, &[("one", "{ nope")]), "scenes/one.json");
}

#[test]
fn shared_scene_id_is_invalid() {
    let manifest = "schema_version = 1\nresolution = [1, 1]\nscenes = [\"one\", \"two\"]\n";
    assert_invalid(
        &project(manifest, &[("one", SCENE), ("two", SCENE)]),
        "scenes/two.json",
    );
}

#[test]
fn unlisted_scene_files_are_ignored_and_untouched() {
    let dir = project(MANIFEST, &[("one", SCENE), ("stray", "{ not json")]);
    let doc = document(dir.path());
    assert_eq!(doc.scenes().len(), 1);
    assert_eq!(
        fs::read(dir.path().join("scenes/stray.json")).unwrap(),
        b"{ not json"
    );
}

#[test]
fn newer_manifest_is_refused_without_changes() {
    let manifest = "schema_version = 99\nresolution = [1, 1]\nscenes = [\"one\"]\n";
    let dir = project(manifest, &[("one", SCENE)]);
    let before = snapshot(dir.path());
    assert!(matches!(
        open_or_create(dir.path()),
        Err(ProjectError::TooNew { found: 99, .. })
    ));
    assert_eq!(before, snapshot(dir.path()));
}

#[test]
fn newer_scene_is_refused_without_changes() {
    let scene = SCENE.replace("\"schema_version\": 1", "\"schema_version\": 7");
    let dir = project(MANIFEST, &[("one", &scene)]);
    let before = snapshot(dir.path());
    assert!(matches!(
        open_or_create(dir.path()),
        Err(ProjectError::TooNew { found: 7, .. })
    ));
    assert_eq!(before, snapshot(dir.path()));
}

fn copy_v0(target: &Path) {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/schema/v0");
    fs::create_dir_all(target.join("scenes")).unwrap();
    fs::copy(source.join("project.toml"), target.join("project.toml")).unwrap();
    fs::copy(
        source.join("scenes/old.json"),
        target.join("scenes/old.json"),
    )
    .unwrap();
}

#[test]
fn version_zero_is_migrated_and_opening_leaves_it_alone() {
    let dir = tempfile::tempdir().unwrap();
    copy_v0(dir.path());
    let before = snapshot(dir.path());
    let doc = document(dir.path());
    assert_eq!(doc.scenes()[0].elements().len(), 1);
    assert_eq!(before, snapshot(dir.path()));
}

#[test]
fn migrated_files_are_written_after_an_edit() {
    let dir = tempfile::tempdir().unwrap();
    copy_v0(dir.path());
    let mut project = open_or_create(dir.path()).ok().unwrap();
    let id = project.document.scenes()[0].id().clone();
    let element = project.document.scenes()[0].elements()[0].id().clone();
    project
        .document
        .apply(ff2_core::Op::RemoveElement {
            scene: id.clone(),
            id: element,
        })
        .unwrap();
    project
        .files
        .sync(&project.document, &[id].into_iter().collect())
        .unwrap();
    let text = fs::read_to_string(dir.path().join("scenes/old.json")).unwrap();
    assert!(text.contains("\"schema_version\": 6"));
    let manifest = fs::read_to_string(dir.path().join("project.toml")).unwrap();
    assert!(manifest.contains("schema_version = 6"));
    assert!(manifest.contains("# A project in the unreleased"));
    document(dir.path());
}

#[test]
fn a_version_1_project_opens_with_no_file_changes() {
    let source =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/content/v1_project");
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("scenes")).unwrap();
    for file in ["project.toml", "scenes/first.json"] {
        std::fs::copy(source.join(file), dir.path().join(file)).unwrap();
    }
    let manifest = std::fs::read(dir.path().join("project.toml")).unwrap();
    let scene = std::fs::read(dir.path().join("scenes/first.json")).unwrap();
    let project = ff2_project::open_or_create(dir.path())
        .ok()
        .expect("it opens");
    assert_eq!(project.document.scenes()[0].elements().len(), 2);
    assert_eq!(
        std::fs::read(dir.path().join("project.toml")).unwrap(),
        manifest
    );
    assert_eq!(
        std::fs::read(dir.path().join("scenes/first.json")).unwrap(),
        scene
    );
}

#[test]
fn a_version_2_project_opens_with_no_file_changes() {
    let source =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/content/v2_project");
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("scenes")).unwrap();
    for file in ["project.toml", "scenes/all.json"] {
        std::fs::copy(source.join(file), dir.path().join(file)).unwrap();
    }
    let manifest = std::fs::read(dir.path().join("project.toml")).unwrap();
    let scene = std::fs::read(dir.path().join("scenes/all.json")).unwrap();
    let project = ff2_project::open_or_create(dir.path())
        .ok()
        .expect("it opens");
    assert_eq!(project.document.scenes()[0].segments().len(), 1);
    assert_eq!(
        std::fs::read(dir.path().join("project.toml")).unwrap(),
        manifest
    );
    assert_eq!(
        std::fs::read(dir.path().join("scenes/all.json")).unwrap(),
        scene
    );
}

#[test]
fn transition_defaults_are_read_from_the_manifest() {
    let manifest = "schema_version = 3\nresolution = [1, 1]\nscenes = [\"one\"]\n\n[defaults]\ntransition_ms = 250\ntransition_ease = \"step\"\n";
    let dir = project(manifest, &[("one", SCENE)]);
    let project = open_or_create(dir.path()).ok().unwrap();
    let defaults = &project.document.settings().defaults;
    assert_eq!(defaults.transition_ms, 250);
    assert_eq!(defaults.transition_ease, ff2_core::Ease::Step);
}

#[test]
fn a_themed_project_keeps_its_defaults() {
    use ff2_core::model::Defaults;
    for defaults in [Defaults::dark(), Defaults::light()] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("talk");
        let settings = ff2_core::Settings {
            defaults: defaults.clone(),
            ..ff2_core::Settings::default()
        };
        ff2_project::load::create_project_with(&root, &settings).unwrap();
        let loaded = ff2_project::open_or_create(&root).unwrap();
        assert_eq!(loaded.document.settings().defaults, defaults);
        assert!(ff2_project::load::create_project_with(&root, &settings).is_err());
    }
}

#[test]
fn a_light_project_manifest_is_readable() {
    let settings = ff2_core::Settings {
        defaults: ff2_core::model::Defaults::light(),
        ..ff2_core::Settings::default()
    };
    let text = ff2_project::manifest::new_manifest_text("scene-1", &settings);
    assert!(
        text.contains("background = \"#ffffffff\"\nfill = \"#000000ff\"\nstroke = \"#000000ff\"\n")
    );
    assert!(text.contains("[defaults.text]\ncolor = \"#000000ff\"\n"));
    assert!(text.contains("[defaults.code]\ntheme = \"InspiredGitHub\"\n"));
}
