//! Layout actions become console commands (research R-01, R-13), without Python.

mod support;

use ff2_core::{IdAllocator, Op};
use ff2_server::console::{CommandRequest, CommandResult, CommandStatus, ConsoleJob, ConsoleReply};
use ff2_server::protocol::{ClientMessage, LayoutAction, ServerMessage};
use ff2_server::session::Session;
use support::*;

pub fn setup() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    session.take_console_jobs();
    session.console_reply(ConsoleReply::Prologue(
        ff2_server::console::PrologueStatus::Missing,
    ));
    session.take_outbound();
    (dir, session)
}

/// The command a layout action runs, or the error sent back.
pub fn command(session: &mut Session, action: LayoutAction) -> Result<String, String> {
    session.handle(ClientMessage::LayoutAction { request: 3, action });
    let jobs = session.take_console_jobs();
    if let [ConsoleJob::Run { text, .. }] = jobs.as_slice() {
        return Ok(text.clone());
    }
    let error = session.take_outbound().into_iter().find_map(|m| match m {
        ServerMessage::PropertyError { request: 3, text } => Some(text),
        _ => None,
    });
    Err(error.expect("either a command or an error"))
}

pub fn finish(session: &mut Session, status: CommandStatus, ops: Vec<Op>, error: Option<&str>) {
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

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn an_unknown_element_is_refused_with_a_reason() {
    let (_dir, mut s) = setup();
    let error = command(
        &mut s,
        LayoutAction::Group {
            ids: ids(&["rect9"]),
        },
    )
    .unwrap_err();
    assert_eq!(error, "no element called rect9");
}

#[test]
fn a_successful_action_is_echoed_and_answered() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    draw(&mut s, 400.0, 100.0);
    s.take_outbound();
    let text = command(
        &mut s,
        LayoutAction::Group {
            ids: ids(&["rect1", "rect2"]),
        },
    )
    .unwrap();
    assert_eq!(text, "Group(rect1, rect2)");
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    let out = s.take_outbound();
    assert!(
        out.iter()
            .any(|m| matches!(m, ServerMessage::PropertyApplied { request: 3 }))
    );
    assert!(out.iter().any(|m| matches!(m,
        ServerMessage::ConsoleLine { text, .. } if text == "Group(rect1, rect2)")));
}

#[test]
fn add_item_for_shapes_runs_the_console_member() {
    let (_dir, mut s) = setup();
    support::layout::run(
        &mut s,
        "column1",
        ff2_core::Direction::Column,
        10,
        true,
        &[None, None],
    );
    let text = command(
        &mut s,
        LayoutAction::AddItem {
            group: "column1".into(),
        },
    )
    .unwrap();
    assert_eq!(text, "column1.add_item()");
}

#[test]
fn add_item_for_text_opens_a_pending_editor_in_the_column_and_commits_with_the_text() {
    let (_dir, mut s) = setup();
    s.handle(ClientMessage::ConsoleRun {
        text: "irrelevant".into(),
    });
    s.take_console_jobs();
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    // An empty column takes a text child.
    let scene = s.current_scene().clone();
    let group = ff2_core::Group::run(
        ff2_core::Direction::Column,
        ff2_core::Ratio::ZERO,
        ff2_core::Coord::from_pixels(10),
        true,
    );
    s.commit_for_tests(vec![Op::InsertElement {
        scene,
        parent: None,
        index: 0,
        element: ff2_core::Element::new(
            ff2_core::ElementId::parse("column1").unwrap(),
            ff2_core::Placement::at(ff2_core::Coord::ZERO, ff2_core::Coord::ZERO),
            ff2_core::ElementKind::Group(group),
        ),
    }])
    .unwrap();
    s.take_outbound();
    s.handle(ClientMessage::LayoutAction {
        request: 3,
        action: LayoutAction::AddItem {
            group: "column1".into(),
        },
    });
    let out = s.take_outbound();
    assert!(
        out.iter()
            .any(|m| matches!(m, ServerMessage::EditorOpened { pending: true, .. }))
    );
    assert!(
        s.take_console_jobs().is_empty(),
        "nothing runs before the editor closes"
    );
    s.handle(ClientMessage::EditorUpdate {
        source: "Point 5".into(),
    });
    s.handle(ClientMessage::EditorCommit);
    let jobs = s.take_console_jobs();
    let [ConsoleJob::Run { text, .. }] = jobs.as_slice() else {
        panic!("one console command");
    };
    assert_eq!(text, "column1.add_item(\"Point 5\")");
    // A failure shows next to the column.
    finish(
        &mut s,
        CommandStatus::Error,
        Vec::new(),
        Some("ValueError: nope"),
    );
    assert!(s.take_outbound().iter().any(|m| matches!(m,
        ServerMessage::ElementMessage { id, text, .. } if id == "column1" && text == "ValueError: nope")));
}

#[test]
fn wrap_orders_by_position_and_keeps_the_median_gap() {
    let (_dir, mut s) = setup();
    // Four 100-tall rects out of order: by top they are rect2, rect3, rect1, rect4.
    for (x, y) in [
        (100.0, 300.0),
        (100.0, 100.0),
        (100.0, 220.0),
        (100.0, 460.0),
    ] {
        draw(&mut s, x, y);
    }
    s.take_outbound();
    let text = command(
        &mut s,
        LayoutAction::Wrap {
            ids: ids(&["rect1", "rect2", "rect3", "rect4"]),
            direction: "column".into(),
        },
    )
    .unwrap();
    assert!(
        text.starts_with("Column(rect2, rect3, rect1, rect4"),
        "{text}"
    );
}

#[test]
fn wrap_in_row_orders_left_to_right() {
    let (_dir, mut s) = setup();
    draw(&mut s, 500.0, 100.0);
    draw(&mut s, 100.0, 100.0);
    draw(&mut s, 300.0, 100.0);
    s.take_outbound();
    let text = command(
        &mut s,
        LayoutAction::Wrap {
            ids: ids(&["rect1", "rect2", "rect3"]),
            direction: "row".into(),
        },
    )
    .unwrap();
    // 100 wide each, at 100, 300 and 500: gaps of 100.
    assert_eq!(text, "Row(rect2, rect3, rect1, gap=100)");
}

#[test]
fn wrap_of_touching_elements_has_no_gap_and_one_element_is_refused() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    draw(&mut s, 100.0, 200.0);
    s.take_outbound();
    let text = command(
        &mut s,
        LayoutAction::Wrap {
            ids: ids(&["rect1", "rect2"]),
            direction: "column".into(),
        },
    )
    .unwrap();
    assert_eq!(text, "Column(rect1, rect2)");
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    let error = command(
        &mut s,
        LayoutAction::Wrap {
            ids: ids(&["rect1"]),
            direction: "column".into(),
        },
    )
    .unwrap_err();
    assert_eq!(error, "Select two or more elements.");
}

#[test]
fn wrapping_a_related_element_shows_the_relation_notice() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    draw(&mut s, 100.0, 300.0);
    let scene = s.current_scene().clone();
    s.commit_for_tests(vec![Op::SetPlacement {
        scene,
        id: ff2_core::ElementId::parse("rect2").unwrap(),
        placement: ff2_core::Placement::Relative(ff2_core::Relative {
            own_anchor: ff2_core::Anchor::TopLeft,
            reference: ff2_core::Reference::Element {
                id: ff2_core::ElementId::parse("rect1").unwrap(),
                part: None,
            },
            anchor: ff2_core::Anchor::BottomLeft,
            dx: ff2_core::Coord::ZERO,
            dy: ff2_core::Coord::from_pixels(100),
            held: None,
        }),
    }])
    .unwrap();
    s.take_outbound();
    command(
        &mut s,
        LayoutAction::Wrap {
            ids: ids(&["rect1", "rect2"]),
            direction: "column".into(),
        },
    )
    .unwrap();
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    assert!(s.take_outbound().iter().any(|m| matches!(m,
        ServerMessage::Notice { text, action: Some(_), .. } if text == "relation removed")));
}

fn grid(targets: &[&str], source: &str, cols: u32, rows: u32, gap: [f64; 2]) -> LayoutAction {
    LayoutAction::Grid {
        targets: ids(targets),
        source: source.into(),
        cols,
        rows,
        gap,
        cell: None,
        at: [400.0, 300.0],
        order: "rows".into(),
        by: "position".into(),
        group: false,
    }
}

#[test]
fn grid_text_omits_defaults() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    draw(&mut s, 400.0, 100.0);
    s.take_outbound();
    let cases: Vec<(LayoutAction, &str)> = vec![
        (
            grid(&["rect1", "rect2"], "selection", 2, 1, [30.0, 30.0]),
            "grid(scene.pick(\"rect1\", \"rect2\"), 2, 1, gap=30, at=(400, 300))",
        ),
        (
            grid(&["rect1", "rect2"], "selection", 2, 1, [30.0, 20.0]),
            "grid(scene.pick(\"rect1\", \"rect2\"), 2, 1, gap=(30, 20), at=(400, 300))",
        ),
        (
            grid(&["rect1"], "copies", 3, 2, [0.0, 0.0]),
            "grid(rect1, 3, 2, at=(400, 300))",
        ),
        (
            LayoutAction::Grid {
                targets: ids(&["rect1", "rect2"]),
                source: "selection".into(),
                cols: 2,
                rows: 1,
                gap: [10.0, 10.0],
                cell: Some([200.0, 100.0]),
                at: [0.0, 0.0],
                order: "columns".into(),
                by: "id".into(),
                group: true,
            },
            "grid(scene.pick(\"rect1\", \"rect2\"), 2, 1, gap=10, at=(0, 0), cell=(200, 100), \
             order=\"columns\", by=\"id\", group=True)",
        ),
    ];
    for (action, expected) in cases {
        assert_eq!(command(&mut s, action).unwrap(), expected);
        finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    }
    let error = command(
        &mut s,
        grid(&["rect1", "rect2"], "copies", 2, 2, [0.0, 0.0]),
    )
    .unwrap_err();
    assert_eq!(error, "Copies need exactly one element.");
}

#[test]
fn a_grid_of_a_related_element_shows_the_notice_and_copies_do_not() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    draw(&mut s, 100.0, 300.0);
    let scene = s.current_scene().clone();
    s.commit_for_tests(vec![Op::SetPlacement {
        scene,
        id: ff2_core::ElementId::parse("rect2").unwrap(),
        placement: ff2_core::Placement::Relative(ff2_core::Relative {
            own_anchor: ff2_core::Anchor::TopLeft,
            reference: ff2_core::Reference::Element {
                id: ff2_core::ElementId::parse("rect1").unwrap(),
                part: None,
            },
            anchor: ff2_core::Anchor::BottomLeft,
            dx: ff2_core::Coord::ZERO,
            dy: ff2_core::Coord::from_pixels(100),
            held: None,
        }),
    }])
    .unwrap();
    s.take_outbound();
    command(
        &mut s,
        grid(&["rect1", "rect2"], "selection", 2, 1, [10.0, 10.0]),
    )
    .unwrap();
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    assert!(s.take_outbound().iter().any(|m| matches!(m,
        ServerMessage::Notice { text, .. } if text == "relation removed")));
    command(&mut s, grid(&["rect2"], "copies", 2, 1, [10.0, 10.0])).unwrap();
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    assert!(
        !s.take_outbound()
            .iter()
            .any(|m| matches!(m, ServerMessage::Notice { .. }))
    );
}

#[test]
fn stagger_text_adds_fade_and_cues_only_when_checked() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    draw(&mut s, 100.0, 300.0);
    s.take_outbound();
    let stagger = |fade, cues| LayoutAction::Stagger {
        ids: ids(&["rect1", "rect2"]),
        start: 2,
        order: "top".into(),
        fade,
        cues,
    };
    assert_eq!(
        command(&mut s, stagger(false, false)).unwrap(),
        "scene.pick(\"rect1\", \"rect2\").stagger_births(start=2, order=\"top\")"
    );
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    assert_eq!(
        command(&mut s, stagger(true, true)).unwrap(),
        "scene.pick(\"rect1\", \"rect2\").stagger_births(start=2, order=\"top\", fade=0.3, cues=True)"
    );
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    let one = LayoutAction::Stagger {
        ids: ids(&["rect1"]),
        start: 1,
        order: "top".into(),
        fade: false,
        cues: false,
    };
    assert_eq!(
        command(&mut s, one).unwrap_err(),
        "Select two or more elements."
    );
}
