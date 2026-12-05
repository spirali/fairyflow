//! The `[editors]` table in project.toml (FR-024, FR-027).

use fairyflow_core::{
    Color, ColorRef, ConstValue, Coord, DashRef, NumberRef, Op, Ratio, Settings, Style, Theme,
};
use fairyflow_project::manifest::parse;
use fairyflow_project::open_or_create;
use std::collections::{BTreeMap, HashSet};
use std::fs;

const PLAIN: &str = r#"# Talk for the conference
schema_version = 9
resolution = [1920, 1080] # full HD
scenes = ["intro"]
"#;

fn scene() -> String {
    "{\n  \"schema_version\": 9,\n  \"id\": \"intro\",\n  \"elements\": []\n}\n".to_string()
}

fn project_with(manifest: &str) -> (tempfile::TempDir, fairyflow_project::LoadedProject) {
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

// Feature 028: `[styles.<name>]`, typed `[constants]` and `[fonts]`.

const STYLED: &str = r##"# Talk for the conference
schema_version = 9
resolution = [1920, 1080]
scenes = ["intro"]
background = "bg"
transition_ms = 250

[fonts]
paths = ["../fonts"]
monospace = "DejaVu Sans Mono"

[constants]
bg = { color = "#101010" }
accent = { color = "orange" } # brand
thick = 6
dashed = { dash = [12, 6] }
spot = { point = [100, 200] }
title = "#f5a623"
show = false

[styles.shape]
fill = "accent" # the house color
stroke_width = 0

[styles.line]
stroke_color = "white"
stroke_width = 2

[styles.arrow]
end_head = "triangle"

[styles.text]
font = "Inter"
weight = "bold"

[styles.code]
theme = "InspiredGitHub"

[styles.connector]
stroke_color = "accent" # the connector color
stroke_width = "thick"

[styles.connector_optional]
base = "connector"
dash = "dashed"
"##;

fn rewrite(dir: &tempfile::TempDir, project: &mut fairyflow_project::LoadedProject) -> String {
    project
        .files
        .sync(&project.document, &HashSet::new())
        .unwrap();
    fs::read_to_string(dir.path().join("project.toml")).unwrap()
}

fn apply(project: &mut fairyflow_project::LoadedProject, change: impl FnOnce(&mut Settings)) {
    let mut settings = project.document.settings().clone();
    change(&mut settings);
    project
        .document
        .apply(Op::SetProjectSettings { settings })
        .unwrap();
}

fn style_mut<'a>(settings: &'a mut Settings, name: &str) -> &'a mut Style {
    let found = settings.styles.iter_mut().find(|(n, _)| n == name);
    &mut found.expect("the style").1
}

#[test]
fn styles_constants_and_fonts_load() {
    let (_, data) = parse(STYLED).unwrap();
    assert!(data.problems.is_empty(), "{:?}", data.problems);
    let settings = &data.settings;
    assert_eq!(settings.background, ColorRef::Named("bg".into()));
    assert_eq!(settings.transition_ms, 250);
    assert_eq!(settings.fonts.paths, ["../fonts"]);
    assert_eq!(
        settings.fonts.aliases.get("monospace").map(String::as_str),
        Some("DejaVu Sans Mono")
    );
    let constant = |name: &str| settings.constant(name).cloned().unwrap();
    assert!(matches!(constant("accent"), ConstValue::Color(_)));
    assert!(matches!(constant("thick"), ConstValue::Number(_)));
    assert!(matches!(constant("dashed"), ConstValue::Dash(d) if d.len() == 2));
    assert!(matches!(constant("spot"), ConstValue::Point(..)));
    // A string is text, whatever it holds.
    assert_eq!(constant("title"), ConstValue::Str("#f5a623".into()));
    assert_eq!(constant("show"), ConstValue::Bool(false));
    let text = &settings.style("text").unwrap().props;
    assert_eq!(text.weight, Some(700));
    let optional = settings.style("connector_optional").unwrap();
    assert_eq!(optional.base.as_deref(), Some("connector"));
    assert_eq!(optional.props.dash, Some(DashRef::Named("dashed".into())));
}

/// A problem names the table and key, and everything else still applies (FR-024).
#[test]
fn every_bad_constant_and_style_value_is_a_problem_naming_the_entry() {
    for (lines, message) in [
        (
            "[constants]\no = [1, 2]",
            "constants.o: write { point = [...] } or { dash = [...] }",
        ),
        (
            "[constants]\na = { colour = \"red\" }",
            "constants.a: unknown key \"colour\"",
        ),
        (
            "[constants]\na = { color = \"red\", alfa = 1 }",
            "constants.a: unknown key \"alfa\"",
        ),
        (
            "[constants]\na = { color = \"nope\" }",
            "constants.a: \"nope\" is not a color",
        ),
        (
            "[constants]\na = { dash = [1, -1] }",
            "constants.a: a dash pattern",
        ),
        ("[constants]\nred = 1", "constants: \"red\" is a color name"),
        (
            "[constants]\nnone = 1",
            "constants: \"none\" is a color name",
        ),
        (
            "[constants]\nclass = 1",
            "constants: \"class\" is not a valid name",
        ),
        (
            "[defaults]\nfill = \"red\"",
            "defaults: not a setting (styles replace it, see [styles])",
        ),
        (
            "[colors]\na = \"red\"",
            "colors: not a setting (styles replace it",
        ),
        (
            "[fonts]\nfoo = \"Bar\"",
            "fonts: \"foo\" is not a generic font family",
        ),
        (
            "[constants]\nmode = \"navy\"\n[styles.a]\nstroke_color = \"mode\"",
            "styles.a.stroke_color: \"mode\" is text; write a color as { color = \"…\" }",
        ),
        (
            "[styles.a]\nstroke_width = \"thik\"",
            "styles.a.stroke_width: no constant \"thik\"",
        ),
        (
            "[styles.a]\nstroke_width = -1",
            "styles.a.stroke_width: must be 0 or more",
        ),
        (
            "[styles.a]\ncolour = \"red\"",
            "styles.a.colour: not a style property",
        ),
        ("[styles.a]\nweight = \"heavy\"", "styles.a.weight:"),
        (
            "[styles.a]\nstroke_color = { linear = { angle = 0, stops = [[0, \"red\"]] } }",
            "styles.a.stroke_color: expected a color, not a gradient",
        ),
        (
            "[styles.a]\nfill = { linear = { angle = 0, stops = [] } }",
            "styles.a.fill: needs at least one stop",
        ),
        ("[styles.a]\nbase = \"b\"", "styles.a.base: no style \"b\""),
        (
            "[styles.a]\nbase = \"b\"\n[styles.b]\nbase = \"a\"",
            "styles.a.base: a → b → a is a cycle",
        ),
    ] {
        let text = format!("{PLAIN}\n{lines}\n");
        let (_, data) = parse(&text).unwrap();
        // A manifest without styles also misses the five built-in ones.
        let found: Vec<&String> = data
            .problems
            .iter()
            .filter(|p| !p.contains("is missing"))
            .collect();
        assert_eq!(found.len(), 1, "{lines}: {found:?}");
        assert!(found[0].starts_with(message), "{lines}: {}", found[0]);
    }
}

#[test]
fn a_missing_built_in_style_and_a_base_on_one_are_reported() {
    let text = STYLED
        .replace("[styles.arrow]\nend_head = \"triangle\"\n", "")
        .replace("[styles.line]\n", "[styles.line]\nbase = \"connector\"\n");
    let (_, data) = parse(&text).unwrap();
    assert_eq!(
        data.problems,
        [
            "styles: \"arrow\" is missing; built-in values are used",
            "styles.line.base: built-in styles have no base",
        ]
    );
}

#[test]
fn a_styled_manifest_saves_byte_identically_and_rewrites_only_what_changed() {
    let (dir, mut project) = project_with(STYLED);
    assert_eq!(rewrite(&dir, &mut project), STYLED);
    apply(&mut project, |settings| {
        let connector = style_mut(settings, "connector");
        connector.props.stroke_width = Some(NumberRef::Literal(Coord::from_pixels(3)));
        style_mut(settings, "connector_optional").props.dash = None;
        settings.styles.push((
            "hot".to_string(),
            Style {
                base: Some("connector".into()),
                ..Style::default()
            },
        ));
        settings.constants.push((
            "ink".to_string(),
            ConstValue::Color(Color::from_rgba8(1, 2, 3, 255)),
        ));
    });
    let written = rewrite(&dir, &mut project);
    for kept in [
        "stroke_color = \"accent\" # the connector color\n",
        "accent = { color = \"orange\" } # brand\n",
        "fill = \"accent\" # the house color\n",
    ] {
        assert!(written.contains(kept), "{written}");
    }
    assert!(written.contains("stroke_width = 3\n"), "{written}");
    assert!(
        written.contains("ink = { color = \"#010203ff\" }\n"),
        "{written}"
    );
    assert!(
        written.contains("[styles.hot]\nbase = \"connector\"\n"),
        "{written}"
    );
    assert!(!written.contains("dash = \"dashed\""), "{written}");
    let (_, reread) = parse(&written).unwrap();
    assert_eq!(&reread.settings, project.document.settings());

    // A rename keeps the table, with its comments; removing one removes its table.
    apply(&mut project, |settings| {
        for (name, style) in &mut settings.styles {
            if name == "connector" {
                *name = "link".to_string();
            }
            if style.base.as_deref() == Some("connector") {
                style.base = Some("link".to_string());
            }
        }
        settings.styles.retain(|(name, _)| name != "hot");
    });
    let written = rewrite(&dir, &mut project);
    assert!(
        written.contains("[styles.link]\nstroke_color = \"accent\" # the connector color\n"),
        "{written}"
    );
    assert!(!written.contains("styles.connector]") && !written.contains("styles.hot"));
    let (_, reread) = parse(&written).unwrap();
    assert_eq!(&reread.settings, project.document.settings());
}

/// A gradient fill in a style (feature 033): an inline table that loads, saves unchanged with its
/// comment, and is written as one when set.
#[test]
fn a_gradient_style_fill_loads_saves_byte_identically_and_is_written_inline() {
    let gradient = "[styles.hero]\nfill = { linear = { angle = 135, stops = [[0, \"navy\"], [1, \"accent\"]] } } # the hero\n";
    let text = format!("{STYLED}\n{gradient}");
    let (dir, mut project) = project_with(&text);
    let style = project.document.settings().style("hero").unwrap();
    let fill = style
        .props
        .fill
        .as_ref()
        .and_then(|f| f.gradient())
        .expect("a gradient");
    assert_eq!(fill.angle, Ratio::from_f64(135.0).unwrap());
    assert_eq!(fill.stops[1].color, ColorRef::Named("accent".into()));
    assert_eq!(rewrite(&dir, &mut project), text);

    apply(&mut project, |settings| {
        let json = serde_json::json!({"linear": {"angle": 90, "stops": [[0, "accent"], [0.5, "#ffffff"]]}});
        style_mut(settings, "shape")
            .props
            .set("fill", json)
            .unwrap();
    });
    let written = rewrite(&dir, &mut project);
    assert!(
        written.contains(
            "fill = { linear = { angle = 90, stops = [[0, \"accent\"], [0.5, \"#ffffffff\"]] } } # the house color\n"
        ),
        "{written}"
    );
    assert!(written.contains(gradient), "{written}");
    let (_, reread) = parse(&written).unwrap();
    assert_eq!(&reread.settings, project.document.settings());
}

// ---- The commented options reference of a new project.toml (feature 018) -----------------------

use fairyflow_project::manifest::{MANIFEST_OPTIONS, new_manifest_text};

const REFERENCE_START: &str = "# ── Options you can set";

fn new_text() -> String {
    new_manifest_text("main", &Settings::default())
}

/// `(table, key, line index)` of every commented `# key = value` line in the reference.
fn commented_examples(text: &str) -> Vec<(String, String, usize)> {
    let mut table = String::new();
    let mut found = Vec::new();
    let start = text.find(REFERENCE_START).expect("a reference block");
    let first_line = text[..start].lines().count();
    for (index, line) in text[start..].lines().enumerate() {
        let Some(rest) = line.strip_prefix("# ") else {
            continue;
        };
        if let Some(name) = rest.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            table = name.to_string();
        } else if let Some((key, _)) = rest.split_once(" = ")
            && !key.contains(' ')
            && !table.is_empty()
        {
            found.push((table.clone(), key.to_string(), first_line + index));
        }
    }
    found
}

/// The text with line `line` uncommented, merging its table header into an active table.
fn with_uncommented(text: &str, table: &str, line: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let example = lines[line].strip_prefix("# ").unwrap();
    let head = text.find(REFERENCE_START).unwrap();
    let mut active = text[..head].trim_end().to_string();
    let header = format!("[{table}]");
    if active.lines().any(|l| l == header) {
        // Merge into the active table, right after its header.
        let mut merged = String::new();
        for l in active.lines() {
            merged.push_str(l);
            merged.push('\n');
            if l == header {
                merged.push_str(example);
                merged.push('\n');
            }
        }
        merged
    } else {
        active.push_str(&format!("\n\n{header}\n{example}\n"));
        active
    }
}

/// A new project names every setting: written, or as a commented example.
#[test]
fn new_manifest_lists_every_option() {
    let text = new_text();
    let (document, _) = parse(&text).unwrap();
    for option in MANIFEST_OPTIONS {
        let (table, key) = option.rsplit_once('.').unwrap_or(("", option));
        let active = if table.is_empty() {
            document.get(key).is_some()
        } else {
            document.get(table).and_then(|t| t.get(key)).is_some()
        };
        // Top-level settings are commented before the first table.
        let head = &text[..text.find("\n[fonts]").unwrap()];
        let commented = head.contains(&format!("\n# {key} = "));
        assert!(
            active != commented,
            "{option} must be either active or commented"
        );
    }
}

#[test]
fn every_commented_example_loads() {
    let text = new_text();
    let examples = commented_examples(&text);
    assert!(examples.len() >= 8, "{examples:?}");
    for (table, key, line) in examples {
        let mut edited = with_uncommented(&text, &table, line);
        // A style that names the example constant needs it.
        edited.push_str("\n[constants]\naccent = { color = \"red\" }\n");
        if table == "constants" {
            edited = with_uncommented(&text, &table, line);
        }
        let (_, data) = parse(&edited).unwrap_or_else(|e| panic!("{table}.{key}: {e}\n{edited}"));
        assert!(
            data.problems.is_empty(),
            "{table}.{key}: {:?}\n{edited}",
            data.problems
        );
        let (_, baseline) = parse(&text).unwrap();
        assert_ne!(
            data.settings, baseline.settings,
            "{table}.{key} changes nothing once uncommented"
        );
    }
}

#[test]
fn descriptions_are_at_most_two_lines() {
    let text = new_text();
    let start = text.find(REFERENCE_START).unwrap();
    let mut run = 0;
    for line in text[start..].lines().skip(2) {
        let Some(rest) = line.strip_prefix("# ") else {
            run = 0;
            continue;
        };
        let is_example = rest
            .split_once(" = ")
            .is_some_and(|(k, _)| !k.contains(' '));
        let is_header = rest.starts_with('[');
        if is_example || is_header {
            run = 0;
        } else {
            run += 1;
            assert!(run <= 2, "more than two description lines before {line:?}");
        }
    }
}

/// SC-005: both templates hold the five built-in styles and no tables styles replaced.
#[test]
fn a_new_project_of_either_theme_has_the_built_in_styles() {
    for theme in [Theme::Dark, Theme::Light] {
        let settings = Settings::themed(theme);
        let text = new_manifest_text("main", &settings);
        for name in fairyflow_core::style::BUILTIN_STYLES {
            assert!(text.contains(&format!("[styles.{name}]\n")), "{text}");
        }
        assert!(!text.contains("[defaults") && !text.contains("[colors]"));
        let (_, data) = parse(&text).unwrap();
        assert!(data.problems.is_empty(), "{:?}", data.problems);
        assert_eq!(data.settings, settings);
    }
}

#[test]
fn unknown_key_is_reported_and_the_project_still_loads() {
    let top = new_text().replace("\n[fonts]", "stray = 1\n\n[fonts]");
    let (_, data) = parse(&top).unwrap();
    assert_eq!(data.problems, vec!["unknown setting \"stray\""]);
    assert_eq!(data.settings, Settings::default(), "the rest still applies");
}

#[test]
fn reference_survives_rewrites() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let mut project = open_or_create(&root).ok().unwrap();
    let before = fs::read_to_string(root.join("project.toml")).unwrap();
    let tail = |text: &str| text[text.find(REFERENCE_START).unwrap()..].to_string();
    let reference = tail(&before);

    let sync = |project: &mut fairyflow_project::LoadedProject| {
        project
            .files
            .sync(&project.document, &HashSet::new())
            .unwrap();
        fs::read_to_string(root.join("project.toml")).unwrap()
    };
    assert_eq!(sync(&mut project), before, "saving unchanged is identical");

    apply(&mut project, |settings| {
        settings.background = ColorRef::parse("#102030").unwrap();
        settings.editors = editors(&[("svg", &["inkscape"])]);
        settings.constants.push((
            "margin".into(),
            ConstValue::Number(Ratio::from_f64(24.0).unwrap()),
        ));
    });
    let after = sync(&mut project);
    assert!(
        after.contains("[constants]") && after.contains("[editors]"),
        "{after}"
    );
    assert_eq!(tail(&after), reference);
    // The added tables come before the reference.
    assert!(after.find("[editors]").unwrap() < after.find(REFERENCE_START).unwrap());

    apply(&mut project, |settings| {
        settings.editors.clear();
        settings.constants.clear();
    });
    let removed = sync(&mut project);
    assert_eq!(tail(&removed), reference);
}

#[test]
fn existing_manifest_gets_no_reference() {
    let (dir, mut project) = project_with(PLAIN);
    apply(&mut project, |settings| {
        settings.background = ColorRef::parse("#102030").unwrap();
    });
    let written = rewrite(&dir, &mut project);
    assert!(!written.contains("Options you can set"), "{written}");
}

#[test]
fn new_manifest_text_snapshot() {
    insta::assert_snapshot!("new_manifest_text_snapshot", new_text());
}
