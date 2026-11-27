//! The `[editors]` table in project.toml (FR-024, FR-027).

use ff2_core::Op;
use ff2_project::manifest::parse;
use ff2_project::open_or_create;
use std::collections::{BTreeMap, HashSet};
use std::fs;

const PLAIN: &str = r#"# Talk for the conference
schema_version = 8
resolution = [1920, 1080] # full HD
scenes = ["intro"]
"#;

fn scene() -> String {
    "{\n  \"schema_version\": 8,\n  \"id\": \"intro\",\n  \"elements\": []\n}\n".to_string()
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
schema_version = 8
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
    let text = "schema_version = 8\nresolution = [1920, 1080]\nscenes = [\"a\"]\n\n[colors]\naccent = \"#ff8800\"\n\n[constants]\n# spacing\nmargin = 40\nbrand = \"#3b82f6\"\nshow_notes = false\ntitle = \"Q3 review\"\nspot = [960, 540]\naccent = 1\nclass = 2\n";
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

// ---- The commented options reference of a new project.toml (feature 018) -----------------------

use ff2_core::Settings;
use ff2_project::manifest::{MANIFEST_OPTIONS, new_manifest_text};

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

#[test]
fn new_manifest_lists_every_option() {
    let text = new_text();
    let (document, _) = parse(&text).unwrap();
    let examples = commented_examples(&text);
    for option in MANIFEST_OPTIONS {
        let (table, key) = option.rsplit_once('.').unwrap_or(("", option));
        let active = {
            let mut item = document.as_item();
            let mut ok = true;
            for part in table.split('.').filter(|p| !p.is_empty()) {
                match item.get(part) {
                    Some(next) => item = next,
                    None => ok = false,
                }
                if !ok {
                    break;
                }
            }
            ok && item.get(key).is_some()
        };
        let commented = examples.iter().any(|(t, k, _)| t == table && k == key);
        assert!(
            active || commented,
            "{option} is neither active nor commented"
        );
        assert!(
            !(active && commented),
            "{option} is active and also commented"
        );
    }
}

#[test]
fn every_commented_example_loads() {
    let text = new_text();
    let examples = commented_examples(&text);
    assert!(examples.len() > 10, "{examples:?}");
    for (table, key, line) in examples {
        let edited = with_uncommented(&text, &table, line);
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

#[test]
fn active_keys_are_not_repeated_as_comments() {
    let mut settings = Settings::default();
    settings.defaults.stroke = Some(ff2_core::ColorRef::parse("#ff0000").unwrap());
    let text = new_manifest_text("main", &settings);
    let (document, _) = parse(&text).unwrap();
    assert!(document["defaults"].get("stroke").is_some());
    assert!(
        !commented_examples(&text)
            .iter()
            .any(|(t, k, _)| t == "defaults" && k == "stroke"),
        "{text}"
    );
}

#[test]
fn unknown_key_is_reported_and_the_project_still_loads() {
    let text = format!("{PLAIN}\n[defaults]\nfil = \"red\"\nbackground = \"#000000\"\n");
    let (_, data) = parse(&text).unwrap();
    assert_eq!(data.problems, vec!["unknown setting \"defaults.fil\""]);
    assert_eq!(
        data.settings.defaults.background.to_string(),
        "#000000ff",
        "the rest still applies"
    );
    // Free-form tables and font aliases are not reported.
    let free = format!(
        "{PLAIN}\n[colors]\nbrand = \"#f0a030\"\n[constants]\nmargin = 24\n[editors]\nsvg = \"inkscape\"\n[defaults.fonts]\nmonospace = \"DejaVu Sans Mono\"\n"
    );
    let (_, data) = parse(&free).unwrap();
    assert!(data.problems.is_empty(), "{:?}", data.problems);
    let top = format!("{PLAIN}\nstray = 1\n");
    let (_, data) = parse(&top).unwrap();
    assert_eq!(data.problems, vec!["unknown setting \"stray\""]);
}

#[test]
fn reference_survives_rewrites() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let mut project = open_or_create(&root).ok().unwrap();
    let before = fs::read_to_string(root.join("project.toml")).unwrap();
    let tail = |text: &str| text[text.find(REFERENCE_START).unwrap()..].to_string();
    let reference = tail(&before);

    let sync = |project: &mut ff2_project::LoadedProject| {
        project
            .files
            .sync(&project.document, &HashSet::new())
            .unwrap();
        fs::read_to_string(root.join("project.toml")).unwrap()
    };
    assert_eq!(sync(&mut project), before, "saving unchanged is identical");

    let mut settings = project.document.settings().clone();
    settings.defaults.background = ff2_core::ColorRef::parse("#102030").unwrap();
    settings
        .colors
        .push(("brand".into(), ff2_core::Color::parse("#f0a030").unwrap()));
    settings.editors = editors(&[("svg", &["inkscape"])]);
    settings.constants.push((
        "margin".into(),
        ff2_core::ConstValue::Number(ff2_core::Ratio::from_f64(24.0).unwrap()),
    ));
    project
        .document
        .apply(Op::SetProjectSettings { settings })
        .unwrap();
    let after = sync(&mut project);
    assert!(
        after.contains("[colors]") && after.contains("[editors]"),
        "{after}"
    );
    assert_eq!(tail(&after), reference);
    // The added tables come before the reference.
    assert!(after.find("[editors]").unwrap() < after.find(REFERENCE_START).unwrap());

    let mut settings = project.document.settings().clone();
    settings.colors.clear();
    settings.editors.clear();
    settings.constants.clear();
    project
        .document
        .apply(Op::SetProjectSettings { settings })
        .unwrap();
    let removed = sync(&mut project);
    assert_eq!(tail(&removed), reference);
}

#[test]
fn existing_manifest_gets_no_reference() {
    let (dir, mut project) = project_with(PLAIN);
    let mut settings = project.document.settings().clone();
    settings.defaults.background = ff2_core::ColorRef::parse("#102030").unwrap();
    project
        .document
        .apply(Op::SetProjectSettings { settings })
        .unwrap();
    project
        .files
        .sync(&project.document, &HashSet::new())
        .unwrap();
    let written = fs::read_to_string(dir.path().join("project.toml")).unwrap();
    assert!(!written.contains("Options you can set"), "{written}");
}

#[test]
fn new_manifest_text_snapshot() {
    insta::assert_snapshot!("new_manifest_text_snapshot", new_text());
}

#[test]
fn default_dashes_and_line_ends_load_and_bad_ones_are_refused() {
    let text =
        format!("{PLAIN}\n[defaults]\ndash = [8, 4.5]  # draft look\nline_cap = \"round\"\n");
    let (_, data) = parse(&text).unwrap();
    let stroke = data.settings.defaults.line_stroke();
    let dash: Vec<f64> = stroke.dash.iter().map(|c| c.to_f64()).collect();
    assert_eq!(dash, [8.0, 4.5]);
    assert_eq!(stroke.line_cap, ff2_core::LineCap::Round);
    for (line, key) in [
        ("dash = [4, -1]", "defaults.dash"),
        ("dash = [4, \"x\"]", "defaults.dash"),
        ("dash = 4", "defaults.dash"),
        ("line_cap = \"butt\"", "defaults.line_cap"),
    ] {
        let error = parse(&format!("{PLAIN}\n[defaults]\n{line}\n")).err();
        let error = error.map(|e| e.to_string()).unwrap_or_default();
        assert!(error.contains(key), "{line}: {error}");
    }
}

#[test]
fn rewriting_a_manifest_leaves_written_dash_settings_as_they_are() {
    // Spelled the usual way or not, and even when they say nothing new.
    for lines in [
        "",
        "dash = [8,4]   # mine\nline_cap = \"flat\"\n",
        "dash = []\n",
    ] {
        let text = format!("{PLAIN}\n[defaults]\ncorner_radius = 0\n{lines}");
        let (dir, mut project) = project_with(&text);
        let mut settings = project.document.settings().clone();
        settings.defaults.corner_radius = ff2_core::Coord::from_pixels(4);
        project
            .document
            .apply(Op::SetProjectSettings { settings })
            .unwrap();
        project
            .files
            .sync(&project.document, &HashSet::new())
            .unwrap();
        let written = fs::read_to_string(dir.path().join("project.toml")).unwrap();
        assert!(written.contains("corner_radius = 4"), "{written}");
        assert!(written.contains(lines), "{written}");
        assert_eq!(
            written.matches("dash").count(),
            lines.matches("dash").count(),
            "{written}"
        );
    }
}
