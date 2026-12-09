//! Zoom in the editor (feature 036): the group's Zoom section and its panel commands.

mod support;

use fairyflow_core::expr::Expr;
use fairyflow_core::track::{Key, Property, Value};
use fairyflow_core::{
    Coord, Ease, Element, ElementId, ElementKind, Group, IdAllocator, Op, Placement, PropKey,
    Ratio, SegmentId,
};
use fairyflow_server::console::{
    CommandRequest, CommandResult, CommandStatus, ConsoleJob, ConsoleReply,
};
use fairyflow_server::protocol::{
    Change, ClientMessage, EditValue, PanelTab, PanelView, RowValue, ServerMessage,
};
use fairyflow_server::session::Session;
use support::*;

fn px(v: i32) -> Coord {
    Coord::from_pixels(v)
}

fn setup() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    session.take_console_jobs();
    session.console_reply(ConsoleReply::Trust(
        fairyflow_server::console::TrustStatus::NoCode { known: false },
    ));
    (dir, session)
}

/// Inserts `group1`, a 400×200 group, built from `group` and changed by `with`.
fn add_group(session: &mut Session, group: Group, with: impl FnOnce(Element) -> Element) {
    let scene = session.current_scene().clone();
    let element = Element::new(
        ElementId::new("group", 1),
        Placement::at(px(100), px(100)),
        ElementKind::Group(group.with_size(Some(px(400)), Some(px(200)))),
    );
    session
        .commit_for_tests(vec![Op::InsertElement {
            scene,
            parent: None,
            index: 0,
            element: with(element),
        }])
        .unwrap();
}

fn view_of(session: &mut Session) -> PanelView {
    session.handle(ClientMessage::Select { ids: Vec::new() });
    session.take_outbound();
    session.handle(ClientMessage::Select {
        ids: vec![eid("group1")],
    });
    session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Properties { view } => Some(*view),
            _ => None,
        })
        .next_back()
        .expect("a properties message")
}

fn summary(session: &mut Session) -> (String, bool) {
    let view = view_of(session);
    let summary = view
        .single
        .unwrap()
        .zoom_summary
        .expect("a group has a zoom summary");
    (summary.text, summary.open_by_default)
}

#[test]
fn a_group_has_zoom_rows_in_its_layout_tab() {
    let (_dir, mut s) = setup();
    add_group(&mut s, Group::default(), |e| e);
    let view = view_of(&mut s);
    let rows: Vec<_> = view
        .single
        .unwrap()
        .rows
        .into_iter()
        .filter(|r| r.section == "zoom")
        .collect();
    let members: Vec<_> = rows.iter().map(|r| r.member.as_str()).collect();
    assert_eq!(members, ["zoom", "focus", "zoom_clip"]);
    assert!(rows.iter().all(|r| r.tab == PanelTab::Layout));
    assert_eq!(rows[0].value, RowValue::Number { value: 1.0 });
    // The unset focus shows the box centre.
    assert_eq!(
        rows[1].value,
        RowValue::Pair {
            value: [200.0, 100.0]
        }
    );
    assert_eq!(rows[2].label, "Clip to box");
    assert!(rows[0].keyable || rows[0].bindable);
}

#[test]
fn the_summary_says_how_the_zoom_is_set_and_whether_it_starts_open() {
    let (_dir, mut s) = setup();
    add_group(&mut s, Group::default(), |e| e);
    assert_eq!(summary(&mut s), ("Zoom · 1×".to_string(), false));

    let (_dir, mut s) = setup();
    add_group(
        &mut s,
        Group::default().with_zoom(Ratio::from_f64(2.75).unwrap()),
        |e| e,
    );
    assert_eq!(summary(&mut s), ("Zoom · 2.8×".to_string(), true));

    let (_dir, mut s) = setup();
    let keys = |e: Element| {
        let key = |at, z| Key {
            seg: SegmentId::new(1),
            at,
            v: Value::Number(Ratio::from_f64(z).unwrap()),
            ease: Ease::Linear,
        };
        e.with_track(Property::Zoom, vec![key(0, 1.0), key(1000, 3.0)])
    };
    add_group(&mut s, Group::default(), keys);
    assert_eq!(summary(&mut s), ("Zoom · 1× (keyed)".to_string(), true));

    let (_dir, mut s) = setup();
    let bound = |e: Element| {
        let expr = Expr::parse("2", PropKey::Zoom)
            .unwrap()
            .with_fallback(Value::Number(Ratio::ONE));
        e.with_expr(PropKey::Zoom, expr)
    };
    add_group(&mut s, Group::default(), bound);
    assert_eq!(summary(&mut s), ("Zoom · 2× (bound)".to_string(), true));

    let (_dir, mut s) = setup();
    add_group(&mut s, Group::default().with_zoom_clip(false), |e| e);
    assert_eq!(summary(&mut s), ("Zoom · 1×".to_string(), true));
}

/// The console command a panel change runs.
fn command(session: &mut Session, member: &str, value: EditValue) -> String {
    session.handle(ClientMessage::PanelEdit {
        target: Default::default(),
        request: 7,
        targets: vec!["group1".to_string()],
        change: Change::Set {
            member: member.to_string(),
            value,
        },
    });
    let text = match session.take_console_jobs().as_slice() {
        [ConsoleJob::Run { text, .. }] => text.clone(),
        other => {
            let errors: Vec<_> = session
                .take_outbound()
                .into_iter()
                .filter_map(|m| match m {
                    ServerMessage::PropertyError { text, .. } => Some(text),
                    _ => None,
                })
                .collect();
            panic!("expected one command, got {} jobs: {errors:?}", other.len())
        }
    };
    // Let the next change run: the panel runs one command at a time.
    session.console_reply(ConsoleReply::Result(Box::new(CommandResult {
        status: CommandStatus::Ok,
        output: String::new(),
        error: None,
        ops: Vec::new(),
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
    text
}

#[test]
fn zoom_edits_become_console_commands() {
    let (_dir, mut s) = setup();
    add_group(&mut s, Group::default(), |e| e);
    view_of(&mut s);
    assert_eq!(
        command(&mut s, "zoom", EditValue::Number(2.0)),
        "group1.zoom = 2"
    );
    assert_eq!(
        command(&mut s, "focus", EditValue::Pair([310.0, 140.0])),
        "group1.focus = (310, 140)"
    );
    assert_eq!(
        command(&mut s, "focus", EditValue::Null(None)),
        "group1.focus = None"
    );
    assert_eq!(
        command(&mut s, "zoom_clip", EditValue::Bool(false)),
        "group1.zoom_clip = False"
    );
}
