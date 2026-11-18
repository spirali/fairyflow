//! Dropping into rows and columns, reordering and taking children out (FR-014 to FR-018).

mod support;

use ff2_core::Direction;
use ff2_server::console::{ConsoleJob, ConsoleReply};
use ff2_server::protocol::{ClientMessage, ServerMessage, Tool};
use ff2_server::session::Session;
use support::layout::run;
use support::*;

fn project() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    session.take_console_jobs();
    session.console_reply(ConsoleReply::Prologue(
        ff2_server::console::PrologueStatus::Missing,
    ));
    (dir, session)
}

fn select(s: &mut Session, ids: &[&str]) {
    s.handle(ClientMessage::Select {
        ids: ids.iter().map(|i| i.to_string()).collect(),
    });
}

/// Drags from `from` to `to`, checking the insertion line just before release.
fn drag_to(
    s: &mut Session,
    from: (f64, f64),
    to: (f64, f64),
    constrain: bool,
) -> Option<[[f64; 2]; 2]> {
    down(s, from.0, from.1, Tool::Select, false);
    for (x, y) in [((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0), to] {
        s.handle(ClientMessage::PointerMove {
            x,
            y,
            snap: false,
            constrain,
            alt: false,
        });
    }
    s.next_render();
    let line = s.take_outbound().into_iter().find_map(|m| match m {
        ServerMessage::Geometry { overlay, seq, .. } => {
            s.handle(ClientMessage::FrameAck { seq });
            Some(overlay.and_then(|o| o.layout).and_then(|l| l.insertion))
        }
        _ => None,
    })?;
    s.handle(ClientMessage::PointerUp {
        x: to.0,
        y: to.1,
        snap: false,
        constrain,
        alt: false,
    });
    line
}

fn command(s: &mut Session) -> Option<String> {
    s.take_console_jobs().into_iter().find_map(|job| match job {
        ConsoleJob::Run { text, .. } => Some(text),
        _ => None,
    })
}

/// A column of three 100×40 children at (100, 100) with gap 20: children at y 100, 160, 220.
fn column(s: &mut Session) {
    run(
        s,
        "column1",
        Direction::Column,
        20,
        true,
        &[None, None, None],
    );
}

#[test]
fn dropping_between_children_inserts_there() {
    let (_dir, mut s) = project();
    column(&mut s);
    draw(&mut s, 600.0, 600.0);
    select(&mut s, &["rect1"]);
    // Between the first (100–140) and second (160–200) child: index 1, line at y 150.
    let line = drag_to(&mut s, (650.0, 650.0), (150.0, 145.0), false).expect("an insertion line");
    assert_eq!(line, [[100.0, 150.0], [200.0, 150.0]]);
    assert_eq!(command(&mut s).as_deref(), Some("column1.add(rect1, 1)"));
}

#[test]
fn shift_drops_on_top_without_joining() {
    let (_dir, mut s) = project();
    column(&mut s);
    draw(&mut s, 600.0, 600.0);
    select(&mut s, &["rect1"]);
    assert_eq!(drag_to(&mut s, (650.0, 650.0), (150.0, 145.0), true), None);
    assert_eq!(
        command(&mut s),
        None,
        "an ordinary move, no console command"
    );
}

#[test]
fn the_innermost_row_or_column_gets_the_drop() {
    let (_dir, mut s) = project();
    run(
        &mut s,
        "column1",
        Direction::Column,
        20,
        true,
        &[None, None],
    );
    run(&mut s, "row2", Direction::Row, 10, true, &[None, None]);
    // Put the row into the column, as its last child.
    s.handle(ClientMessage::Select {
        ids: vec!["row2".into()],
    });
    let scene = s.current_scene().clone();
    s.commit_for_tests(vec![ff2_core::Op::ReparentElement {
        scene,
        id: ff2_core::ElementId::parse("row2").unwrap(),
        parent: Some(ff2_core::ElementId::parse("column1").unwrap()),
        index: 2,
    }])
    .unwrap();
    draw(&mut s, 800.0, 700.0);
    select(&mut s, &["rect1"]);
    let resolved_row = {
        let r = s.render_context();
        let scene = s.document().scene(s.current_scene()).unwrap();
        ff2_core::evaluate(scene, s.document().settings(), 0, 0.0, &*r)
            .bounds_of(&ff2_core::ElementId::parse("row2").unwrap())
            .unwrap()
    };
    let inside_row = (resolved_row.x + 5.0, resolved_row.y + resolved_row.h / 2.0);
    drag_to(&mut s, (850.0, 750.0), inside_row, false);
    assert_eq!(command(&mut s).as_deref(), Some("row2.add(rect1, 0)"));
}

#[test]
fn a_column_cannot_be_dropped_into_itself_or_its_child() {
    let (_dir, mut s) = project();
    column(&mut s);
    select(&mut s, &["column1"]);
    assert_eq!(drag_to(&mut s, (150.0, 120.0), (150.0, 180.0), false), None);
    assert_eq!(command(&mut s), None);
}

#[test]
fn a_related_element_joining_shows_the_relation_notice() {
    let (_dir, mut s) = project();
    column(&mut s);
    draw(&mut s, 600.0, 600.0);
    draw(&mut s, 900.0, 600.0);
    // rect2 placed relative to rect1.
    let scene = s.current_scene().clone();
    let element = s
        .document()
        .scene(&scene)
        .unwrap()
        .element(&ff2_core::ElementId::parse("rect2").unwrap())
        .unwrap()
        .clone();
    let relation = ff2_core::Placement::Relative(ff2_core::Relative {
        own_anchor: ff2_core::Anchor::TopLeft,
        reference: ff2_core::Reference::Element {
            id: ff2_core::ElementId::parse("rect1").unwrap(),
            part: None,
        },
        anchor: ff2_core::Anchor::TopRight,
        dx: ff2_core::Coord::from_pixels(200),
        dy: ff2_core::Coord::ZERO,
        held: None,
    });
    let _ = element;
    s.commit_for_tests(vec![ff2_core::Op::SetPlacement {
        scene,
        id: ff2_core::ElementId::parse("rect2").unwrap(),
        placement: relation,
    }])
    .unwrap();
    select(&mut s, &["rect2"]);
    drag_to(&mut s, (950.0, 650.0), (150.0, 145.0), false);
    assert!(command(&mut s).is_some());
    finish_ok(&mut s);
    let notices: Vec<String> = s
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Notice { text, action, .. } if action.is_some() => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(notices, ["relation removed"]);
}

fn finish_ok(s: &mut Session) {
    s.console_reply(ConsoleReply::Result(Box::new(
        ff2_server::console::CommandResult {
            status: ff2_server::console::CommandStatus::Ok,
            output: String::new(),
            error: None,
            ops: Vec::new(),
            allocator: Default::default(),
            request: Default::default(),
            summary: None,
            copy_history: Vec::new(),
            selection: None,
            playhead: None,
            open_files: Vec::new(),
            created_files: Vec::new(),
            clipboard: None,
        },
    )));
}

#[test]
fn a_child_dragged_inside_reorders_and_outside_leaves() {
    let (_dir, mut s) = project();
    column(&mut s);
    select(&mut s, &["item11"]);
    // From the first child down past the third child's middle: index 2 among the others.
    drag_to(&mut s, (150.0, 120.0), (150.0, 255.0), false);
    assert_eq!(
        command(&mut s).as_deref(),
        Some("column1.move_child(item11, 2)")
    );
    finish_ok(&mut s);
    select(&mut s, &["item12"]);
    drag_to(&mut s, (150.0, 180.0), (600.0, 500.0), false);
    assert_eq!(
        command(&mut s).as_deref(),
        Some("column1.remove(item12)\nitem12.place(550, 480)")
    );
}

#[test]
fn a_child_dropped_back_in_its_place_runs_nothing() {
    let (_dir, mut s) = project();
    column(&mut s);
    select(&mut s, &["item12"]);
    drag_to(&mut s, (150.0, 180.0), (150.0, 185.0), false);
    assert_eq!(command(&mut s), None);
}
