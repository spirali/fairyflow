//! Properties-panel changes become console commands (research R-01), without Python.

mod support;

use ff2_core::{IdAllocator, Op};
use ff2_server::console::{CommandRequest, CommandResult, CommandStatus, ConsoleJob, ConsoleReply};
use ff2_server::protocol::{Change, ClientMessage, ConsoleLineKind, EditValue, ServerMessage};
use ff2_server::session::Session;
use support::*;

fn setup() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    session.take_console_jobs();
    session.console_reply(ConsoleReply::Prologue(
        ff2_server::console::PrologueStatus::Missing,
    ));
    draw(&mut session, 100.0, 100.0);
    draw(&mut session, 500.0, 100.0);
    session.take_outbound();
    (dir, session)
}

/// The command a panel change runs, or the error sent back to the field.
fn command(session: &mut Session, targets: &[&str], change: Change) -> Result<String, String> {
    session.handle(ClientMessage::PanelEdit {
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
        copy_history: Vec::new(),
        selection: None,
        playhead: None,
        open_files: Vec::new(),
        created_files: Vec::new(),
        clipboard: None,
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
            "rect1.w = rel(1, -40)",
        ),
        (
            vec!["rect1"],
            set("w", EditValue::Text("rel(0.5)".into())),
            "rect1.w = rel(0.5)",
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
            vec!["rect1", "rect2"],
            Change::Strip {
                action: "top".into(),
                gap: None,
                keep: None,
            },
            "scene.pick(\"rect1\", \"rect2\").align(\"top\")",
        ),
        (
            vec!["rect1", "rect2"],
            Change::Strip {
                action: "distribute_h".into(),
                gap: Some(20.0),
                keep: None,
            },
            "scene.pick(\"rect1\", \"rect2\").distribute_h(20)",
        ),
        (
            vec!["rect1", "rect2"],
            Change::Strip {
                action: "center_on_slide".into(),
                gap: None,
                keep: Some(true),
            },
            "scene.pick(\"rect1\", \"rect2\").center_on_slide(keep=True)",
        ),
        (
            vec!["rect1"],
            Change::Relation {
                own: "left".into(),
                anchor: Some("bottom".into()),
                reference: Some("rect2".into()),
                offset: Some([10.0, 0.0]),
            },
            "rect1.left = rect2.bottom + (10, 0)",
        ),
        (
            vec!["rect1"],
            Change::Expression {
                own: "left".into(),
                text: "rect2.right + (40, 0)".into(),
            },
            "rect1.left = rect2.right + (40, 0)",
        ),
        (
            vec!["rect1"],
            Change::Bake { own: "left".into() },
            "rect1.place(100, 100)",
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
    let text = command(
        &mut s,
        &["rect1"],
        set("stroke_width", EditValue::Number(4.0)),
    )
    .unwrap();
    assert!(text.starts_with("rect1.stroke = (\"#"), "{text}");
    assert!(text.ends_with(", 4)"), "{text}");
}

#[test]
fn bad_requests_are_refused_without_running_anything() {
    let (_dir, mut s) = setup();
    for change in [
        set("w", EditValue::Text("wide".into())),
        set("__class__", EditValue::Number(1.0)),
        set("x", EditValue::Bool(true)),
        Change::Relation {
            own: "left".into(),
            anchor: None,
            reference: Some("rect2; import os".into()),
            offset: None,
        },
        Change::Expression {
            own: "left".into(),
            text: "a\nb".into(),
        },
        Change::Relation {
            own: "left".into(),
            anchor: None,
            reference: None,
            offset: Some([1.0, 2.0]),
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
        ServerMessage::ConsoleLine { kind: ConsoleLineKind::Echo, text } if text == "rect1.w = 300")));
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
    assert_eq!(error, ff2_server::console::BUSY);
}

fn add_text(session: &mut Session) {
    use ff2_core::{Coord, Element, ElementId, ElementKind, Placement, Text, TextStyle};
    let scene = session.current_scene().clone();
    session
        .commit_for_tests(vec![Op::InsertElement {
            scene,
            parent: None,
            index: 0,
            element: Element::new(
                ElementId::new("text", 1),
                Placement::at(Coord::from_pixels(10), Coord::from_pixels(10)),
                ElementKind::Text(Text::new("hi", TextStyle::builtin_text())),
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
fn with_font(session: &Session, font: &str) -> Op {
    use ff2_core::{ElementId, ElementKind, TextStyle};
    let id = ElementId::parse("text1").unwrap();
    let scene = session.document().scene(session.current_scene()).unwrap();
    let ElementKind::Text(text) = scene.element(&id).unwrap().kind() else {
        panic!("text1 is a text")
    };
    let style = TextStyle {
        font: font.to_string(),
        ..text.style()
    };
    Op::SetElementKind {
        scene: session.current_scene().clone(),
        id,
        kind: ElementKind::Text(ff2_core::Text::new(text.markup(), style)),
    }
}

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

#[test]
fn a_missing_font_typed_in_the_panel_is_not_a_notice() {
    let (_dir, mut s) = setup();
    add_text(&mut s);
    command(
        &mut s,
        &["text1"],
        set("font", EditValue::Text("Nonexistent Sans".into())),
    )
    .unwrap();
    let op = with_font(&s, "Nonexistent Sans");
    finish(&mut s, CommandStatus::Ok, vec![op], None);
    assert!(
        font_warnings(&mut s).is_empty(),
        "shown at the field instead (FR-016)"
    );
}

#[test]
fn a_missing_font_set_from_the_console_is_a_notice() {
    let (_dir, mut s) = setup();
    add_text(&mut s);
    let op = with_font(&s, "Nonexistent Sans");
    s.commit_for_tests(vec![op]).unwrap();
    assert_eq!(font_warnings(&mut s).len(), 1);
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
fn picking_another_reference_keeps_the_element_in_place() {
    use ff2_core::{Anchor, Coord, ElementId, Placement, Reference, Relative};
    let (_dir, mut s) = setup();
    // rect1's left on rect2's right: rect1 spans 600..700 by 100..200.
    let related = Op::SetPlacement {
        scene: s.current_scene().clone(),
        id: ElementId::new("rect", 1),
        placement: Placement::Relative(Relative {
            own_anchor: Anchor::Left,
            reference: Reference::Element {
                id: ElementId::new("rect", 2),
                part: None,
            },
            anchor: Anchor::Right,
            dx: Coord::ZERO,
            dy: Coord::ZERO,
            held: None,
        }),
    };
    s.commit_for_tests(vec![related]).unwrap();
    let relation = |reference: Option<&str>, anchor: Option<&str>| Change::Relation {
        own: "left".into(),
        anchor: anchor.map(str::to_string),
        reference: reference.map(str::to_string),
        offset: None,
    };
    // A new reference: the offset is recomputed from where rect1 is.
    assert_eq!(
        command(&mut s, &["rect1"], relation(Some("slide"), None)).unwrap(),
        "rect1.left = slide.right + (-1320, -390)"
    );
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    // The same reference again, or a new anchor on it: the offset stays.
    assert_eq!(
        command(&mut s, &["rect1"], relation(Some("rect2"), Some("bottom"))).unwrap(),
        "rect1.left = rect2.bottom"
    );
}

#[test]
fn an_aligned_element_can_be_made_relative_to_something_else() {
    use ff2_core::{Anchor, Coord, ElementId, Placement, Ratio, Reference, Relative};
    let (_dir, mut s) = setup();
    let fraction = |fx: f64, fy: f64| {
        Anchor::Fraction(Ratio::from_f64(fx).unwrap(), Ratio::from_f64(fy).unwrap())
    };
    // As `rect1.align_to(x=0.5, y=0.5)` writes it: centered on the slide.
    let scene = s.current_scene().clone();
    let aligned = |f: Anchor| Op::SetPlacement {
        scene: scene.clone(),
        id: ElementId::new("rect", 1),
        placement: Placement::Relative(Relative {
            own_anchor: f,
            reference: Reference::Slide,
            anchor: f,
            dx: Coord::ZERO,
            dy: Coord::ZERO,
            held: None,
        }),
    };
    s.commit_for_tests(vec![aligned(fraction(0.5, 0.5))])
        .unwrap();
    let pick = |own: &str| Change::Relation {
        own: own.into(),
        anchor: None,
        reference: Some("rect2".into()),
        offset: None,
    };
    // The panel shows that own point as `center` (rect1 is centered at 960, 540; rect2 at 550, 150).
    assert_eq!(
        command(&mut s, &["rect1"], pick("center")).unwrap(),
        "rect1.center = rect2.center + (410, 390)"
    );
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);

    // Any other fraction: the top left is placed instead, where it is now.
    s.commit_for_tests(vec![aligned(fraction(0.2, 0.3))])
        .unwrap();
    let text = command(&mut s, &["rect1"], pick("at(0.2, 0.3)")).unwrap();
    assert!(
        text.starts_with("rect1.top_left = rect2.at(0.2, 0.3) + ("),
        "{text}"
    );
}
