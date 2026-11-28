//! When the project's code is loaded again after a save (feature 029, R-05).

mod support;

use fairyflow_core::expr::{EvalValue, Expr, Problem};
use fairyflow_core::model::{Component, Param};
use fairyflow_core::{
    CallSite, Calls, Coord, Element, ElementId, ElementKind, Key, Moment, Op, Placement, PropKey,
    Property, Ratio, Reader, SegmentId, Value, VarType,
};
use fairyflow_server::code_reload::Waiting;
use fairyflow_server::console::{CodeLoad, CodeLoaded, CommandStatus, ConsoleReply, TrustStatus};
use fairyflow_server::present_protocol::{PresentClientMessage, PresentStart};
use fairyflow_server::protocol::{ClientMessage, CodeStateName, ConsoleLineKind};
use fairyflow_server::session::Session;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use support::code::*;
use support::generators::Cells;
use support::*;

#[test]
fn a_saved_code_file_starts_exactly_one_load() {
    let (_dir, root, mut session) = loaded();
    save(&mut session, &root, "parts/a.py");
    assert_eq!(jobs(&mut session), ["record", "load"]);
    succeed(&mut session);
    assert_eq!(jobs(&mut session), [""; 0]);
}

#[test]
fn a_load_names_the_files_that_changed() {
    let (_dir, root, mut session) = loaded();
    std::fs::create_dir_all(root.join("parts")).unwrap();
    std::fs::write(root.join("parts/a.py"), "").unwrap();
    session.files_changed(&[root.join("prologue.py"), root.join("parts/a.py")]);
    session.take_outbound();
    succeed(&mut session);
    assert_eq!(
        lines(&session.take_outbound(), ConsoleLineKind::Result),
        ["Reloaded parts/a.py, prologue.py"]
    );
}

#[test]
fn other_files_start_no_load() {
    let (_dir, root, mut session) = loaded();
    std::fs::write(root.join("notes.txt"), "").unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join(".git/hook.py"), "").unwrap();
    session.files_changed(&[root.join("notes.txt"), root.join(".git/hook.py")]);
    assert_eq!(jobs(&mut session), [""; 0]);
}

#[test]
fn saves_during_a_load_cause_one_more() {
    let (_dir, root, mut session) = loaded();
    save(&mut session, &root, "prologue.py");
    jobs(&mut session);
    save(&mut session, &root, "a.py");
    save(&mut session, &root, "b.py");
    assert_eq!(jobs(&mut session), [""; 0]);
    session.take_outbound();
    succeed(&mut session);
    assert_eq!(jobs(&mut session), ["record", "load"]);
    session.take_outbound();
    succeed(&mut session);
    assert_eq!(
        lines(&session.take_outbound(), ConsoleLineKind::Result),
        ["Reloaded a.py, b.py"]
    );
    assert_eq!(jobs(&mut session), [""; 0]);
}

#[test]
fn a_load_waits_for_the_console_command() {
    let (_dir, root, mut session) = loaded();
    session.handle(ClientMessage::ConsoleRun {
        text: "loop".to_string(),
    });
    assert_eq!(jobs(&mut session), ["run"]);
    save(&mut session, &root, "prologue.py");
    assert_eq!(jobs(&mut session), [""; 0]);
    session.console_reply(ConsoleReply::Result(Box::new(command_result(
        CommandStatus::Ok,
    ))));
    assert_eq!(jobs(&mut session), ["record", "load"]);
}

/// Draws a rectangle that moves during the first second.
fn animate(session: &mut Session) {
    draw(session, 100.0, 100.0);
    let key = |at: u32, v: f64| Key {
        seg: SegmentId::new(1),
        at,
        v: Value::Number(Ratio::from_f64(v).unwrap()),
        ease: fairyflow_core::Ease::Linear,
    };
    let scene = session.current_scene().clone();
    session
        .commit_for_tests(vec![Op::SetTrack {
            scene,
            id: ElementId::new("rect", 1),
            property: Property::X,
            track: vec![key(0, 0.0), key(1000, 100.0)],
        }])
        .unwrap();
}

#[test]
fn a_load_waits_until_playback_stops() {
    let (_dir, root, mut session) = loaded();
    animate(&mut session);
    session.handle(ClientMessage::Play);
    assert!(session.is_playing());
    save(&mut session, &root, "prologue.py");
    // The save is accepted at once; only the load waits.
    assert_eq!(jobs(&mut session), ["record"]);
    assert_eq!(
        session.code_reload_waiting_for_tests(),
        Some(Waiting::Playing)
    );
    session.handle(ClientMessage::Play);
    assert!(!session.is_playing());
    assert_eq!(jobs(&mut session), ["load"]);
}

#[test]
fn a_load_waits_until_playback_ends_by_itself() {
    let (_dir, root, mut session) = loaded();
    animate(&mut session);
    session.handle(ClientMessage::Play);
    save(&mut session, &root, "prologue.py");
    jobs(&mut session);
    session.timeline_tick(std::time::Instant::now() + std::time::Duration::from_secs(60));
    assert!(!session.is_playing());
    assert_eq!(jobs(&mut session), ["load"]);
}

#[test]
fn a_load_waits_while_the_present_window_plays() {
    let (_dir, root, mut session) = loaded();
    animate(&mut session);
    session.handle(ClientMessage::Present {
        from: PresentStart::Scene,
    });
    session.present_connected();
    session.handle_present(PresentClientMessage::Next);
    assert!(session.present().is_playing());
    save(&mut session, &root, "prologue.py");
    assert_eq!(jobs(&mut session), ["record"]);
    assert_eq!(
        session.code_reload_waiting_for_tests(),
        Some(Waiting::Presenting)
    );
    session.present_tick(std::time::Instant::now() + std::time::Duration::from_secs(60));
    assert!(!session.present().is_playing());
    assert_eq!(jobs(&mut session), ["load"]);
}

fn component() -> Element {
    let mut component = Component::new("cells", Coord::from_pixels(300), Coord::from_pixels(400));
    component.params = vec![Param::constant(
        "n",
        VarType::Number,
        Value::Number(Ratio::from_f64(2.0).unwrap()),
    )];
    Element::new(
        ElementId::new("component", 1),
        Placement::at(Coord::from_pixels(100), Coord::from_pixels(100)),
        ElementKind::Component(component),
    )
    .with_name("s")
}

fn insert(session: &mut Session, element: Element) {
    let scene = session.current_scene().clone();
    session
        .commit_for_tests(vec![Op::InsertElement {
            scene,
            parent: None,
            index: 0,
            element,
        }])
        .unwrap();
}

fn heights(session: &Session) -> Vec<f64> {
    session
        .document()
        .scene(session.current_scene())
        .unwrap()
        .element(&ElementId::new("component", 1))
        .unwrap()
        .children()
        .iter()
        .map(|child| match child.kind() {
            ElementKind::Rect(rect) => rect.h().to_f64(),
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn a_load_waits_for_a_stale_check() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("prologue.py"), "").unwrap();
    let cells = Arc::new(Cells::default());
    {
        let mut session = session_at(&root);
        session.set_generators(cells.clone());
        insert(&mut session, component());
        session.flush().unwrap();
    }
    // Opened again: the first load registers the generator, which starts the check.
    let mut session = session_at(&root);
    session.set_generators(cells.clone());
    assert_eq!(jobs(&mut session), ["check"]);
    session.console_reply(ConsoleReply::Trust(TrustStatus::Trusted));
    jobs(&mut session);
    cells.edit(40);
    succeed(&mut session);
    save(&mut session, &root, "prologue.py");
    assert_eq!(jobs(&mut session), ["record"]);
    assert_eq!(
        session.code_reload_waiting_for_tests(),
        Some(Waiting::StaleCheck)
    );
    session.run_stale_checks_for_tests();
    assert_eq!(jobs(&mut session), ["load"]);
}

#[test]
fn a_reload_rebuilds_the_open_scenes_components_in_one_undo_step() {
    let (_dir, root, mut session) = loaded();
    let cells = Arc::new(Cells::default());
    session.set_generators(cells.clone());
    insert(&mut session, component());
    assert_eq!(heights(&session), [40.0, 40.0]);
    save(&mut session, &root, "prologue.py");
    jobs(&mut session);
    // What the load registers; nothing is rebuilt while the console runs it.
    cells.edit(60);
    session.handle(ClientMessage::Ping);
    session.poll_generator_changes_for_tests();
    assert_eq!(heights(&session), [40.0, 40.0]);
    succeed(&mut session);
    assert_eq!(heights(&session), [60.0, 60.0]);
    session.handle(ClientMessage::Undo);
    assert_eq!(heights(&session), [40.0, 40.0]);
    // That one step was the reload's: the next undo takes the component away.
    session.handle(ClientMessage::Undo);
    assert!(element_ids(&session).is_empty());
}

#[test]
fn a_load_waits_while_play_prepares_its_bake() {
    let (_dir, root, mut session) = loaded();
    session.set_calls(Arc::new(Wave::default()));
    animate(&mut session);
    let scene = session.current_scene().clone();
    session
        .commit_for_tests(vec![Op::SetExpression {
            scene,
            element: ElementId::new("rect", 1),
            key: PropKey::Y,
            expr: Some(Expr::parse("wave()", PropKey::Y).unwrap()),
        }])
        .unwrap();
    session.handle(ClientMessage::Play);
    assert!(!session.is_playing(), "preparing");
    save(&mut session, &root, "prologue.py");
    assert_eq!(jobs(&mut session), ["record"]);
    assert_eq!(session.code_reload_waiting_for_tests(), Some(Waiting::Bake));
    for job in session.take_bake_jobs() {
        session.bake_finished(job.run());
    }
    // Playback starts with the old code, and the load waits for it too.
    assert!(session.is_playing());
    assert_eq!(jobs(&mut session), [""; 0]);
    session.handle(ClientMessage::Play);
    assert_eq!(jobs(&mut session), ["load"]);
}

#[test]
fn closing_a_playing_present_window_lets_the_load_start() {
    let (_dir, root, mut session) = loaded();
    animate(&mut session);
    session.handle(ClientMessage::Present {
        from: PresentStart::Scene,
    });
    session.present_connected();
    session.handle_present(PresentClientMessage::Next);
    save(&mut session, &root, "prologue.py");
    jobs(&mut session);
    session.present_disconnected();
    assert_eq!(jobs(&mut session), ["load"]);
}

/// `wave()` gives the number set here.
#[derive(Default)]
struct Wave {
    value: AtomicU64,
}

impl Calls for Wave {
    fn call(
        &self,
        _: &CallSite,
        _: &str,
        _: &[EvalValue],
        _: Moment,
        _: &mut dyn Reader,
    ) -> Result<EvalValue, Problem> {
        Ok(EvalValue::Number(self.value.load(Ordering::SeqCst) as f64))
    }
    fn has(&self, _: &str) -> bool {
        true
    }
    fn generation(&self) -> u64 {
        self.value.load(Ordering::SeqCst)
    }
}

#[test]
fn a_binding_shows_the_reloaded_functions_result() {
    let (_dir, root, mut session) = loaded();
    let wave = Arc::new(Wave::default());
    wave.value.store(150, Ordering::SeqCst);
    session.set_calls(wave.clone());
    draw(&mut session, 100.0, 100.0);
    let scene = session.current_scene().clone();
    session
        .commit_for_tests(vec![Op::SetExpression {
            scene,
            element: ElementId::new("rect", 1),
            key: PropKey::Y,
            expr: Some(Expr::parse("wave()", PropKey::Y).unwrap()),
        }])
        .unwrap();
    assert_eq!(shown_y(&session), 150.0);
    save(&mut session, &root, "prologue.py");
    wave.value.store(300, Ordering::SeqCst);
    succeed(&mut session);
    assert_eq!(shown_y(&session), 300.0);
}

fn shown_y(session: &Session) -> f64 {
    session
        .resolved_for_tests()
        .get(&ElementId::new("rect", 1))
        .unwrap()
        .bounds
        .y
}

#[test]
fn a_failed_load_says_where_until_one_succeeds() {
    let (_dir, root, mut session) = loaded();
    save(&mut session, &root, "prologue.py");
    session.take_outbound();
    reply(&mut session, failure());
    let sent = session.take_outbound();
    assert_eq!(
        statuses(&sent),
        [(
            CodeStateName::Failed,
            Some("SyntaxError: invalid syntax".to_string()),
            Some(location("parts/a.py", 3))
        )]
    );
    assert!(lines(&sent, ConsoleLineKind::Result).is_empty());
    assert_eq!(lines(&sent, ConsoleLineKind::Error).len(), 1);
    // A new window hears it too.
    session.client_connected();
    assert_eq!(
        statuses(&session.take_outbound())[0].0,
        CodeStateName::Failed
    );
    save(&mut session, &root, "prologue.py");
    jobs(&mut session);
    succeed(&mut session);
    assert_eq!(
        statuses(&session.take_outbound()).last().unwrap(),
        &(CodeStateName::Loaded, None, None)
    );
}

#[test]
fn an_untrusted_project_never_reloads() {
    let (_dir, root, mut session) = project();
    jobs(&mut session);
    session.console_reply(ConsoleReply::Trust(TrustStatus::Ask {
        files: vec!["prologue.py".to_string()],
        changes: Vec::new(),
    }));
    // While the question waits, a save only refreshes it.
    save(&mut session, &root, "prologue.py");
    assert_eq!(jobs(&mut session), ["check"]);
    session.handle(ClientMessage::TrustAnswer { trust: false });
    save(&mut session, &root, "prologue.py");
    assert_eq!(jobs(&mut session), [""; 0]);
}

#[test]
fn after_reload_prologue_the_project_reloads_by_itself() {
    let (_dir, root, mut session) = project();
    jobs(&mut session);
    session.console_reply(ConsoleReply::Trust(TrustStatus::Ask {
        files: vec!["prologue.py".to_string()],
        changes: Vec::new(),
    }));
    session.handle(ClientMessage::TrustAnswer { trust: false });
    session.handle(ClientMessage::ConsoleRun {
        text: "reload_prologue()".to_string(),
    });
    jobs(&mut session);
    session.take_outbound();
    let mut result = command_result(CommandStatus::Ok);
    result.code_load = Some(CodeLoad {
        trusted: true,
        error: None,
        locations: Vec::new(),
    });
    session.console_reply(ConsoleReply::Result(Box::new(result)));
    assert_eq!(
        statuses(&session.take_outbound()),
        [(CodeStateName::Loaded, None, None)]
    );
    save(&mut session, &root, "prologue.py");
    assert_eq!(jobs(&mut session), ["record", "load"]);
}

#[test]
fn a_deleted_prologue_leaves_a_project_without_code() {
    let (_dir, root, mut session) = loaded();
    std::fs::remove_file(root.join("prologue.py")).unwrap();
    session.files_changed(&[root.join("prologue.py")]);
    assert_eq!(jobs(&mut session), ["record", "load"]);
    session.take_outbound();
    reply(
        &mut session,
        CodeLoaded {
            no_code: true,
            ..CodeLoaded::default()
        },
    );
    assert_eq!(
        statuses(&session.take_outbound()),
        [(CodeStateName::None, None, None)]
    );
}

#[test]
fn a_folder_that_appears_with_code_in_it_is_loaded_and_watched() {
    let (_dir, root, mut session) = loaded();
    let generation = session.code_folders_generation();
    std::fs::create_dir_all(root.join("parts/deep")).unwrap();
    std::fs::write(root.join("parts/deep/a.py"), "").unwrap();
    // Only the new folder is reported: its file was written before anything watched it.
    session.files_changed(&[root.join("parts")]);
    assert_eq!(jobs(&mut session), ["record", "load"]);
    assert_ne!(session.code_folders_generation(), generation);
    let real = root.canonicalize().unwrap();
    assert!(session.code_folders().contains(&real.join("parts/deep")));
    session.take_outbound();
    succeed(&mut session);
    assert_eq!(
        lines(&session.take_outbound(), ConsoleLineKind::Result),
        ["Reloaded parts/deep/a.py"]
    );
    // Removed again, with its code.
    std::fs::remove_dir_all(root.join("parts")).unwrap();
    session.files_changed(&[root.join("parts")]);
    assert_eq!(jobs(&mut session), ["record", "load"]);
    assert!(!session.code_folders().contains(&real.join("parts")));
}

#[test]
fn a_plain_save_walks_nothing() {
    let (_dir, root, mut session) = loaded();
    let generation = session.code_folders_generation();
    save(&mut session, &root, "prologue.py");
    assert_eq!(session.code_folders_generation(), generation);
}
