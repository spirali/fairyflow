//! The `[editors]` table in project.toml (FR-024, FR-027).

use ff2_core::Op;
use ff2_project::manifest::parse;
use ff2_project::open_or_create;
use std::collections::{BTreeMap, HashSet};
use std::fs;

const PLAIN: &str = r#"# Talk for the conference
schema_version = 5
resolution = [1920, 1080] # full HD
scenes = ["intro"]
font_paths = []
"#;

fn scene() -> String {
    "{\n  \"schema_version\": 3,\n  \"id\": \"intro\",\n  \"elements\": []\n}\n".to_string()
}

fn project_with(manifest: &str) -> (tempfile::TempDir, ff2_project::LoadedProject) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("scenes")).unwrap();
    fs::write(dir.path().join("project.toml"), manifest).unwrap();
    fs::write(dir.path().join("scenes/intro.json"), scene()).unwrap();
    let project = open_or_create(dir.path()).ok().unwrap();
    (dir, project)
}

fn editors(entries: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
    entries
        .iter()
        .map(|(k, v)| (k.to_string(), v.iter().map(|s| s.to_string()).collect()))
        .collect()
}

#[test]
fn a_program_name_and_a_program_with_arguments_load() {
    let text = format!(
        "{PLAIN}\n[editors]\nKRA = \"krita\"\n\".svg\" = [\"flatpak\", \"run\", \"org.inkscape.Inkscape\"]\n"
    );
    let (_, data) = parse(&text).unwrap();
    assert_eq!(
        data.settings.editors,
        editors(&[
            ("kra", &["krita"]),
            ("svg", &["flatpak", "run", "org.inkscape.Inkscape"])
        ]),
        "keys are lower case with no dot"
    );
}

#[test]
fn invalid_entries_are_refused() {
    for table in [
        "svg = []",
        "svg = [\"\"]",
        "svg = 3",
        "svg = [\"inkscape\", 3]",
        "\"a/b\" = \"x\"",
    ] {
        let text = format!("{PLAIN}\n[editors]\n{table}\n");
        assert!(parse(&text).is_err(), "{table} should be refused");
    }
}

#[test]
fn setting_editors_writes_the_table_and_keeps_comments() {
    let (dir, mut project) = project_with(PLAIN);
    let mut settings = project.document.settings().clone();
    settings.editors = editors(&[
        ("kra", &["krita"]),
        ("svg", &["flatpak", "run", "inkscape"]),
    ]);
    let inverse = project
        .document
        .apply(Op::SetProjectSettings { settings })
        .unwrap();
    project
        .files
        .sync(&project.document, &HashSet::new())
        .unwrap();
    let written = fs::read_to_string(dir.path().join("project.toml")).unwrap();
    insta::assert_snapshot!("manifest_with_editors", written);

    let (_, reread) = parse(&written).unwrap();
    assert_eq!(&reread.settings, project.document.settings());

    project.document.apply(inverse).unwrap();
    project
        .files
        .sync(&project.document, &HashSet::new())
        .unwrap();
    assert_eq!(
        fs::read_to_string(dir.path().join("project.toml")).unwrap(),
        PLAIN,
        "removing every entry removes the table"
    );
}

#[test]
fn a_project_without_editors_saves_byte_identically() {
    let (dir, mut project) = project_with(PLAIN);
    assert!(project.document.settings().editors.is_empty());
    project
        .files
        .sync(&project.document, &HashSet::new())
        .unwrap();
    let text = fs::read_to_string(dir.path().join("project.toml")).unwrap();
    assert_eq!(text, PLAIN, "FR-027");
}
