//! Schema 5 → 6: every text and code element gets the style it rendered with, and the text
//! defaults and font folders move into `[defaults.text]`, `[defaults.code]` and
//! `[defaults.fonts]` (feature 015, FR-010, FR-015, research R-04).

use ff2_core::{ColorRef, ElementId, ElementKind, Op};
use ff2_project::open_or_create;
use std::fs;
use std::path::{Path, PathBuf};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/schema5_text")
}

fn copy_fixture(target: &Path) {
    fs::create_dir_all(target.join("scenes")).unwrap();
    for file in ["project.toml", "scenes/texts.json"] {
        fs::copy(fixture().join(file), target.join(file)).unwrap();
    }
}

fn kind(project: &ff2_project::LoadedProject, id: &str) -> ElementKind {
    project.document.scenes()[0]
        .element(&ElementId::parse(id).unwrap())
        .unwrap()
        .kind()
        .clone()
}

fn color(text: &str) -> ColorRef {
    ColorRef::parse(text).unwrap()
}

#[test]
fn every_text_and_code_element_gets_the_style_it_rendered_with() {
    let dir = tempfile::tempdir().unwrap();
    copy_fixture(dir.path());
    let project = open_or_create(dir.path()).ok().expect("the fixture opens");

    let ElementKind::Text(plain) = kind(&project, "text1") else {
        panic!("text1 is a text")
    };
    assert_eq!(plain.font(), "DejaVu Sans");
    assert_eq!(plain.size().to_f64(), 40.0);
    assert_eq!(plain.weight(), 400);
    assert!(!plain.italic());
    assert_eq!(plain.color(), &color("#f5c542ff"));

    let ElementKind::Text(own) = kind(&project, "text2") else {
        panic!("text2 is a text")
    };
    assert_eq!(own.color(), &color("#88ccffff"), "its own color stays");
    assert_eq!(own.size().to_f64(), 64.0, "its own size stays");
    assert_eq!(own.font(), "DejaVu Sans");

    let ElementKind::Code(rust) = kind(&project, "code1") else {
        panic!("code1 is code")
    };
    assert_eq!(rust.font(), "DejaVu Sans Mono");
    assert_eq!(rust.size().to_f64(), 32.0);
    assert_eq!(rust.theme(), "InspiredGitHub");
    // Plain-text code was drawn in the theme's foreground.
    assert_eq!(rust.color(), &color("#323232ff"));

    let ElementKind::Code(plain_code) = kind(&project, "code2") else {
        panic!("code2 is code")
    };
    assert_eq!(plain_code.font(), "DejaVu Sans", "its own font stays");
}

#[test]
fn the_manifest_moves_its_text_defaults_and_keeps_comments() {
    let dir = tempfile::tempdir().unwrap();
    copy_fixture(dir.path());
    let mut project = open_or_create(dir.path()).ok().expect("the fixture opens");
    let defaults = &project.document.settings().defaults;
    assert_eq!(defaults.text.font.as_deref(), Some("DejaVu Sans"));
    assert_eq!(defaults.text.size.map(|s| s.to_f64()), Some(40.0));
    assert_eq!(defaults.text.color, Some(color("#f5c542ff")));
    assert_eq!(defaults.code.font.as_deref(), Some("DejaVu Sans Mono"));
    assert_eq!(defaults.code.theme.as_deref(), Some("InspiredGitHub"));
    assert_eq!(project.document.settings().fonts.paths, vec!["../fonts"]);

    // Any edit writes the migrated files.
    let scene = project.document.scenes()[0].id().clone();
    project
        .document
        .apply(Op::RemoveElement {
            scene: scene.clone(),
            id: ElementId::parse("text3").unwrap(),
        })
        .unwrap();
    project
        .files
        .sync(&project.document, &[scene].into_iter().collect())
        .unwrap();
    let manifest = fs::read_to_string(dir.path().join("project.toml")).unwrap();
    assert!(manifest.contains("schema_version = 6"), "{manifest}");
    assert!(manifest.contains("# A schema 5 project whose texts rely"));
    assert!(manifest.contains("# Text defaults that the migration bakes"));
    assert!(manifest.contains("[defaults.text]"), "{manifest}");
    assert!(manifest.contains("[defaults.code]"), "{manifest}");
    assert!(manifest.contains("[defaults.fonts]"), "{manifest}");
    for old in [
        "font_paths",
        "text_size",
        "text_color",
        "code_font",
        "syntax_theme",
    ] {
        assert!(!manifest.contains(old), "{old} is gone:\n{manifest}");
    }
    let scene_text = fs::read_to_string(dir.path().join("scenes/texts.json")).unwrap();
    assert!(scene_text.contains("\"schema_version\": 6"));

    // Opening the migrated project again changes nothing.
    let again = open_or_create(dir.path())
        .ok()
        .expect("the migrated project opens");
    assert_eq!(again.document.settings(), project.document.settings());
    assert_eq!(again.document.scenes(), project.document.scenes());
}
