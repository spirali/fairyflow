//! Properties-panel changes become console commands (research R-01), without Python.

mod support;

use fairyflow_core::{IdAllocator, Op};
use fairyflow_server::console::{
    CommandRequest, CommandResult, CommandStatus, ConsoleJob, ConsoleReply,
};
use fairyflow_server::protocol::{
    Change, ClientMessage, ConsoleLineKind, EditValue, ServerMessage,
};
use fairyflow_server::session::Session;
use support::eid;
use support::*;

fn setup() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    session.take_console_jobs();
    session.console_reply(ConsoleReply::Trust(
        fairyflow_server::console::TrustStatus::NoCode { known: false },
    ));
    draw(&mut session, 100.0, 100.0);
    draw(&mut session, 500.0, 100.0);
    session.take_outbound();
    (dir, session)
}

/// The command a panel change runs, or the error sent back to the field.
fn command(session: &mut Session, targets: &[&str], change: Change) -> Result<String, String> {
    session.handle(ClientMessage::PanelEdit {
        target: Default::default(),
        request: 7,
        targets: targets.iter().map(|t| t.to_string()).collect(),
        change,
    });
    let jobs = session.take_console_jobs();
    if let [ConsoleJob::Run { text, .. }] = jobs.as_slice() {
        return Ok(text.clone());
    }
    let error = session.take_outbound().into_iter().find_map(|m| match m {
        ServerMessage::PropertyError { request: 7, text } => Some(text),
        _ => None,
    });
    Err(error.expect("either a command or an error"))
}

fn set(member: &str, value: EditValue) -> Change {
    Change::Set {
        member: member.to_string(),
        value,
    }
}

fn finish(session: &mut Session, status: CommandStatus, ops: Vec<Op>, error: Option<&str>) {
    session.console_reply(ConsoleReply::Result(Box::new(CommandResult {
        status,
        output: String::new(),
        error: error.map(str::to_string),
        ops,
        allocator: IdAllocator::default(),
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
}

#[test]
fn values_are_formatted_as_the_console_writes_them() {
    let (_dir, mut s) = setup();
    assert_eq!(
        command(&mut s, &["rect1"], set("w", EditValue::Number(300.0))).unwrap(),
        "rect1.w = 300"
    );
    // Each command waits for the previous one, so finish it.
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    let cases: Vec<(Vec<&str>, Change, &str)> = vec![
        (
            vec!["rect1"],
            set("opacity", EditValue::Number(0.123456)),
            "rect1.opacity = 0.1235",
        ),
        (
            vec!["rect1"],
            set("x", EditValue::Text(" 12.5 ".into())),
            "rect1.x = 12.5",
        ),
        (
            vec!["rect1"],
            set("fill", EditValue::Text("#ff8800".into())),
            "rect1.fill = \"#ff8800\"",
        ),
        (
            vec!["rect1"],
            set("w", EditValue::Text("fill".into())),
            "rect1.w = \"fill\"",
        ),
        (
            vec!["rect1"],
            set("w", EditValue::Text("rel(1, -40)".into())),
            "rect1.w = rel(1) - 40",
        ),
        (
            vec!["rect1"],
            set("w", EditValue::Text("rel(0.5)".into())),
            "rect1.w = rel(0.5)",
        ),
        (
            vec!["rect1"],
            set("clip_left", EditValue::Number(0.25)),
            "rect1.clip_left = 0.25",
        ),
        (
            vec!["rect1", "rect2"],
            set("clip_right", EditValue::Number(0.5)),
            "scene.pick(\"rect1\", \"rect2\").clip_right = 0.5",
        ),
        (
            vec!["rect1"],
            set("scale", EditValue::Pair([2.0, 1.5])),
            "rect1.scale = (2, 1.5)",
        ),
        (
            vec!["rect1"],
            set("pivot", EditValue::Null(None)),
            "rect1.pivot = None",
        ),
        (
            vec!["rect1", "rect2"],
            set("opacity", EditValue::Number(0.5)),
            "scene.pick(\"rect1\", \"rect2\").opacity = 0.5",
        ),
        (
            vec!["rect1"],
            Change::Switch {
                member: "stroke".into(),
                on: false,
            },
            "rect1.stroke = None",
        ),
        (
            vec!["rect1"],
            Change::ClearTrack { member: "y".into() },
            "rect1.clear_key(\"y\")",
        ),
        (
            vec!["rect1"],
            Change::Fade {
                side: "out".into(),
                seconds: Some(0.5),
            },
            "rect1.fade_out = 0.5",
        ),
        (
            vec!["rect1"],
            Change::Wipe {
                side: "in".into(),
                direction: Some("right".into()),
                seconds: Some(0.3),
            },
            "rect1.wipe_in = (\"right\", 0.3)",
        ),
        (
            vec!["rect1"],
            Change::Wipe {
                side: "out".into(),
                direction: None,
                seconds: None,
            },
            "rect1.wipe_out = None",
        ),
        (
            vec!["rect1", "rect2"],
            Change::Strip {
                action: "top".into(),
                gap: None,
            },
            "scene.pick(\"rect1\", \"rect2\").align(\"top\")",
        ),
        (
            vec!["rect1", "rect2"],
            Change::Strip {
                action: "distribute_h".into(),
                gap: Some(20.0),
            },
            "scene.pick(\"rect1\", \"rect2\").distribute_h(20)",
        ),
        (
            vec!["rect1", "rect2"],
            Change::Strip {
                action: "center_on_slide".into(),
                gap: None,
            },
            "scene.pick(\"rect1\", \"rect2\").center_on_slide()",
        ),
        (
            vec!["rect1"],
            Change::Expression {
                own: "y".into(),
                text: "rect2.bottom + 10".into(),
            },
            "rect1.y = expr(\"rect2.bottom + 10\")",
        ),
    ];
    for (targets, change, expected) in cases {
        let text = command(&mut s, &targets, change).unwrap();
        assert_eq!(text, expected);
        finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    }
}

#[test]
fn stroke_parts_keep_the_other_part() {
    let (_dir, mut s) = setup();
    let cases = [
        (
            set("stroke_width", EditValue::Number(4.0)),
            "rect1.stroke_width = 4",
        ),
        (
            set("stroke_color", EditValue::Text("red".into())),
            "rect1.stroke_color = \"red\"",
        ),
    ];
    for (change, expected) in cases {
        assert_eq!(command(&mut s, &["rect1"], change).unwrap(), expected);
        finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    }
}

#[test]
fn bad_requests_are_refused_without_running_anything() {
    let (_dir, mut s) = setup();
    for change in [
        set("w", EditValue::Text("wide".into())),
        set("__class__", EditValue::Number(1.0)),
        set("x", EditValue::Bool(true)),
        Change::Expression {
            own: "left".into(),
            text: "a\nb".into(),
        },
    ] {
        assert!(command(&mut s, &["rect1"], change).is_err());
    }
    assert!(command(&mut s, &["nothing9"], set("x", EditValue::Number(1.0))).is_err());
}

#[test]
fn success_is_echoed_as_a_gui_action_and_failure_goes_to_the_field() {
    let (_dir, mut s) = setup();
    command(&mut s, &["rect1"], set("w", EditValue::Number(300.0))).unwrap();
    s.take_outbound();
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    let out = s.take_outbound();
    assert!(out.iter().any(|m| matches!(m,
        ServerMessage::ConsoleLine { kind: ConsoleLineKind::Echo, text, .. } if text == "rect1.w = 300")));
    assert!(!out.iter().any(|m| matches!(
        m,
        ServerMessage::ConsoleLine {
            kind: ConsoleLineKind::Command,
            ..
        }
    )));

    command(&mut s, &["rect1"], set("w", EditValue::Number(-5.0))).unwrap();
    s.take_outbound();
    finish(
        &mut s,
        CommandStatus::Error,
        Vec::new(),
        Some("ValueError: rect1.w: expected a positive number, got -5"),
    );
    let out = s.take_outbound();
    assert!(out.iter().any(|m| matches!(m,
        ServerMessage::PropertyError { request: 7, text } if text == "ValueError: rect1.w: expected a positive number, got -5")));
    assert!(
        !out.iter()
            .any(|m| matches!(m, ServerMessage::ConsoleLine { .. }))
    );
}

#[test]
fn a_change_while_a_command_runs_is_refused_with_the_busy_message() {
    let (_dir, mut s) = setup();
    s.handle(ClientMessage::ConsoleRun {
        text: "rect1.x = 5".to_string(),
    });
    s.take_console_jobs();
    let error = command(&mut s, &["rect1"], set("w", EditValue::Number(300.0))).unwrap_err();
    assert_eq!(error, fairyflow_server::console::BUSY);
}

fn add_text(session: &mut Session) {
    use fairyflow_core::{Coord, Element, ElementId, ElementKind, Placement, Text, TextStyle};
    let scene = session.current_scene().clone();
    session
        .commit_for_tests(vec![Op::InsertElement {
            scene,
            parent: None,
            index: 0,
            element: Element::new(
                ElementId::new("text", 1),
                Placement::at(Coord::from_pixels(10), Coord::from_pixels(10)),
                ElementKind::Text(Text::new("hi", TextStyle::default())),
            ),
        }])
        .unwrap();
}

#[test]
fn weight_and_italic_become_their_console_commands() {
    let (_dir, mut s) = setup();
    add_text(&mut s);
    for (change, expected) in [
        (
            set("weight", EditValue::Number(800.0)),
            "text1.weight = 800",
        ),
        (
            set("weight", EditValue::Text("bold".into())),
            "text1.weight = \"bold\"",
        ),
        (set("italic", EditValue::Bool(true)), "text1.italic = True"),
        (set("rich", EditValue::Bool(false)), "text1.rich = False"),
    ] {
        assert_eq!(
            command(&mut s, &["text1"], change),
            Ok(expected.to_string())
        );
        finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    }
    assert!(command(&mut s, &["text1"], set("weight", EditValue::Number(1001.0))).is_err());
}

#[test]
fn clearing_a_style_member_is_refused_at_the_field() {
    let (_dir, mut s) = setup();
    add_text(&mut s);
    for member in ["font", "size", "color", "weight"] {
        assert!(
            command(
                &mut s,
                &["text1"],
                set(member, EditValue::Text(String::new()))
            )
            .is_err(),
            "{member}"
        );
        assert!(
            command(&mut s, &["text1"], set(member, EditValue::Null(None))).is_err(),
            "{member}"
        );
    }
}

/// The text with another font, as the console would change it.
fn font_warnings(session: &mut Session) -> Vec<String> {
    session.handle(ClientMessage::Viewport {
        width: 960.0,
        height: 540.0,
        dpr: 1.0,
    });
    while session.next_render().is_some() {}
    session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Notice { text, .. } if text.contains("Nonexistent") => Some(text),
            _ => None,
        })
        .collect()
}

/// Sets the font of `text1` the way the panel does (a panel command, then its result) or the way
/// the console does (the result alone), and returns the notices about it (FR-018).
fn notices_after_setting_a_missing_font(from_panel: bool, selected: bool) -> Vec<String> {
    let (_dir, mut s) = setup();
    add_text(&mut s);
    if selected {
        s.handle(ClientMessage::Select {
            ids: vec![eid("text1")],
        });
    }
    if from_panel {
        command(
            &mut s,
            &["text1"],
            set("font", EditValue::Text("Nonexistent Sans".into())),
        )
        .unwrap();
        let op = font_op(&s, "text1", "Nonexistent Sans");
        finish(&mut s, CommandStatus::Ok, vec![op], None);
    } else {
        let op = font_op(&s, "text1", "Nonexistent Sans");
        s.commit_for_tests(vec![op]).unwrap();
    }
    font_warnings(&mut s)
}

#[test]
fn a_missing_font_is_the_same_warning_from_the_panel_and_the_console() {
    // Shown at the font field while the element is selected: no notice, whoever set it.
    assert!(notices_after_setting_a_missing_font(true, true).is_empty());
    assert!(notices_after_setting_a_missing_font(false, true).is_empty());
    // Not selected, nothing shows it at a field: a notice either way.
    assert_eq!(notices_after_setting_a_missing_font(true, false).len(), 1);
    assert_eq!(notices_after_setting_a_missing_font(false, false).len(), 1);
}

#[test]
fn a_ping_is_answered_by_the_session_even_while_a_command_runs() {
    let (_dir, mut s) = setup();
    add_text(&mut s);
    command(&mut s, &["text1"], set("weight", EditValue::Number(800.0))).unwrap();
    s.take_outbound();
    s.handle(ClientMessage::Ping);
    assert!(
        s.take_outbound()
            .iter()
            .any(|m| matches!(m, ServerMessage::Pong)),
        "the heartbeat does not wait for the console (R-15)"
    );
}

#[test]
fn aligning_runs_align_to_in_the_parent_or_a_picked_target() {
    let (_dir, mut s) = setup();
    let align = |x: f64, y: f64, to: Option<&str>| Change::ChildAlign {
        choice: None,
        x: Some(x),
        y: Some(y),
        to: to.map(str::to_string),
    };
    assert_eq!(
        command(&mut s, &["rect1"], align(0.2, 0.3, None)).unwrap(),
        "rect1.align_to(x=0.2, y=0.3)"
    );
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    assert_eq!(
        command(&mut s, &["rect1"], align(1.0, 0.5, Some("rect2"))).unwrap(),
        "rect1.align_to(x=1, y=0.5, to=rect2)"
    );
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    assert_eq!(
        command(&mut s, &["rect1"], align(0.5, 0.5, Some("rect1"))).unwrap_err(),
        "an element cannot be aligned inside itself"
    );
}

#[test]
fn keys_are_added_and_removed_at_the_playhead() {
    let (_dir, mut s) = setup();
    let add = |member: &str| Change::AddKey {
        member: member.into(),
    };
    let cases: Vec<(Vec<&str>, Change, &str)> = vec![
        (vec!["rect1"], add("x"), "rect1.key(\"x\")"),
        (
            vec!["rect1"],
            add("stroke"),
            "rect1.key(\"stroke_color\", \"stroke_width\")",
        ),
        (
            vec!["rect1", "rect2"],
            add("x"),
            "scene.pick(\"rect1\", \"rect2\").key(\"x\")",
        ),
        (
            vec!["rect1", "rect2"],
            Change::Expression {
                own: "w".into(),
                text: "rect1.w / 2".into(),
            },
            "scene.pick(\"rect1\", \"rect2\").w = expr(\"rect1.w / 2\")",
        ),
        (
            vec!["rect1"],
            set("opacity", EditValue::Text("50%".into())),
            "rect1.opacity = 0.5",
        ),
    ];
    for (targets, change, expected) in cases {
        assert_eq!(command(&mut s, &targets, change).unwrap(), expected);
        finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    }
    assert!(
        command(&mut s, &["rect1"], add("size"))
            .unwrap_err()
            .contains("cannot be animated")
    );
    assert!(
        command(
            &mut s,
            &["rect1"],
            set("rotation", EditValue::Text("50%".into()))
        )
        .is_err()
    );
    // Nothing is keyed yet, so there is no key to remove.
    let gone = Change::RemoveKey { member: "x".into() };
    assert_eq!(
        command(&mut s, &["rect1"], gone).unwrap_err(),
        "no key of x here"
    );
}

#[test]
fn a_key_under_the_playhead_is_removed_by_its_moment() {
    use fairyflow_core::track::{Key, Property, Value};
    use fairyflow_core::{Ease, ElementId, Ratio};
    let (_dir, mut s) = setup();
    let scene = s.current_scene().clone();
    let segment = s.document().scene(&scene).unwrap().segments()[0]
        .id()
        .clone();
    let key = |at: u32, v: f64| Key {
        seg: segment.clone(),
        at,
        v: Value::Number(Ratio::from_f64(v).unwrap()),
        ease: Ease::Linear,
    };
    s.commit_for_tests(vec![Op::SetTrack {
        scene,
        id: ElementId::parse("rect1").unwrap(),
        property: Property::X,
        track: vec![key(0, 10.0), key(1500, 90.0)],
    }])
    .unwrap();
    let remove = || Change::RemoveKey { member: "x".into() };
    assert_eq!(
        command(&mut s, &["rect1"], remove()).unwrap(),
        "rect1.clear_key(\"x\", at=0, segment=1)"
    );
}

#[test]
fn the_stretch_toggle_becomes_a_console_command() {
    use fairyflow_core::{Coord, Element, ElementId, ElementKind, Image, Placement};
    let (_dir, mut s) = setup();
    let scene = s.current_scene().clone();
    s.commit_for_tests(vec![Op::InsertElement {
        scene,
        parent: None,
        index: 0,
        element: Element::new(
            ElementId::new("img", 1),
            Placement::at(Coord::from_pixels(10), Coord::from_pixels(10)),
            ElementKind::Image(Image::new(
                "a.png",
                Some(Coord::from_pixels(100)),
                Some(Coord::from_pixels(300)),
            )),
        ),
    }])
    .unwrap();
    assert_eq!(
        command(&mut s, &["img1"], set("stretch", EditValue::Bool(true))),
        Ok("img1.stretch = True".to_string())
    );
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    assert!(command(&mut s, &["img1"], set("stretch", EditValue::Number(1.0))).is_err());
}

#[test]
fn making_a_size_automatic_sets_none_and_a_rectangle_refuses() {
    use fairyflow_core::{Coord, Element, ElementId, ElementKind, Image, Placement};
    let (_dir, mut s) = setup();
    let scene = s.current_scene().clone();
    s.commit_for_tests(vec![Op::InsertElement {
        scene,
        parent: None,
        index: 0,
        element: Element::new(
            ElementId::new("img", 1),
            Placement::at(Coord::from_pixels(10), Coord::from_pixels(10)),
            ElementKind::Image(Image::new(
                "a.png",
                Some(Coord::from_pixels(300)),
                Some(Coord::from_pixels(100)),
            )),
        ),
    }])
    .unwrap();
    assert_eq!(
        command(&mut s, &["img1"], set("w", EditValue::Null(None))).unwrap(),
        "img1.w = None"
    );
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    assert_eq!(
        command(&mut s, &["rect1"], set("w", EditValue::Null(None))).unwrap_err(),
        "w: a rect's size cannot be automatic"
    );
}

/// A row of two rectangles, 40 and 10 tall, where the second is stretched when `stretched`.
fn add_row(session: &mut Session, stretched: bool) {
    use fairyflow_core::{
        Color, Coord, Direction, Element, ElementId, ElementKind, Expr, Group, Placement, PropKey,
        Ratio, Rect,
    };
    let rect = |n: u64, h: i32| {
        Element::new(
            ElementId::new("rect", n + 10),
            Placement::Auto { align: None },
            ElementKind::Rect(Rect::new(
                (Coord::from_pixels(30), Coord::from_pixels(h)),
                Color::from_rgba8(1, 2, 3, 255),
                None,
                Coord::ZERO,
            )),
        )
    };
    let second = rect(2, 10);
    let second = if stretched {
        second.with_expr(PropKey::H, Expr::parse("fill", PropKey::H).unwrap())
    } else {
        second
    };
    let row = Element::new(
        ElementId::new("group", 1),
        Placement::at(Coord::from_pixels(0), Coord::from_pixels(0)),
        ElementKind::Group(Group::run(
            Direction::Row,
            Ratio::ZERO,
            Coord::from_pixels(10),
            true,
        )),
    )
    .with_children(vec![rect(1, 40), second]);
    let scene = session.current_scene().clone();
    session
        .commit_for_tests(vec![Op::InsertElement {
            scene,
            parent: None,
            index: 0,
            element: row,
        }])
        .unwrap();
}

#[test]
fn stretching_a_child_across_its_row_binds_fill_and_leaving_it_keeps_the_size() {
    let (_dir, mut s) = setup();
    add_row(&mut s, true);
    let choice = |name: &str| Change::ChildAlign {
        choice: Some(name.to_string()),
        x: None,
        y: None,
        to: None,
    };
    assert_eq!(
        command(&mut s, &["rect12"], choice("stretch")).unwrap(),
        "rect12.h = \"fill\""
    );
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    // The stretched child is as tall as its tallest sibling now, and keeps that size.
    assert_eq!(
        command(&mut s, &["rect12"], choice("center")).unwrap(),
        "rect12.h = 40; rect12.align_to(y=0.5)"
    );
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    assert_eq!(
        command(&mut s, &["rect12"], choice("group")).unwrap(),
        "rect12.h = 40; rect12.align_self = None"
    );
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    // A child that is not stretched gets no size statement.
    assert_eq!(
        command(&mut s, &["rect11"], choice("end")).unwrap(),
        "rect11.align_to(y=1)"
    );
}

#[test]
fn dash_changes_become_their_console_commands() {
    let (_dir, mut s) = setup();
    stroked(&mut s, "rect1", 2, |_| {});
    stroked(&mut s, "rect2", 3, |_| {});
    let preset = |name: &str| {
        set(
            "dash",
            EditValue::Preset {
                preset: name.into(),
            },
        )
    };
    let typed = |text: &str| set("dash", EditValue::Text(text.into()));
    let cases: Vec<(Vec<&str>, Change, &str)> = vec![
        (vec!["rect1"], preset("dashed"), "rect1.dash = [8, 4]"),
        (
            vec!["rect1"],
            preset("dotted"),
            "rect1.dash = [0, 4]; rect1.line_cap = \"round\"",
        ),
        (
            vec!["rect1"],
            preset("dash-dot"),
            "rect1.dash = [8, 4, 0, 4]; rect1.line_cap = \"round\"",
        ),
        (vec!["rect1"], preset("solid"), "rect1.dash = []"),
        (
            vec!["rect1"],
            typed("12, 6 2 6"),
            "rect1.dash = [12, 6, 2, 6]",
        ),
        (vec!["rect1"], typed("  "), "rect1.dash = []"),
        (
            vec!["rect1"],
            set("dash", EditValue::Null(None)),
            "rect1.dash = []",
        ),
        (
            vec!["rect1"],
            set("dash_offset", EditValue::Number(3.0)),
            "rect1.dash_offset = 3",
        ),
        (
            vec!["rect1"],
            set("line_cap", EditValue::Text("square".into())),
            "rect1.line_cap = \"square\"",
        ),
        // Presets follow each element's own width, in one command.
        (
            vec!["rect1", "rect2"],
            preset("dashed"),
            "rect1.dash = [8, 4]; rect2.dash = [12, 6]",
        ),
        (
            vec!["rect1", "rect2"],
            preset("solid"),
            "scene.pick(\"rect1\", \"rect2\").dash = []",
        ),
        (
            vec!["rect1", "rect2"],
            typed("5 5"),
            "scene.pick(\"rect1\", \"rect2\").dash = [5, 5]",
        ),
        (
            vec!["rect1"],
            Change::AddKey {
                member: "dash".into(),
            },
            "rect1.key(\"dash\")",
        ),
    ];
    for (targets, change, expected) in cases {
        let text = command(&mut s, &targets, change).unwrap();
        assert_eq!(text, expected);
        finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    }
    for wrong in [
        typed("4 -2"),
        typed("4 x"),
        preset("wavy"),
        set("line_cap", EditValue::Text("butt".into())),
    ] {
        let error = command(&mut s, &["rect1"], wrong).unwrap_err();
        assert!(
            error.starts_with("dash:") || error.starts_with("line_cap:"),
            "{error}"
        );
    }
}

/// Sets an element's own fill from its file form, as a console command would.
fn own_fill(session: &mut Session, id: &str, fill: serde_json::Value) {
    let scene = session.current_scene().clone();
    let id = fairyflow_core::ElementId::parse(id).unwrap();
    let element = session
        .document()
        .scene(&scene)
        .unwrap()
        .element(&id)
        .unwrap();
    let mut own = element.own().clone();
    own.set("fill", fill).unwrap();
    let style = element.style().map(str::to_string);
    session
        .commit_for_tests(vec![Op::SetElementStyle {
            scene,
            id,
            style,
            own,
        }])
        .unwrap();
}

fn mode(mode: &str) -> Change {
    set(
        "fill",
        EditValue::Mode {
            mode: mode.to_string(),
        },
    )
}

/// The fill row's modes and gradient edits become one console command each (feature 033,
/// FR-007, FR-008); an invalid gradient is refused at the field and nothing runs.
#[test]
fn fill_modes_and_gradient_edits_become_one_command_each() {
    use fairyflow_server::protocol::GradientEdit;
    let (_dir, mut s) = setup();
    own_fill(&mut s, "rect1", serde_json::json!("#3fa34d"));
    s.take_outbound();
    let run = |s: &mut Session, targets: &[&str], change| {
        let text = command(s, targets, change);
        finish(s, CommandStatus::Ok, Vec::new(), None);
        text
    };
    assert_eq!(
        run(&mut s, &["rect1"], mode("gradient")).unwrap(),
        "rect1.fill = gradient(\"#3fa34d\", \"#9fd1a6\")"
    );
    // Choosing the mode it has runs nothing, and the field hears it went through.
    s.handle(ClientMessage::PanelEdit {
        target: Default::default(),
        request: 8,
        targets: vec!["rect1".to_string()],
        change: mode("solid"),
    });
    assert!(s.take_console_jobs().is_empty());
    assert!(
        s.take_outbound()
            .iter()
            .any(|m| matches!(m, ServerMessage::PropertyApplied { request: 8 }))
    );
    // Two selected: one command for both, from the first one's fill.
    assert_eq!(
        run(&mut s, &["rect1", "rect2"], mode("gradient")).unwrap(),
        "scene.pick(\"rect1\", \"rect2\").fill = gradient(\"#3fa34d\", \"#9fd1a6\")"
    );
    own_fill(
        &mut s,
        "rect1",
        serde_json::json!({"linear": {"angle": 0, "stops": [[0, "#3fa34d"], [1, "#9fd1a6"]]}}),
    );
    assert_eq!(
        run(&mut s, &["rect1"], mode("solid")).unwrap(),
        "rect1.fill = \"#3fa34d\""
    );
    assert_eq!(
        run(&mut s, &["rect1"], mode("none")).unwrap(),
        "rect1.fill = None"
    );
    let edit = |stops: Vec<(f64, &str)>, angle| {
        set(
            "fill",
            EditValue::Gradient {
                gradient: GradientEdit {
                    angle,
                    stops: stops.into_iter().map(|(p, c)| (p, c.to_string())).collect(),
                },
            },
        )
    };
    assert_eq!(
        run(
            &mut s,
            &["rect1"],
            edit(
                vec![(0.0, "#3fa34d"), (0.4, "accent"), (1.0, "#9fd1a6")],
                90.0
            )
        )
        .unwrap(),
        "rect1.fill = gradient((0, \"#3fa34d\"), (0.4, \"accent\"), (1, \"#9fd1a6\"), angle=90)"
    );
    let before = s.document().clone();
    assert_eq!(
        command(
            &mut s,
            &["rect1"],
            edit(vec![(0.0, "red"), (1.4, "blue")], 0.0)
        )
        .unwrap_err(),
        "fill: stop 2 position must be from 0 to 1, got 1.4"
    );
    assert_eq!(*s.document(), before);
}
