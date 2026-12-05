//! Styles in the editor (feature 028): tool styles, the Style tab's rows and commands, and the
//! Styles view, without Python.

mod support;

use fairyflow_core::{
    ColorRef, ConstValue, Coord, ElementId, NumberRef, Op, Settings, Style, StyleProps,
};
use fairyflow_server::console::{
    CommandRequest, CommandResult, CommandStatus, ConsoleJob, ConsoleReply,
};
use fairyflow_server::protocol::{
    Change, ClientMessage, ConsoleLineKind, EditValue, PanelTarget, PanelView, PropertyRow,
    RowSource, RowValue, ServerMessage, StyleSummary, StyleView, Tool,
};
use fairyflow_server::session::Session;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use support::eid;
use support::*;

fn setup() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    session.take_console_jobs();
    session.console_reply(ConsoleReply::Trust(
        fairyflow_server::console::TrustStatus::NoCode { known: false },
    ));
    session.take_outbound();
    (dir, session)
}

fn change_settings(session: &mut Session, change: impl FnOnce(&mut Settings)) {
    let mut settings = session.document().settings().clone();
    change(&mut settings);
    session
        .commit_for_tests(vec![Op::SetProjectSettings { settings }])
        .unwrap();
}

fn width(pixels: i32) -> Option<NumberRef> {
    Some(NumberRef::Literal(Coord::from_pixels(pixels)))
}

/// Adds the style `connector` (4 px wide), and `optional` based on it.
fn add_styles(session: &mut Session) {
    change_settings(session, |settings| {
        let connector = StyleProps {
            stroke_width: width(4),
            ..StyleProps::default()
        };
        settings
            .styles
            .push(("connector".to_string(), Style::new(connector)));
        settings.styles.push((
            "optional".to_string(),
            Style {
                base: Some("connector".to_string()),
                props: StyleProps::default(),
            },
        ));
    });
}

fn draw_line(session: &mut Session, y: f64) {
    drag(session, (100.0, y), (600.0, y), Tool::Line);
}

fn tool_style(session: &mut Session, tool: Tool, style: &str) {
    session.handle(ClientMessage::ToolStyle {
        tool,
        style: Some(style.to_string()),
    });
}

fn echoes(messages: &[ServerMessage]) -> Vec<String> {
    messages
        .iter()
        .filter_map(|m| match m {
            ServerMessage::ConsoleLine {
                kind: ConsoleLineKind::Echo,
                text,
                ..
            } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn tool_styles(messages: &[ServerMessage]) -> Option<BTreeMap<Tool, String>> {
    messages.iter().rev().find_map(|m| match m {
        ServerMessage::ToolStyles { styles } => Some(styles.clone()),
        _ => None,
    })
}

fn link(session: &Session, id: &str) -> (Option<String>, bool) {
    let scene = session.document().scene(session.current_scene()).unwrap();
    let element = scene.element(&ElementId::parse(id).unwrap()).unwrap();
    (
        element.style().map(str::to_string),
        element.own().is_empty(),
    )
}

#[test]
fn a_tool_gives_new_elements_its_style_for_as_long_as_the_editor_is_open() {
    let (dir, mut s) = setup();
    add_styles(&mut s);
    tool_style(&mut s, Tool::Line, "connector");
    draw_line(&mut s, 100.0);
    draw(&mut s, 700.0, 300.0);
    assert_eq!(link(&s, "path1"), (Some("connector".to_string()), true));
    assert_eq!(link(&s, "rect1"), (None, true), "each tool has its own");
    let sent = s.take_outbound();
    assert_eq!(
        tool_styles(&sent),
        Some(BTreeMap::from([(Tool::Line, "connector".to_string())]))
    );
    let echoed = echoes(&sent);
    assert!(echoed[0].starts_with("Line("), "{echoed:?}");
    assert!(echoed[0].contains("style=\"connector\""), "{echoed:?}");
    assert!(!echoed[1].contains("style="), "{echoed:?}");

    // Deleting the chosen style returns the tool to its built-in one.
    change_settings(&mut s, |settings| {
        settings.styles.retain(|(name, _)| name != "connector");
    });
    assert_eq!(tool_styles(&s.take_outbound()), Some(BTreeMap::new()));

    // The choice is not saved: an editor opened again starts without it.
    tool_style(&mut s, Tool::Line, "optional");
    drop(s);
    let mut reopened = session_at(&dir.path().join("talk"));
    assert_eq!(
        tool_styles(&reopened.take_outbound()),
        Some(BTreeMap::new())
    );
}

#[test]
fn the_arrow_tool_makes_arrows_of_its_style() {
    let (_dir, mut s) = setup();
    add_styles(&mut s);
    tool_style(&mut s, Tool::Arrow, "connector");
    drag(&mut s, (100.0, 100.0), (600.0, 300.0), Tool::Arrow);
    assert_eq!(link(&s, "path1"), (Some("connector".to_string()), true));
    let echoed = echoes(&s.take_outbound());
    assert!(
        echoed[0].starts_with("Arrow(") && echoed[0].ends_with("style=\"connector\")"),
        "{echoed:?}"
    );
    let scene = s.document().scene(s.current_scene()).unwrap();
    let arrow = scene.element(&ElementId::new("path", 1)).unwrap();
    assert!(matches!(arrow.kind(), fairyflow_core::ElementKind::Path(p) if p.is_arrow()));
}

fn view(session: &mut Session, ids: &[&str]) -> PanelView {
    session.handle(ClientMessage::Select {
        ids: ids.iter().map(|id| eid(id)).collect(),
    });
    session.publish_state_for_tests();
    session
        .take_outbound()
        .into_iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::Properties { view } => Some(*view),
            _ => None,
        })
        .expect("a view")
}

fn row<'a>(rows: &'a [PropertyRow], member: &str) -> &'a PropertyRow {
    rows.iter()
        .find(|r| r.member == member)
        .unwrap_or_else(|| panic!("no row {member}"))
}

/// The source of a value of a combined row, and where it is inherited from.
fn part(rows: &[PropertyRow], of: &str, member: &str) -> (RowSource, Option<String>) {
    let part = row(rows, of)
        .parts
        .iter()
        .find(|p| p.member == member)
        .expect("a part");
    (part.source, part.inherited_from.clone())
}

fn from(style: &str) -> (RowSource, Option<String>) {
    (RowSource::Inherited, Some(style.to_string()))
}

#[test]
fn element_rows_say_whether_a_value_is_set_or_where_it_comes_from() {
    let (_dir, mut s) = setup();
    add_styles(&mut s);
    tool_style(&mut s, Tool::Line, "optional");
    draw_line(&mut s, 100.0);
    stroked(&mut s, "path1", 9, |_| {});
    tool_style(&mut s, Tool::Line, "connector");
    draw_line(&mut s, 300.0);

    let shown = view(&mut s, &["path2"]);
    let rows = &shown.single.as_ref().unwrap().rows;
    let picker = row(rows, "style");
    assert!(
        matches!(&picker.value, RowValue::Choice { value, options }
            if value == "connector"
                && options == &["shape", "line", "arrow", "text", "code", "connector", "optional"]),
        "{:?}",
        picker.value
    );
    assert_eq!(part(rows, "stroke", "stroke_width"), from("connector"));
    assert_eq!(part(rows, "stroke", "stroke_color"), from("line"));
    // No style sets the line ends: the editor's built-in value.
    let cap = row(rows, "line_cap");
    assert_eq!(
        (cap.source, &cap.inherited_from),
        (RowSource::Inherited, &None)
    );
    let style = shown.style.unwrap();
    assert_eq!(
        (style.name.as_deref(), style.overrides),
        (Some("connector"), false)
    );

    let shown = view(&mut s, &["path1"]);
    let rows = &shown.single.as_ref().unwrap().rows;
    assert_eq!(
        part(rows, "stroke", "stroke_width"),
        (RowSource::Static, None)
    );
    assert!(shown.style.unwrap().overrides);

    // Two styles show as mixed; a value set on one of them can be reset on both.
    let shown = view(&mut s, &["path1", "path2"]);
    let rows = &shown.multi.as_ref().unwrap().rows;
    assert!(
        matches!(&row(rows, "style").value, RowValue::Choice { value, .. } if value.is_empty())
    );
    assert_eq!(part(rows, "stroke", "stroke_width").0, RowSource::Static);
    // Inherited on both stays inherited.
    assert_eq!(
        part(rows, "end_head", "end_head"),
        (RowSource::Inherited, None)
    );
    assert_eq!(shown.style.unwrap().name, None);
}

/// The command a panel change runs, or the error sent back to the field. The command's reply is
/// given at once, so the next one can run.
fn command(
    session: &mut Session,
    targets: &[&str],
    target: PanelTarget,
    change: Change,
) -> Result<String, String> {
    session.take_console_jobs();
    session.handle(ClientMessage::PanelEdit {
        request: 7,
        targets: targets.iter().map(|t| t.to_string()).collect(),
        target,
        change,
    });
    let jobs = session.take_console_jobs();
    let text = jobs.iter().find_map(|job| match job {
        ConsoleJob::Run { text, .. } => Some(text.clone()),
        _ => None,
    });
    if let Some(text) = text {
        session.console_reply(ConsoleReply::Result(Box::new(CommandResult {
            status: CommandStatus::Ok,
            output: String::new(),
            error: None,
            ops: Vec::new(),
            allocator: Default::default(),
            request: CommandRequest::None,
            summary: None,
            side_effects: Vec::new(),
            copy_history: Vec::new(),
            selection: None,
            playhead: None,
            open_files: Vec::new(),
            created_files: Vec::new(),
            clipboard: None,
            force: false,
            regenerate: Vec::new(),
            locations: Vec::new(),
            code_load: None,
        })));
        return Ok(text);
    }
    Err(session
        .take_outbound()
        .into_iter()
        .find_map(|m| match m {
            ServerMessage::PropertyError { request: 7, text } => Some(text),
            _ => None,
        })
        .expect("either a command or an error"))
}

fn set(member: &str, value: EditValue) -> Change {
    Change::Set {
        member: member.to_string(),
        value,
    }
}

fn text(value: &str) -> EditValue {
    EditValue::Text(value.to_string())
}

#[test]
fn the_style_tab_actions_run_their_console_commands() {
    let (_dir, mut s) = setup();
    add_styles(&mut s);
    draw_line(&mut s, 100.0);
    draw_line(&mut s, 300.0);
    let inherit = |member: Option<&str>| Change::Inherit {
        member: member.map(str::to_string),
    };
    let new = Change::NewStyle {
        name: "wire".to_string(),
    };
    let cases: Vec<(&[&str], Change, &str)> = vec![
        (
            &["path1"],
            set("style", text("connector")),
            "path1.style = \"connector\"",
        ),
        (
            &["path1", "path2"],
            set("style", text("connector")),
            "scene.pick(\"path1\", \"path2\").style = \"connector\"",
        ),
        (
            &["path1"],
            inherit(Some("stroke_width")),
            "path1.inherit(\"stroke_width\")",
        ),
        (&["path1"], inherit(None), "path1.inherit()"),
        (
            &["path1"],
            new,
            "project.styles.from_element(path1, \"wire\")",
        ),
        (
            &["path1"],
            Change::UpdateStyle,
            "project.styles.line.update_from(path1)",
        ),
    ];
    for (targets, change, expected) in cases {
        let ran = command(&mut s, targets, PanelTarget::Selection, change);
        assert_eq!(ran.as_deref(), Ok(expected));
    }
}

#[test]
fn the_styles_view_edits_run_their_console_commands() {
    let (_dir, mut s) = setup();
    add_styles(&mut s);
    let of = |name: &str| PanelTarget::Style {
        name: name.to_string(),
    };
    let rename = Change::RenameStyle {
        name: "link".to_string(),
    };
    let cases = [
        (
            set("stroke_width", EditValue::Number(3.0)),
            "project.styles.connector.stroke_width = 3",
        ),
        (
            set("stroke_width", text("thick")),
            "project.styles.connector.stroke_width = \"thick\"",
        ),
        (
            set("dash", text("12 6")),
            "project.styles.connector.dash = [12, 6]",
        ),
        (
            set("dash", text("dashed")),
            "project.styles.connector.dash = \"dashed\"",
        ),
        (
            set("italic", EditValue::Bool(true)),
            "project.styles.connector.italic = True",
        ),
        (
            Change::Switch {
                member: "fill".to_string(),
                on: false,
            },
            "project.styles.connector.fill = \"none\"",
        ),
        (
            Change::Inherit {
                member: Some("stroke_width".to_string()),
            },
            "del project.styles.connector.stroke_width",
        ),
        (
            set("base", text("line")),
            "project.styles.connector.base = \"line\"",
        ),
        (
            set("base", text("")),
            "project.styles.connector.base = None",
        ),
        (rename, "project.styles.connector.rename(\"link\")"),
        (Change::DeleteStyle, "del project.styles.connector"),
    ];
    for (change, expected) in cases {
        let ran = command(&mut s, &[], of("connector"), change);
        assert_eq!(ran.as_deref(), Ok(expected));
    }
    let refused = command(&mut s, &[], of("gone"), Change::DeleteStyle);
    assert_eq!(refused, Err("no style \"gone\"".to_string()));
}

fn styles_view(messages: Vec<ServerMessage>) -> (Vec<StyleSummary>, Option<StyleView>) {
    let mut found = (Vec::new(), None);
    for message in messages {
        match message {
            ServerMessage::Styles { styles } => found.0 = styles,
            ServerMessage::StyleRows { view } => found.1 = view.map(|view| *view),
            _ => {}
        }
    }
    found
}

#[test]
fn the_styles_view_lists_every_style_and_shows_the_selected_ones_rows() {
    let (_dir, mut s) = setup();
    change_settings(&mut s, |settings| {
        let orange = fairyflow_core::Color::from_rgba8(255, 165, 0, 255);
        settings.constants = vec![
            (
                "thick".to_string(),
                ConstValue::Number(fairyflow_core::Ratio::from_f64(6.0).unwrap()),
            ),
            ("accent".to_string(), ConstValue::Color(orange)),
        ];
    });
    add_styles(&mut s);
    tool_style(&mut s, Tool::Line, "optional");
    draw_line(&mut s, 100.0);
    draw_line(&mut s, 300.0);
    s.take_outbound();
    s.handle(ClientMessage::SelectStyle {
        name: Some("optional".to_string()),
    });
    s.publish_state_for_tests();
    // The list was sent when the styles changed; a new window gets it again.
    s.client_connected();
    s.publish_state_for_tests();
    let sent = s.take_outbound();
    let palette: Vec<String> = sent
        .iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::State { palette, .. } => {
                Some(palette.iter().map(|entry| entry.name.clone()).collect())
            }
            _ => None,
        })
        .expect("a state");
    assert_eq!(palette, ["accent"], "color menus list color constants only");
    let (styles, shown) = styles_view(sent);
    let names: Vec<&str> = styles.iter().map(|style| style.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "shape",
            "line",
            "arrow",
            "text",
            "code",
            "connector",
            "optional"
        ]
    );
    let optional = &styles[6];
    assert_eq!(optional.chain, ["optional", "connector"]);
    assert_eq!((optional.users, optional.scenes), (2, 1));

    let shown = shown.expect("the selected style's rows");
    assert_eq!(shown.rows.len(), fairyflow_core::style::PROPERTIES.len());
    let width = row(&shown.rows, "stroke_width");
    assert_eq!(
        (width.source, width.inherited_from.as_deref()),
        (RowSource::Inherited, Some("connector"))
    );
    assert!(
        matches!(&width.value, RowValue::Ref { text, constants }
            if text == "4" && constants == &["thick"]),
        "{:?}",
        width.value
    );
    // Its users are lines, so what neither it nor its base sets comes from `line`.
    assert_eq!(
        row(&shown.rows, "stroke_color").inherited_from.as_deref(),
        Some("line")
    );
    assert!(
        matches!(&shown.base.value, RowValue::Choice { value, options }
            if value == "connector" && !options.contains(&"optional".to_string())),
        "{:?}",
        shown.base.value
    );

    // A change of a style redraws the thumbnails once editing pauses.
    s.take_thumbnail_jobs(Instant::now() + Duration::from_secs(5));
    change_settings(&mut s, |settings| {
        settings.styles.retain(|(name, _)| name != "connector");
        settings.styles.last_mut().unwrap().1.base = None;
        settings.styles.last_mut().unwrap().1.props.stroke_color =
            Some(ColorRef::Named("accent".to_string()));
    });
    assert_eq!(
        s.take_thumbnail_jobs(Instant::now() + Duration::from_secs(5))
            .len(),
        1
    );
    let (_, shown) = styles_view(s.take_outbound());
    let rows = shown.expect("still selected").rows;
    assert_eq!(row(&rows, "stroke_color").source, RowSource::Static);
}

#[test]
fn problems_name_missing_built_in_styles_and_a_base_on_one() {
    let (_dir, mut s) = setup();
    change_settings(&mut s, |settings| {
        settings.styles.retain(|(name, _)| name != "arrow");
        settings.styles[0].1.base = Some("line".to_string());
    });
    let problems: Vec<String> = s
        .take_outbound()
        .into_iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::Problems { items } => Some(items.into_iter().map(|p| p.text).collect()),
            _ => None,
        })
        .expect("problems");
    assert_eq!(
        problems,
        [
            "project.toml: styles: \"arrow\" is missing; built-in values are used",
            "project.toml: styles.shape.base: built-in styles have no base",
        ]
    );
}

/// A style's gradient fill shows as a gradient row, and its fill row's modes and edits are the
/// element's, on the style (feature 033).
#[test]
fn a_styles_gradient_fill_shows_and_edits_as_an_elements_does() {
    use fairyflow_server::protocol::GradientEdit;
    let (_dir, mut s) = setup();
    change_settings(&mut s, |settings| {
        let mut props = StyleProps::default();
        props
            .set(
                "fill",
                serde_json::json!({"linear": {"angle": 135, "stops": [[0, "#000080"], [1, "#008080"]]}}),
            )
            .unwrap();
        settings
            .styles
            .push(("hero".to_string(), Style::new(props)));
    });
    s.take_outbound();
    s.handle(ClientMessage::SelectStyle {
        name: Some("hero".to_string()),
    });
    s.publish_state_for_tests();
    let (_, shown) = styles_view(s.take_outbound());
    let shown = shown.expect("the selected style's rows");
    assert!(
        matches!(&row(&shown.rows, "fill").value, RowValue::Gradient { angle, stops }
            if *angle == 135.0 && stops.len() == 2 && stops[1].hex == "#008080"),
        "{:?}",
        row(&shown.rows, "fill").value
    );
    let hero = PanelTarget::Style {
        name: "hero".to_string(),
    };
    let mode = |mode: &str| {
        set(
            "fill",
            EditValue::Mode {
                mode: mode.to_string(),
            },
        )
    };
    assert_eq!(
        command(&mut s, &[], hero.clone(), mode("solid")).as_deref(),
        Ok("project.styles.hero.fill = \"#000080\"")
    );
    assert_eq!(
        command(&mut s, &[], hero.clone(), mode("none")).as_deref(),
        Ok("project.styles.hero.fill = \"none\"")
    );
    let edit = set(
        "fill",
        EditValue::Gradient {
            gradient: GradientEdit {
                angle: 90.0,
                stops: vec![(0.0, "#000080".to_string()), (1.0, "white".to_string())],
            },
        },
    );
    assert_eq!(
        command(&mut s, &[], hero, edit).as_deref(),
        Ok("project.styles.hero.fill = gradient(\"#000080\", \"#ffffff\", angle=90)")
    );
}
