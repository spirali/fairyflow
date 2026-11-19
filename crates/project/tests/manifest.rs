//! The `[editors]` table in project.toml (FR-024, FR-027).

use ff2_core::Op;
use ff2_project::manifest::parse;
use ff2_project::open_or_create;
use std::collections::{BTreeMap, HashSet};
use std::fs;

const PLAIN: &str = r#"# Talk for the conference
schema_version = 7
resolution = [1920, 1080] # full HD
scenes = ["intro"]
"#;

fn scene() -> String {
    "{\n  \"schema_version\": 7,\n  \"id\": \"intro\",\n  \"elements\": []\n}\n".to_string()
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

// Feature 015: `[defaults.text]`, `[defaults.code]`, `[defaults.fonts]` and `[colors]`.

const STYLED: &str = r##"# Talk for the conference
schema_version = 7
resolution = [1920, 1080]
scenes = ["intro"]

[defaults]
fill = "accent" # the house color

[defaults.text]
font = "Inter"
size = 40
weight = "bold"
italic = true
color = "muted"

[defaults.code]
font = "JetBrains Mono" # for slides
theme = "InspiredGitHub"

[defaults.fonts]
paths = ["../fonts"]
monospace = "DejaVu Sans Mono"

[colors]
accent = "orange" # brand
muted = "#a8a4c8"
"##;

#[test]
fn style_tables_fonts_and_colors_load() {
    let (_, data) = parse(STYLED).unwrap();
    assert!(data.problems.is_empty(), "{:?}", data.problems);
    let settings = &data.settings;
    let names: Vec<&str> = settings.colors.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["accent", "muted"], "file order");
    assert_eq!(
        settings.defaults.fill,
        ff2_core::ColorRef::Named("accent".into())
    );
    let text = &settings.defaults.text;
    assert_eq!(text.font.as_deref(), Some("Inter"));
    assert_eq!(text.size.map(|s| s.to_f64()), Some(40.0));
    assert_eq!(text.weight, Some(700));
    assert_eq!(text.italic, Some(true));
    assert_eq!(text.color, Some(ff2_core::ColorRef::Named("muted".into())));
    assert_eq!(
        settings.defaults.code.theme.as_deref(),
        Some("InspiredGitHub")
    );
    assert_eq!(settings.fonts.paths, ["../fonts"]);
    assert_eq!(
        settings.fonts.aliases.get("monospace").map(String::as_str),
        Some("DejaVu Sans Mono")
    );
}

#[test]
fn a_bad_default_value_falls_back_for_that_key_only() {
    for (line, key) in [
        ("weight = \"heavy\"", "weight"),
        ("size = 0", "size"),
        ("color = \"notacolor\"", "color"),
        ("color = \"nosuch\"", "color"),
        ("italic = 3", "italic"),
    ] {
        let text = format!("{PLAIN}\n[defaults.text]\nfont = \"Inter\"\n{line}\n");
        let (_, data) = parse(&text).unwrap();
        assert_eq!(data.problems.len(), 1, "{line}: {:?}", data.problems);
        assert!(
            data.problems[0].contains(key),
            "{line}: {}",
            data.problems[0]
        );
        assert_eq!(
            data.settings.defaults.text.font.as_deref(),
            Some("Inter"),
            "{line}: the other keys still load"
        );
    }
}

#[test]
fn bad_colors_and_aliases_are_problems_naming_the_entry() {
    for (table, entry) in [
        ("[colors]\nred = \"#123456\"", "red"),
        ("[colors]\na = \"b\"", "a"),
        ("[colors]\nBad = \"#fff\"", "Bad"),
        ("[defaults.fonts]\nfoo = \"Bar\"", "foo"),
    ] {
        let (_, data) = parse(&format!("{PLAIN}\n{table}\n")).unwrap();
        assert_eq!(data.problems.len(), 1, "{table}: {:?}", data.problems);
        assert!(data.problems[0].contains(entry), "{}", data.problems[0]);
        assert!(
            data.settings.colors.is_empty(),
            "{table}: the entry is skipped"
        );
    }
    let (_, data) = parse(&format!("{PLAIN}\n[defaults.fonts]\nfoo = \"Bar\"\n")).unwrap();
    assert!(
        data.problems[0].contains("monospace"),
        "the allowed names are listed"
    );
}

#[test]
fn a_changed_color_with_a_bad_value_keeps_its_previous_value() {
    let previous = vec![(
        "accent".to_string(),
        ff2_core::Color::parse("orange").unwrap(),
    )];
    let text = format!("{PLAIN}\n[colors]\naccent = \"notacolor\"\n");
    let (_, data) = ff2_project::manifest::parse_with_previous(&text, &previous).unwrap();
    assert_eq!(data.settings.colors, previous);
    assert!(
        data.problems[0].contains("previous value"),
        "{}",
        data.problems[0]
    );
}

#[test]
fn a_styled_manifest_saves_byte_identically_and_rewrites_only_what_changed() {
    let (dir, mut project) = project_with(STYLED);
    project
        .files
        .sync(&project.document, &HashSet::new())
        .unwrap();
    assert_eq!(
        fs::read_to_string(dir.path().join("project.toml")).unwrap(),
        STYLED
    );
    let mut settings = project.document.settings().clone();
    settings.defaults.text.weight = Some(300);
    settings.colors[1].1 = ff2_core::Color::parse("#000000").unwrap();
    project
        .document
        .apply(Op::SetProjectSettings { settings })
        .unwrap();
    project
        .files
        .sync(&project.document, &HashSet::new())
        .unwrap();
    let written = fs::read_to_string(dir.path().join("project.toml")).unwrap();
    assert!(written.contains("weight = 300\n"), "{written}");
    assert!(written.contains("muted = \"#000000ff\"\n"), "{written}");
    assert!(
        written.contains("accent = \"orange\" # brand\n"),
        "unchanged values stay as written"
    );
    assert!(written.contains("font = \"JetBrains Mono\" # for slides\n"));
    let (_, reread) = parse(&written).unwrap();
    assert_eq!(&reread.settings, project.document.settings());
}

#[test]
fn constants_are_read_typed_and_written_back_without_disturbing_the_file() {
    use ff2_core::ConstValue;
    let text = "schema_version = 7\nresolution = [1920, 1080]\nscenes = [\"a\"]\n\n[colors]\naccent = \"#ff8800\"\n\n[constants]\n# spacing\nmargin = 40\nbrand = \"#3b82f6\"\nshow_notes = false\ntitle = \"Q3 review\"\nspot = [960, 540]\naccent = 1\nclass = 2\n";
    let (_, data) = ff2_project::manifest::parse(text).unwrap_or_else(|e| panic!("{e}"));
    let constants = &data.settings.constants;
    let get = |name: &str| {
        constants
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, c)| c.clone())
    };
    assert!(matches!(get("margin"), Some(ConstValue::Number(_))));
    assert!(matches!(get("brand"), Some(ConstValue::Color(_))));
    assert_eq!(get("show_notes"), Some(ConstValue::Bool(false)));
    assert_eq!(get("title"), Some(ConstValue::Str("Q3 review".to_string())));
    assert!(matches!(get("spot"), Some(ConstValue::Point(..))));
    // A name equal to a color is refused, with a problem.
    assert!(get("accent").is_none());
    assert!(
        data.problems.iter().any(|p| p.contains("accent")),
        "{:?}",
        data.problems
    );
}
