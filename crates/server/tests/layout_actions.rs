//! Layout actions become console commands (research R-01, R-13), without Python.

mod support;

use fairyflow_core::{IdAllocator, Op};
use fairyflow_server::console::{
    CommandRequest, CommandResult, CommandStatus, ConsoleJob, ConsoleReply,
};
use fairyflow_server::protocol::{ClientMessage, LayoutAction, LayoutActionState, ServerMessage};
use fairyflow_server::session::Session;
use support::eid;
use support::*;

pub fn setup() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    session.take_console_jobs();
    session.console_reply(ConsoleReply::Trust(
        fairyflow_server::console::TrustStatus::NoCode { known: false },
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

fn ids(list: &[&str]) -> Vec<fairyflow_core::ElementId> {
    list.iter().map(|s| eid(s)).collect()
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
        fairyflow_core::Direction::Column,
        10,
        true,
        &[None, None],
    );
    let text = command(
        &mut s,
        LayoutAction::AddItem {
            group: eid("column1"),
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
    // A column whose last child is a text takes a text child.
    let scene = s.current_scene().clone();
    let group = fairyflow_core::Group::run(
        fairyflow_core::Direction::Column,
        fairyflow_core::Ratio::ZERO,
        fairyflow_core::Coord::from_pixels(10),
        true,
    );
    s.commit_for_tests(vec![
        Op::InsertElement {
            scene: scene.clone(),
            parent: None,
            index: 0,
            element: fairyflow_core::Element::new(
                fairyflow_core::ElementId::parse("column1").unwrap(),
                fairyflow_core::Placement::at(
                    fairyflow_core::Coord::ZERO,
                    fairyflow_core::Coord::ZERO,
                ),
                fairyflow_core::ElementKind::Group(group),
            ),
        },
        Op::InsertElement {
            scene,
            parent: Some(fairyflow_core::ElementId::parse("column1").unwrap()),
            index: 0,
            element: fairyflow_core::Element::new(
                fairyflow_core::ElementId::parse("text1").unwrap(),
                fairyflow_core::Placement::Auto { align: None },
                fairyflow_core::ElementKind::Text(fairyflow_core::Text::new(
                    "First",
                    fairyflow_core::TextStyle::default(),
                )),
            ),
        },
    ])
    .unwrap();
    s.take_outbound();
    s.handle(ClientMessage::LayoutAction {
        request: 3,
        action: LayoutAction::AddItem {
            group: eid("column1"),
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
fn wrap_of_touching_elements_has_no_gap_and_one_element_is_wrapped_too() {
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
    let one = command(
        &mut s,
        LayoutAction::Wrap {
            ids: ids(&["rect1"]),
            direction: "column".into(),
        },
    )
    .unwrap();
    assert_eq!(one, "Column(rect1)");
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    let none = command(
        &mut s,
        LayoutAction::Wrap {
            ids: Vec::new(),
            direction: "row".into(),
        },
    );
    assert_eq!(none.unwrap_err(), "Select one or more elements.");
}

#[test]
fn insert_run_runs_an_empty_column_or_row() {
    let (_dir, mut s) = setup();
    let column = LayoutAction::InsertRun {
        direction: "column".into(),
    };
    assert_eq!(command(&mut s, column).unwrap(), "Column()");
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    let out = s.take_outbound();
    assert!(out.iter().any(|m| matches!(m,
        ServerMessage::ConsoleLine { text, .. } if text == "Column()")));
    let row = LayoutAction::InsertRun {
        direction: "row".into(),
    };
    assert_eq!(command(&mut s, row).unwrap(), "Row()");
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    let bad = LayoutAction::InsertRun {
        direction: "grid".into(),
    };
    assert_eq!(command(&mut s, bad).unwrap_err(), "unknown direction grid");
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

#[test]
fn expand_becomes_the_console_command_on_the_selection() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    draw(&mut s, 400.0, 100.0);
    s.take_outbound();
    let text = command(
        &mut s,
        LayoutAction::Expand {
            ids: ids(&["rect1", "rect2"]),
        },
    )
    .unwrap();
    assert_eq!(text, "scene.pick(\"rect1\", \"rect2\").expand()");
    finish(&mut s, CommandStatus::Ok, Vec::new(), None);
    let none = command(&mut s, LayoutAction::Expand { ids: Vec::new() }).unwrap_err();
    assert_eq!(none, "Select one or more elements.");
}

/// What the panel says about each layout action for a selection (feature 024, FR-012).
fn enabled_for(
    session: &mut Session,
    selection: &[&str],
) -> std::collections::BTreeMap<String, bool> {
    states_for(session, selection)
        .into_iter()
        .map(|action| (action.id, action.enabled))
        .collect()
}

fn states_for(session: &mut Session, selection: &[&str]) -> Vec<LayoutActionState> {
    // An unchanged view is not sent again, so start from another selection.
    session.handle(ClientMessage::Select {
        ids: ids(&["rect2"]),
    });
    session.take_outbound();
    session.handle(ClientMessage::Select {
        ids: ids(selection),
    });
    let view = session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Properties { view } => Some(*view),
            _ => None,
        })
        .last()
        .expect("a properties message after selecting");
    view.layout_actions
}

#[test]
fn layout_actions_are_enabled_exactly_when_the_core_would_accept_the_edit() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    draw(&mut s, 400.0, 100.0);
    support::layout::run(
        &mut s,
        "column1",
        fairyflow_core::Direction::Column,
        10,
        true,
        &[None, None],
    );
    // Two top-level rectangles: every action works.
    let top = enabled_for(&mut s, &["rect1", "rect2"]);
    assert_eq!(top["group"], true);
    assert_eq!(top["expand"], true);
    // Children of a column cannot be grouped, but can be wrapped in their slot.
    let children = enabled_for(&mut s, &["code11", "code12"]);
    assert_eq!(children["group"], false);
    assert_eq!(children["wrap_column"], true);
    // The column sets its children's positions, so they cannot expand (feature 025).
    let expand = states_for(&mut s, &["code11"])
        .into_iter()
        .find(|action| action.id == "expand")
        .unwrap();
    assert!(!expand.enabled);
    assert_eq!(
        expand.reason.as_deref(),
        Some("In a row or column, use stretch across instead.")
    );
    // A mixed selection (different parents) cannot be grouped either.
    let mixed = enabled_for(&mut s, &["rect1", "code11"]);
    assert_eq!(mixed["group"], false);
    // Nothing selected: nothing to group, wrap or expand.
    let none = enabled_for(&mut s, &[]);
    assert_eq!(none["group"], false);
    assert_eq!(none["expand"], false);
    assert_eq!(none["wrap_row"], false);
}
