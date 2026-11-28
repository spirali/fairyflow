use fairyflow_core::Document;
use fairyflow_project::{ProjectError, open_or_create};
use std::fs;
use std::path::{Path, PathBuf};

const SCENE: &str = r##"{
  "schema_version": 9,
  "id": "aaaa",
  "elements": []
}
"##;
const MANIFEST: &str = "schema_version = 9\nresolution = [1920, 1080]\nscenes = [\"one\"]\n";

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
    assert_invalid(&project("schema_version = 9\n", &[]), "project.toml");
}

#[test]
fn empty_scene_list_is_invalid() {
    let manifest = "schema_version = 9\nresolution = [1, 1]\nscenes = []\n";
    assert_invalid(&project(manifest, &[]), "project.toml");
}

#[test]
fn listing_a_name_twice_is_invalid() {
    let manifest = "schema_version = 9\nresolution = [1, 1]\nscenes = [\"one\", \"one\"]\n";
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
    let manifest = "schema_version = 9\nresolution = [1, 1]\nscenes = [\"one\", \"two\"]\n";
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
fn other_manifest_versions_are_refused_without_changes() {
    for version in [5, 99] {
        let manifest =
            format!("schema_version = {version}\nresolution = [1, 1]\nscenes = [\"one\"]\n");
        let dir = project(&manifest, &[("one", SCENE)]);
        let before = snapshot(dir.path());
        assert!(matches!(
            open_or_create(dir.path()),
            Err(ProjectError::UnsupportedVersion { found, .. }) if found == version
        ));
        assert_eq!(before, snapshot(dir.path()));
    }
}

#[test]
fn other_scene_versions_are_refused_without_changes() {
    for version in [5, 6, 7] {
        let scene = SCENE.replace(
            "\"schema_version\": 9",
            &format!("\"schema_version\": {version}"),
        );
        let dir = project(MANIFEST, &[("one", &scene)]);
        let before = snapshot(dir.path());
        assert!(matches!(
            open_or_create(dir.path()),
            Err(ProjectError::UnsupportedVersion { found, .. }) if found == version
        ));
        assert_eq!(before, snapshot(dir.path()));
    }
}

#[test]
fn transition_settings_are_read_from_the_manifest() {
    let manifest = "schema_version = 9\nresolution = [1, 1]\nscenes = [\"one\"]\ntransition_ms = 250\ntransition_ease = \"step\"\n";
    let dir = project(manifest, &[("one", SCENE)]);
    let project = open_or_create(dir.path()).ok().unwrap();
    let settings = project.document.settings();
    assert_eq!(settings.transition_ms, 250);
    assert_eq!(settings.transition_ease, fairyflow_core::Ease::Step);
}

#[test]
fn a_project_created_without_a_theme_is_light() {
    let dir = tempfile::tempdir().unwrap();
    let light = fairyflow_core::Settings::themed(fairyflow_core::Theme::Light);
    let (plain, themed) = (dir.path().join("plain"), dir.path().join("light"));
    open_or_create(&plain).unwrap();
    fairyflow_project::load::create_project_with(&themed, &light).unwrap();
    let manifest = |root: &Path| fs::read_to_string(root.join("project.toml")).unwrap();
    assert_eq!(manifest(&plain), manifest(&themed));
}

#[test]
fn a_themed_project_keeps_its_styles() {
    for theme in [fairyflow_core::Theme::Dark, fairyflow_core::Theme::Light] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("talk");
        let settings = fairyflow_core::Settings::themed(theme);
        fairyflow_project::load::create_project_with(&root, &settings).unwrap();
        let loaded = fairyflow_project::open_or_create(&root).unwrap();
        assert_eq!(loaded.document.settings().styles, settings.styles);
        assert_eq!(loaded.document.settings().background, settings.background);
        assert!(loaded.problems.is_empty(), "{:?}", loaded.problems);
        assert!(fairyflow_project::load::create_project_with(&root, &settings).is_err());
    }
}
