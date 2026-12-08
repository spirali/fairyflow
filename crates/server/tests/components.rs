//! Programmable components in the editor session (feature 023): regeneration at the commit
//! points, with a generator host written in Rust.

mod support;

use fairyflow_core::component::{GenerateError, Generators, Inputs, Output, ParamArg, ParamSpec};
use fairyflow_core::model::{Component, Param, ParamValue};
use fairyflow_core::{
    Color, Coord, Element, ElementId, ElementKind, Op, Placement, Rect, Value, VarType,
};
use fairyflow_server::protocol::ClientMessage;
use fairyflow_server::session::Session;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use support::eid;
use support::*;

/// `stack`: one rect per item of `items`, `gap` apart, each as wide as the box.
#[derive(Default)]
struct Stack {
    fails: AtomicBool,
    calls: AtomicU64,
    /// Bumped to stand for the author editing the generator's code: it changes every cell.
    version: AtomicU64,
    /// How long a generation takes, in milliseconds.
    delay_ms: AtomicU64,
    /// Makes every run give another output, as a generator that reads the clock would.
    impure: AtomicBool,
}

impl Generators for Stack {
    fn has(&self, name: &str) -> bool {
        name == "stack"
    }
    fn signature(&self, _name: &str) -> Option<Vec<ParamSpec>> {
        None
    }
    fn generate(
        &self,
        name: &str,
        inputs: &Inputs,
        _env: &dyn std::any::Any,
    ) -> Result<Output, GenerateError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let delay = self.delay_ms.load(Ordering::SeqCst);
        if delay > 0 {
            std::thread::sleep(std::time::Duration::from_millis(delay));
        }
        if self.fails.load(Ordering::SeqCst) {
            return Err(GenerateError {
                generator: name.to_string(),
                message: "RuntimeError: too big".to_string(),
                file: Some("prologue.py".to_string()),
                line: Some(7),
            });
        }
        let mut gap = 0.0;
        let mut count = 0;
        for (param, arg) in &inputs.params {
            match (param.as_str(), arg) {
                ("gap", ParamArg::Scalar(value)) => gap = value.as_number().unwrap_or(0.0),
                ("items", ParamArg::List(items)) => count = items.len(),
                ("n", ParamArg::Scalar(value)) => count = value.as_number().unwrap_or(0.0) as usize,
                _ => {}
            }
        }
        let children = (0..count)
            .map(|i| {
                Element::new(
                    ElementId::new("rect", i as u64 + 1),
                    Placement::at(
                        Coord::from_pixels(0),
                        Coord::from_f64(i as f64 * (40.0 + gap)).unwrap(),
                    ),
                    ElementKind::Rect(Rect::new(
                        (
                            Coord::from_f64(inputs.w).unwrap(),
                            Coord::from_pixels(
                                40 + self.version.load(Ordering::SeqCst) as i32
                                    + if self.impure.load(Ordering::SeqCst) {
                                        self.calls.load(Ordering::SeqCst) as i32
                                    } else {
                                        0
                                    },
                            ),
                        ),
                        Color::from_rgba8(1, 2, 3, 255),
                        None,
                        Coord::ZERO,
                    )),
                )
                .with_name(format!("cell{i}"))
            })
            .collect();
        Ok(Output {
            children,
            ports: Vec::new(),
            values: Vec::new(),
        })
    }
    fn generation(&self, _name: &str) -> u64 {
        1 + self.version.load(Ordering::SeqCst)
    }
    fn changes(&self) -> u64 {
        self.version.load(Ordering::SeqCst)
    }
}

fn number(value: f64) -> Value {
    Value::Number(fairyflow_core::Ratio::from_f64(value).unwrap())
}

fn items(n: usize) -> Param {
    Param::list(
        "items",
        VarType::Str,
        (0..n).map(|i| Value::Str(format!("item{i}"))).collect(),
    )
}

fn gap(value: f64) -> Param {
    Param::constant("gap", VarType::Number, number(value))
}

fn stack_component(params: Vec<Param>) -> Element {
    let mut component = Component::new("stack", Coord::from_pixels(300), Coord::from_pixels(400));
    component.params = params;
    Element::new(
        ElementId::new("component", 1),
        Placement::at(Coord::from_pixels(100), Coord::from_pixels(100)),
        ElementKind::Component(component),
    )
    .with_name("s")
}

fn session(dir: &tempfile::TempDir, generators: Arc<Stack>) -> Session {
    let mut s = session_at(&dir.path().join("talk"));
    s.set_generators(generators);
    s
}

fn component(s: &Session) -> Element {
    s.document()
        .scene(s.current_scene())
        .unwrap()
        .element(&ElementId::new("component", 1))
        .unwrap()
        .clone()
}

fn ys(s: &Session) -> Vec<f64> {
    component(s)
        .children()
        .iter()
        .map(|c| match c.placement() {
            Placement::Absolute { y, .. } => y.to_f64(),
            other => panic!("{other:?}"),
        })
        .collect()
}

fn insert(s: &mut Session, element: Element) {
    let scene = s.current_scene().clone();
    s.commit_for_tests(vec![Op::InsertElement {
        scene,
        parent: None,
        index: 0,
        element,
    }])
    .unwrap();
}

/// Sets or adds a parameter of `component1`, as the console does: by replacing the element's
/// kind.
fn set_param(s: &Session, param: Param) -> Op {
    let id = ElementId::new("component", 1);
    let scene = s.document().scene(s.current_scene()).unwrap();
    let ElementKind::Component(mut component) = scene.element(&id).unwrap().kind().clone() else {
        panic!("component1 is a component");
    };
    match component.params.iter().position(|p| p.name == param.name) {
        Some(at) => component.params[at] = param,
        None => component.params.insert(0, param),
    }
    Op::SetElementKind {
        scene: s.current_scene().clone(),
        id,
        kind: ElementKind::Component(component),
    }
}

fn set_gap(s: &Session, value: f64) -> Vec<Op> {
    vec![set_param(s, gap(value))]
}

#[test]
fn a_new_component_is_generated_in_the_same_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session(&dir, Arc::default());
    insert(&mut s, stack_component(vec![items(3), gap(10.0)]));
    assert_eq!(ys(&s), vec![0.0, 50.0, 100.0]);
    s.handle(ClientMessage::Undo);
    assert!(
        s.document()
            .scene(s.current_scene())
            .unwrap()
            .elements()
            .is_empty()
    );
}

#[test]
fn a_parameter_edit_commits_one_undo_step_ending_with_the_new_output() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session(&dir, Arc::default());
    insert(&mut s, stack_component(vec![items(3), gap(10.0)]));
    let ops = set_gap(&s, 24.0);
    s.commit_for_tests(ops).unwrap();
    assert_eq!(ys(&s), vec![0.0, 64.0, 128.0]);
    // One undo restores the parameter and the output together.
    s.handle(ClientMessage::Undo);
    assert_eq!(ys(&s), vec![0.0, 50.0, 100.0]);
    let element = component(&s);
    let ElementKind::Component(c) = element.kind() else {
        panic!("not a component");
    };
    assert!(matches!(
        c.param("gap").map(|p| &p.value),
        Some(ParamValue::Scalar(fairyflow_core::VarValue::Const(v))) if v.as_number() == Some(10.0)
    ));
}

#[test]
fn equal_output_adds_no_op_and_moving_runs_no_generator() {
    let dir = tempfile::tempdir().unwrap();
    let generators = Arc::new(Stack::default());
    let mut s = session(&dir, generators.clone());
    insert(&mut s, stack_component(vec![items(2), gap(10.0)]));
    let made = generators.calls.load(Ordering::SeqCst);
    let ops = set_gap(&s, 10.0);
    s.commit_for_tests(ops).unwrap();
    assert_eq!(generators.calls.load(Ordering::SeqCst), made);
    let scene = s.current_scene().clone();
    s.commit_for_tests(vec![Op::SetPlacement {
        scene,
        id: ElementId::new("component", 1),
        placement: Placement::at(Coord::from_pixels(5), Coord::from_pixels(5)),
    }])
    .unwrap();
    assert_eq!(generators.calls.load(Ordering::SeqCst), made);
}

#[test]
fn a_failing_generator_refuses_the_commit_and_leaves_history_alone() {
    let dir = tempfile::tempdir().unwrap();
    let generators = Arc::new(Stack::default());
    let mut s = session(&dir, generators.clone());
    insert(&mut s, stack_component(vec![items(2), gap(10.0)]));
    let before = component(&s);
    generators.fails.store(true, Ordering::SeqCst);
    let ops = set_gap(&s, 30.0);
    let error = s.commit_for_tests(ops).unwrap_err().to_string();
    assert!(
        error.contains("regenerating `s` failed; nothing changed"),
        "{error}"
    );
    assert!(error.contains("too big"), "{error}");
    assert_eq!(component(&s), before);
    // The earlier step is still the one undo reaches.
    generators.fails.store(false, Ordering::SeqCst);
    s.handle(ClientMessage::Undo);
    assert!(
        s.document()
            .scene(s.current_scene())
            .unwrap()
            .elements()
            .is_empty()
    );
}

fn widths(s: &Session) -> Vec<f64> {
    component(s)
        .children()
        .iter()
        .map(|c| match c.kind() {
            ElementKind::Rect(r) => r.w().to_f64(),
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn a_resize_drag_regenerates_as_it_goes_and_commits_once() {
    use fairyflow_server::protocol::Tool;
    let dir = tempfile::tempdir().unwrap();
    let generators = Arc::new(Stack::default());
    let mut s = session(&dir, generators);
    insert(&mut s, stack_component(vec![items(2), gap(10.0)]));
    s.handle(ClientMessage::Select {
        ids: vec![eid("component1")],
    });
    // The bottom-right handle of the 300 x 400 box at (100, 100).
    let resolved = s.resolved_for_tests();
    let b = resolved
        .get(&ElementId::new("component", 1))
        .unwrap()
        .bounds;
    let (x, y) = (b.x + b.w, b.y + b.h);
    down(&mut s, x, y, Tool::Select, false);
    for _ in 0..2 {
        s.handle(ClientMessage::PointerMove {
            x: x + 100.0,
            y: y + 50.0,
            snap: false,
            constrain: false,
            alt: false,
        });
    }
    s.handle(ClientMessage::PointerUp {
        x: x + 100.0,
        y: y + 50.0,
        snap: false,
        constrain: false,
        alt: false,
    });
    assert_eq!(widths(&s), vec![400.0, 400.0]);
    let element = component(&s);
    let ElementKind::Component(c) = element.kind() else {
        panic!("not a component");
    };
    assert_eq!((c.w.to_f64(), c.h.to_f64()), (400.0, 450.0));
    // One undo restores the size and the children.
    s.handle(ClientMessage::Undo);
    assert_eq!(widths(&s), vec![300.0, 300.0]);
}

/// `many`: twenty cells in a column; `nudge` moves only cell7 sideways.
struct Many;

impl Generators for Many {
    fn has(&self, name: &str) -> bool {
        name == "many"
    }
    fn signature(&self, _name: &str) -> Option<Vec<ParamSpec>> {
        None
    }
    fn generate(
        &self,
        _name: &str,
        inputs: &Inputs,
        _env: &dyn std::any::Any,
    ) -> Result<Output, GenerateError> {
        let nudge = inputs
            .params
            .iter()
            .find_map(|(n, a)| match (n.as_str(), a) {
                ("nudge", ParamArg::Scalar(v)) => v.as_number(),
                _ => None,
            })
            .unwrap_or(0.0);
        let children = (0..20)
            .map(|i| {
                let x = if i == 7 { nudge } else { 0.0 };
                Element::new(
                    ElementId::new("rect", i as u64 + 1),
                    Placement::at(Coord::from_f64(x).unwrap(), Coord::from_pixels(i * 30)),
                    ElementKind::Rect(Rect::new(
                        (Coord::from_pixels(100), Coord::from_pixels(20)),
                        Color::from_rgba8(1, 2, 3, 255),
                        None,
                        Coord::ZERO,
                    )),
                )
                .with_name(format!("cell{i}"))
            })
            .collect();
        Ok(Output {
            children,
            ports: Vec::new(),
            values: Vec::new(),
        })
    }
    fn generation(&self, _name: &str) -> u64 {
        1
    }
}

#[test]
fn changing_one_cell_changes_only_its_lines_in_the_scene_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session_at(&dir.path().join("talk"));
    s.set_generators(Arc::new(Many));
    let mut component = Component::new("many", Coord::from_pixels(200), Coord::from_pixels(700));
    component.params = vec![Param::constant("nudge", VarType::Number, number(0.0))];
    insert(
        &mut s,
        Element::new(
            ElementId::new("component", 1),
            Placement::at(Coord::from_pixels(0), Coord::from_pixels(0)),
            ElementKind::Component(component),
        )
        .with_name("s"),
    );
    let text = |s: &Session| {
        fairyflow_core::format::write_scene(s.document().scene(s.current_scene()).unwrap())
    };
    let before = text(&s);
    let op = set_param(&s, Param::constant("nudge", VarType::Number, number(15.0)));
    s.commit_for_tests(vec![op]).unwrap();
    let after = text(&s);
    let (before, after): (Vec<_>, Vec<_>) = (before.lines().collect(), after.lines().collect());
    assert_eq!(before.len(), after.len());
    let changed: Vec<(&str, &str)> = before
        .iter()
        .zip(&after)
        .filter(|(a, b)| a != b)
        .map(|(a, b)| (*a, *b))
        .collect();
    // The parameter's value, and cell7's x.
    assert_eq!(changed.len(), 2, "{changed:?}");
    assert!(changed[0].0.contains("\"value\": 0"), "{changed:?}");
    assert!(changed[1].1.contains("\"x\": 15"), "{changed:?}");
}

// ----- A generator that is not there (US3) -----

#[test]
fn without_the_generator_the_slides_are_as_saved_and_only_the_box_is_locked() {
    let dir = tempfile::tempdir().unwrap();
    let with = Arc::new(Stack::default());
    let mut s = session(&dir, with);
    insert(&mut s, stack_component(vec![items(2), gap(10.0)]));
    let stored = component(&s);
    let rendered = s.resolved_for_tests();

    // The same session once its host has no generators.
    let mut bare = s;
    bare.set_generators(Arc::new(fairyflow_core::component::NoGenerators));
    assert_eq!(component(&bare), stored);
    assert_eq!(bare.resolved_for_tests().elements, rendered.elements);

    // Parameters and size are locked, with the reason.
    let ops = set_gap(&bare, 30.0);
    let error = bare.commit_for_tests(ops).unwrap_err().to_string();
    assert_eq!(
        error,
        "generator 'stack' is not registered; the parameters and size of s are locked"
    );
    let scene = bare.current_scene().clone();
    let mut resized = Component::new("stack", Coord::from_pixels(10), Coord::from_pixels(10));
    resized.params = match stored.kind() {
        ElementKind::Component(c) => c.params.clone(),
        _ => unreachable!(),
    };
    let error = bare
        .commit_for_tests(vec![Op::SetElementKind {
            scene: scene.clone(),
            id: ElementId::new("component", 1),
            kind: ElementKind::Component(resized),
        }])
        .unwrap_err()
        .to_string();
    assert!(error.contains("are locked"), "{error}");
    assert_eq!(component(&bare), stored);

    // Moving, fading and the lifetime still work.
    bare.commit_for_tests(vec![
        Op::SetPlacement {
            scene: scene.clone(),
            id: ElementId::new("component", 1),
            placement: Placement::at(Coord::from_pixels(7), Coord::from_pixels(9)),
        },
        Op::SetLifetime {
            scene: scene.clone(),
            id: ElementId::new("component", 1),
            lifetime: fairyflow_core::Lifetime::default(),
        },
    ])
    .unwrap();

    // Registering the generator again unlocks the same edit.
    bare.set_generators(Arc::new(Stack::default()));
    let ops = set_gap(&bare, 30.0);
    bare.commit_for_tests(ops).unwrap();
    assert_eq!(ys(&bare), vec![0.0, 70.0]);
}

// ----- Code changes reach the slides (US4) -----

fn heights(s: &Session, scene: &fairyflow_core::SceneId) -> Vec<f64> {
    s.document()
        .scene(scene)
        .unwrap()
        .element(&ElementId::new("component", 1))
        .unwrap()
        .children()
        .iter()
        .map(|c| match c.kind() {
            ElementKind::Rect(r) => r.h().to_f64(),
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn a_reload_updates_the_open_scene_at_once_and_other_scenes_when_opened() {
    let dir = tempfile::tempdir().unwrap();
    let generators = Arc::new(Stack::default());
    let mut s = session(&dir, generators.clone());
    let first = s.current_scene().clone();
    insert(&mut s, stack_component(vec![items(2), gap(10.0)]));
    // A second scene with its own component, and a rectangle that no generator makes.
    s.handle(ClientMessage::AddScene);
    let second = s.current_scene().clone();
    assert_ne!(first, second);
    insert(&mut s, stack_component(vec![items(1), gap(10.0)]));
    s.handle(ClientMessage::OpenScene {
        id: first.to_string(),
    });
    assert_eq!(heights(&s, &first), vec![40.0, 40.0]);

    generators.version.store(10, Ordering::SeqCst);
    s.poll_generator_changes_for_tests();
    // The open scene changed in one undo step; the other waits until it is opened.
    assert_eq!(heights(&s, &first), vec![50.0, 50.0]);
    assert_eq!(heights(&s, &second), vec![40.0]);
    s.handle(ClientMessage::Undo);
    assert_eq!(heights(&s, &first), vec![40.0, 40.0]);
    s.handle(ClientMessage::Redo);

    s.handle(ClientMessage::OpenScene {
        id: second.to_string(),
    });
    assert_eq!(heights(&s, &second), vec![50.0]);
}

#[test]
fn a_component_whose_generator_fails_keeps_its_output_and_the_others_update() {
    let dir = tempfile::tempdir().unwrap();
    let generators = Arc::new(Stack::default());
    let mut s = session(&dir, generators.clone());
    let first = s.current_scene().clone();
    insert(&mut s, stack_component(vec![items(1), gap(10.0)]));
    // A second component whose generator is `many`-like: use the same host with a broken
    // parameter by making the host fail only after the first has been regenerated.
    generators.fails.store(true, Ordering::SeqCst);
    generators.version.store(5, Ordering::SeqCst);
    s.poll_generator_changes_for_tests();
    // The only component failed, so it keeps its stored output as it was.
    assert_eq!(heights(&s, &first), vec![40.0]);
    generators.fails.store(false, Ordering::SeqCst);
    generators.version.store(6, Ordering::SeqCst);
    s.poll_generator_changes_for_tests();
    assert_eq!(heights(&s, &first), vec![46.0]);
}

/// A project saved with `stack` at code version 0, opened again in a fresh session whose host
/// has `generators`.
fn reopened(dir: &tempfile::TempDir, generators: Arc<Stack>) -> Session {
    let mut first = session(dir, Arc::default());
    insert(&mut first, stack_component(vec![items(2), gap(10.0)]));
    first.flush().unwrap();
    drop(first);
    session(dir, generators)
}

fn scene_files(dir: &tempfile::TempDir) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut files: Vec<_> = std::fs::read_dir(dir.path().join("talk/scenes"))
        .unwrap()
        .map(|e| {
            let path = e.unwrap().path();
            let bytes = std::fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect();
    files.sort();
    files
}

fn stale_of(s: &Session) -> Option<fairyflow_server::stale::StaleReason> {
    s.stale_marks()
        .get(&(s.current_scene().clone(), ElementId::new("component", 1)))
        .cloned()
}

#[test]
fn code_changed_while_closed_is_marked_and_never_applied() {
    let dir = tempfile::tempdir().unwrap();
    let generators = Arc::new(Stack::default());
    generators.version.store(5, Ordering::SeqCst);
    let mut s = reopened(&dir, generators.clone());
    let saved = scene_files(&dir);
    // Opening does not wait: nothing is marked until the check has run.
    assert_eq!(stale_of(&s), None);
    s.run_stale_checks_for_tests();
    assert_eq!(
        stale_of(&s),
        Some(fairyflow_server::stale::StaleReason::CodeChanged)
    );
    // The document and the history are as they were, and a notice offers the update.
    assert_eq!(heights(&s, &s.current_scene().clone()), vec![40.0, 40.0]);
    assert!(!s.can_undo());
    let messages = s.take_outbound();
    assert!(messages.iter().any(|m| matches!(
        m,
        fairyflow_server::protocol::ServerMessage::Notice {
            action: Some(fairyflow_server::protocol::NoticeAction::UpdateStale),
            ..
        }
    )));
    // The panel says why.
    s.handle(ClientMessage::Select {
        ids: vec![eid("component1")],
    });
    let view = last_panel(&mut s).unwrap();
    let component = view.single.unwrap().component.unwrap();
    assert_eq!(component.stale.unwrap().reason, "code_changed");

    // Keeping leaves the file byte-identical (SC-008), and the mark goes.
    s.handle(ClientMessage::KeepStale {
        id: eid("component1"),
    });
    assert_eq!(stale_of(&s), None);
    s.flush().unwrap();
    assert_eq!(scene_files(&dir), saved);
    // It is not offered again in this session.
    s.handle(ClientMessage::AddScene);
    let first = s.document().scenes()[0].id().to_string();
    s.handle(ClientMessage::OpenScene { id: first });
    s.run_stale_checks_for_tests();
    assert_eq!(stale_of(&s), None);
}

#[test]
fn updating_stale_components_is_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let generators = Arc::new(Stack::default());
    generators.version.store(5, Ordering::SeqCst);
    let mut s = reopened(&dir, generators);
    s.run_stale_checks_for_tests();
    let scene = s.current_scene().clone();
    s.update_stale_for_tests().unwrap();
    assert_eq!(heights(&s, &scene), vec![45.0, 45.0]);
    assert_eq!(stale_of(&s), None);
    s.handle(ClientMessage::Undo);
    assert_eq!(heights(&s, &scene), vec![40.0, 40.0]);
    assert!(!s.can_undo());
}

#[test]
fn unchanged_code_marks_nothing_and_a_reload_after_the_check_applies() {
    let dir = tempfile::tempdir().unwrap();
    let generators = Arc::new(Stack::default());
    let mut s = reopened(&dir, generators.clone());
    s.run_stale_checks_for_tests();
    assert_eq!(stale_of(&s), None);
    // Once compared with the code, a later change of the code is a reload (FR-018).
    generators.version.store(3, Ordering::SeqCst);
    s.poll_generator_changes_for_tests();
    let scene = s.current_scene().clone();
    assert_eq!(heights(&s, &scene), vec![43.0, 43.0]);
}

#[test]
fn a_generator_that_differs_on_every_run_is_reported_as_not_pure() {
    let dir = tempfile::tempdir().unwrap();
    let generators = Arc::new(Stack::default());
    generators.impure.store(true, Ordering::SeqCst);
    let mut s = reopened(&dir, generators);
    s.run_stale_checks_for_tests();
    assert_eq!(
        stale_of(&s),
        Some(fairyflow_server::stale::StaleReason::Impure)
    );
}

/// The last properties view the session sent.
fn last_panel(s: &mut Session) -> Option<fairyflow_server::protocol::PanelView> {
    s.take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            fairyflow_server::protocol::ServerMessage::Properties { view } => Some(*view),
            _ => None,
        })
        .next_back()
}

#[test]
fn the_inside_of_a_component_is_shown_read_only_and_the_component_itself_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session(&dir, Arc::default());
    insert(&mut s, stack_component(vec![items(2), gap(10.0)]));
    let select = |s: &mut Session, id: &str| {
        s.handle(ClientMessage::Select { ids: Vec::new() });
        s.take_outbound();
        s.handle(ClientMessage::Select { ids: vec![eid(id)] });
        last_panel(s).expect("a properties message")
    };
    let child = select(&mut s, "rect1");
    assert!(child.read_only);
    assert_eq!(child.locked_by.as_deref(), Some("s"));
    // Expand is refused up front, with the op layer's reason (feature 025).
    let expand = child.layout_actions.iter().find(|a| a.id == "expand");
    assert_eq!(
        expand.and_then(|a| a.reason.as_deref()),
        Some("the inside of component `s` changes only through its parameters")
    );
    let own = select(&mut s, "component1");
    assert!(!own.read_only);
    assert_eq!(own.locked_by, None);
}

fn shown_widths(s: &Session) -> Vec<f64> {
    let scene = s.displayed_scene_for_tests();
    let element = scene.element(&ElementId::new("component", 1)).unwrap();
    element
        .children()
        .iter()
        .map(|c| match c.kind() {
            ElementKind::Rect(r) => r.w().to_f64(),
            other => panic!("{other:?}"),
        })
        .collect()
}

/// Feature 024, FR-013: while a value is dragged the generator runs on a worker. The drag keeps
/// moving, a request still waiting is replaced by the newer one, the preview shows the last
/// output that worked, and the commit regenerates from the final value as one undo step.
#[test]
fn a_slow_generator_does_not_stall_a_panel_drag() {
    use fairyflow_server::generator_worker::GeneratorWorker;
    use fairyflow_server::protocol::EditValue;
    use std::time::{Duration, Instant};

    let dir = tempfile::tempdir().unwrap();
    let generators = Arc::new(Stack::default());
    generators.delay_ms.store(200, Ordering::SeqCst);
    let mut s = session(&dir, generators.clone());
    insert(&mut s, stack_component(vec![items(2), gap(10.0)]));
    let calls_before = generators.calls.load(Ordering::SeqCst);
    let (sender, results) = std::sync::mpsc::channel();
    let worker = GeneratorWorker::spawn(move |done| {
        let _ = sender.send(done);
    });
    s.handle(ClientMessage::PanelGestureBegin {
        target: Default::default(),
        targets: vec!["component1".to_string()],
        member: "w".to_string(),
    });
    let started = Instant::now();
    for width in [310.0, 320.0, 330.0, 340.0, 350.0] {
        s.handle(ClientMessage::PanelGestureUpdate {
            value: EditValue::Number(width),
        });
        for job in s.take_generator_jobs() {
            worker.submit(job);
        }
    }
    assert!(
        started.elapsed() < Duration::from_millis(150),
        "five updates took {:?}, so the drag waited for the generator",
        started.elapsed()
    );
    // Until the generator answers, the preview shows the output it had.
    assert_eq!(shown_widths(&s), vec![300.0, 300.0]);

    // Results arrive; the last one is for the last width.
    let deadline = Instant::now() + Duration::from_secs(5);
    while shown_widths(&s) != vec![350.0, 350.0] {
        let done = results
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("the generator answers for the last width");
        s.generated(done);
    }
    let run = generators.calls.load(Ordering::SeqCst) - calls_before;
    assert!(
        run < 5,
        "{run} generations: the waiting requests were not replaced"
    );

    // A generator that fails leaves the last good output showing.
    generators.fails.store(true, Ordering::SeqCst);
    s.handle(ClientMessage::PanelGestureUpdate {
        value: EditValue::Number(360.0),
    });
    for job in s.take_generator_jobs() {
        worker.submit(job);
    }
    let failed = results.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(failed.result.is_err());
    s.generated(failed);
    assert_eq!(shown_widths(&s), vec![350.0, 350.0]);

    // The drag ends, and a result that arrives late belongs to nothing.
    generators.fails.store(false, Ordering::SeqCst);
    s.handle(ClientMessage::PanelGestureUpdate {
        value: EditValue::Number(370.0),
    });
    for job in s.take_generator_jobs() {
        worker.submit(job);
    }
    s.handle(ClientMessage::PanelGestureCancel);
    let late = results.recv_timeout(Duration::from_secs(5)).unwrap();
    s.generated(late);
    assert_eq!(
        shown_widths(&s),
        vec![300.0, 300.0],
        "the document is as it was"
    );

    // The commit regenerates from the final value, as one undo step.
    let before = widths(&s);
    let id = ElementId::new("component", 1);
    let mut component = Component::new("stack", Coord::from_pixels(350), Coord::from_pixels(400));
    component.params = vec![items(2), gap(10.0)];
    s.commit_for_tests(vec![Op::SetElementKind {
        scene: s.current_scene().clone(),
        id,
        kind: ElementKind::Component(component),
    }])
    .unwrap();
    assert_eq!(widths(&s), vec![350.0, 350.0]);
    s.handle(ClientMessage::Undo);
    assert_eq!(widths(&s), before);
    drop(worker);
}

// ----- Parameters over time (US5) -----

fn bound_gap(text: &str) -> Param {
    Param {
        name: "gap".into(),
        ty: fairyflow_core::model::ParamType::Number,
        value: ParamValue::Scalar(fairyflow_core::VarValue::Expr(
            fairyflow_core::Expr::parse_for_variable(text, number(10.0)).unwrap(),
        )),
        choices: Vec::new(),
        carry: None,
    }
}

fn slider() -> Element {
    Element::new(
        ElementId::new("rect", 50),
        Placement::at(Coord::from_pixels(100), Coord::from_pixels(0)),
        ElementKind::Rect(Rect::new(
            (Coord::from_pixels(10), Coord::from_pixels(10)),
            Color::from_rgba8(1, 1, 1, 255),
            None,
            Coord::ZERO,
        )),
    )
    .with_name("slider")
}

fn move_slider(s: &Session, x: i32) -> Vec<Op> {
    vec![Op::SetPlacement {
        scene: s.current_scene().clone(),
        id: ElementId::new("rect", 50),
        placement: Placement::at(Coord::from_pixels(x), Coord::from_pixels(0)),
    }]
}

#[test]
fn a_parameter_bound_to_its_own_child_is_refused_as_a_cycle() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session(&dir, Arc::default());
    insert(&mut s, stack_component(vec![items(2), gap(10.0)]));
    let ops = vec![set_param(&s, bound_gap("s.cell0.h"))];
    let error = s.commit_for_tests(ops).unwrap_err().to_string();
    assert!(error.contains("cycle"), "{error}");
}

#[test]
fn moving_what_a_bound_parameter_reads_regenerates_in_the_same_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session(&dir, Arc::default());
    insert(&mut s, slider());
    insert(&mut s, stack_component(vec![items(2), gap(10.0)]));
    let ops = vec![set_param(&s, bound_gap("slider.x / 10"))];
    s.commit_for_tests(ops).unwrap();
    // gap = 100 / 10.
    assert_eq!(ys(&s), vec![0.0, 50.0]);
    let ops = move_slider(&s, 300);
    s.commit_for_tests(ops).unwrap();
    assert_eq!(ys(&s), vec![0.0, 70.0]);
    // One step: the move and the new output undo together.
    s.handle(ClientMessage::Undo);
    assert_eq!(ys(&s), vec![0.0, 50.0]);
    let slider_x = match s
        .document()
        .scene(s.current_scene())
        .unwrap()
        .element(&ElementId::new("rect", 50))
        .unwrap()
        .placement()
    {
        Placement::Absolute { x, .. } => x.to_f64(),
        other => panic!("{other:?}"),
    };
    assert_eq!(slider_x, 100.0);

    // Without the generator, the same move is refused, naming the component.
    let mut bare = s;
    bare.set_generators(Arc::new(fairyflow_core::component::NoGenerators));
    let ops = move_slider(&bare, 300);
    let error = bare.commit_for_tests(ops).unwrap_err().to_string();
    assert!(
        error.contains("s reads this element") && error.contains("'stack'"),
        "{error}"
    );
}

#[test]
fn keying_the_box_regenerates_at_each_frame_rather_than_stretching() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session(&dir, Arc::default());
    insert(&mut s, stack_component(vec![items(2), gap(10.0)]));
    // A two-second animated segment, with `w` keyed from 300 to 900.
    let scene = s.current_scene().clone();
    let segment = *s.document().scene(&scene).unwrap().segments()[0].id();
    let key = |at: u32, w: i32| fairyflow_core::Key {
        seg: segment,
        at,
        v: Value::Number(fairyflow_core::Ratio::from_f64(f64::from(w)).unwrap()),
        ease: fairyflow_core::Ease::Linear,
    };
    let ops = vec![
        Op::SetSegmentLength {
            scene: scene.clone(),
            id: segment,
            min_ms: Some(2000),
        },
        Op::SetTrack {
            scene: scene.clone(),
            id: ElementId::new("component", 1),
            property: fairyflow_core::Property::W,
            track: vec![key(0, 300), key(2000, 900)],
        },
    ];
    s.commit_for_tests(ops).unwrap();
    let ElementKind::Component(component) = component(&s).kind().clone() else {
        panic!()
    };
    let bake = component
        .bake
        .expect("keying the box makes the component animated");
    // At 1 s the box is 600 wide, and so is each bar: generated, not stretched.
    let output = bake.output_at(0, 1000.0).unwrap();
    let widths: Vec<f64> = output
        .children
        .iter()
        .map(|c| match c.kind() {
            ElementKind::Rect(r) => r.w().to_f64(),
            _ => panic!(),
        })
        .collect();
    assert_eq!(widths, vec![600.0, 600.0]);
}

#[test]
fn a_binding_to_a_part_missing_at_some_times_warns_and_is_not_broken() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session(&dir, Arc::default());
    let scene = s.current_scene().clone();
    let segment = *s.document().scene(&scene).unwrap().segments()[0].id();
    // `n` steps from 3 to 5 at 1 s.
    let key = |at: u32, n: f64, ease| fairyflow_core::Key {
        seg: segment,
        at,
        v: number(n),
        ease,
    };
    let n = Param {
        name: "n".into(),
        ty: fairyflow_core::model::ParamType::Number,
        value: ParamValue::Scalar(fairyflow_core::VarValue::Keys(vec![
            key(0, 3.0, fairyflow_core::Ease::Linear),
            key(1000, 5.0, fairyflow_core::Ease::Step),
        ])),
        choices: Vec::new(),
        carry: None,
    };
    s.commit_for_tests(vec![Op::SetSegmentLength {
        scene: scene.clone(),
        id: segment,
        min_ms: Some(2000),
    }])
    .unwrap();
    insert(&mut s, stack_component(vec![n, gap(10.0)]));
    s.take_outbound();
    let follower = slider().with_expr(
        fairyflow_core::PropKey::Y,
        fairyflow_core::Expr::parse("s.cell4.top", fairyflow_core::PropKey::Y).unwrap(),
    );
    insert(&mut s, follower);
    let warnings: Vec<String> = s
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            fairyflow_server::protocol::ServerMessage::Notice { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("s.cell4") && w.contains("missing at some times")),
        "{warnings:?}"
    );
    // Not drawn before the step, drawn after, and never reported as broken.
    let id = ElementId::new("rect", 50);
    s.handle(ClientMessage::Seek {
        segment: segment.to_string(),
        ms: 500.0,
    });
    let before = s.resolved_for_tests();
    assert!(!before.get(&id).unwrap().alive);
    s.handle(ClientMessage::Seek {
        segment: segment.to_string(),
        ms: 1500.0,
    });
    let after = s.resolved_for_tests();
    assert!(after.get(&id).unwrap().alive);
    assert!(after.diagnostics.is_empty(), "{:?}", after.diagnostics);
}

#[test]
fn a_click_on_a_child_selects_the_component_and_editing_inside_is_refused_with_a_notice() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session(&dir, Arc::default());
    insert(&mut s, stack_component(vec![items(2), gap(10.0)]));
    let before = component(&s);
    // The component is at (100, 100); cell0 covers its top 40 px.
    s.handle(ClientMessage::Select { ids: Vec::new() });
    support::drag(
        &mut s,
        (150.0, 120.0),
        (150.0, 120.0),
        fairyflow_server::protocol::Tool::Select,
    );
    assert_eq!(s.selection(), &[ElementId::new("component", 1)]);
    // Inside it (a double-click reaches a child), a drag or Delete changes nothing and says why.
    s.handle(ClientMessage::Select {
        ids: vec![eid("rect1")],
    });
    s.take_outbound();
    s.handle(ClientMessage::DeleteSelection);
    support::drag(
        &mut s,
        (150.0, 120.0),
        (190.0, 160.0),
        fairyflow_server::protocol::Tool::Select,
    );
    assert_eq!(component(&s), before);
    let said: Vec<String> = s
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            fairyflow_server::protocol::ServerMessage::Notice { text, .. } => Some(text),
            fairyflow_server::protocol::ServerMessage::Refused { reason, .. } => Some(reason),
            _ => None,
        })
        .collect();
    assert!(
        said.iter()
            .any(|t| t.contains("changes only through its parameters")),
        "{said:?}"
    );
}

// ----- Choice parameters (feature 035) -----

const AXES: [&str; 5] = ["", "x", "y", "z", "h"];

/// `stack` with a signature that declares `axis` as a choice among `allowed`.
struct Choosy {
    inner: Stack,
    allowed: std::sync::Mutex<Vec<String>>,
}

impl Choosy {
    fn new(allowed: &[&str]) -> Arc<Choosy> {
        Arc::new(Choosy {
            inner: Stack::default(),
            allowed: std::sync::Mutex::new(allowed.iter().map(|a| a.to_string()).collect()),
        })
    }
}

impl Generators for Choosy {
    fn has(&self, name: &str) -> bool {
        self.inner.has(name)
    }
    fn signature(&self, _name: &str) -> Option<Vec<ParamSpec>> {
        let mut default = axis_param(&AXES, Value::Str("x".into()));
        default.choices = self.allowed.lock().unwrap().clone();
        Some(vec![ParamSpec {
            name: "axis".into(),
            ty: default.ty,
            default,
            range: None,
        }])
    }
    fn generate(
        &self,
        name: &str,
        inputs: &Inputs,
        env: &dyn std::any::Any,
    ) -> Result<Output, GenerateError> {
        self.inner.generate(name, inputs, env)
    }
    fn generation(&self, name: &str) -> u64 {
        self.inner.generation(name)
    }
    fn changes(&self) -> u64 {
        self.inner.changes()
    }
}

fn axis_param(choices: &[&str], value: Value) -> Param {
    let mut p = Param::constant("axis", VarType::Str, value);
    p.choices = choices.iter().map(|c| c.to_string()).collect();
    p
}

fn bound_axis(text: &str) -> Param {
    let mut p = axis_param(&AXES, Value::Str("x".into()));
    p.value = ParamValue::Scalar(fairyflow_core::VarValue::Expr(
        fairyflow_core::Expr::parse_for_variable(text, Value::Str("x".into())).unwrap(),
    ));
    p
}

fn notices(s: &mut Session) -> Vec<String> {
    s.take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            fairyflow_server::protocol::ServerMessage::Notice { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn a_bound_choice_outside_the_list_keeps_the_last_valid_output_and_warns_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session_at(&dir.path().join("talk"));
    s.set_generators(Arc::new(Stack::default()));
    insert(&mut s, slider());
    insert(
        &mut s,
        stack_component(vec![
            items(2),
            gap(10.0),
            axis_param(&AXES, Value::Str("x".into())),
        ]),
    );
    s.take_outbound();
    let ops = vec![set_param(
        &s,
        bound_axis(r#"if(slider.x > 150, "diag", "x")"#),
    )];
    s.commit_for_tests(ops).unwrap();
    assert_eq!(ys(&s), vec![0.0, 50.0]);
    s.take_outbound();
    let ops = move_slider(&s, 300);
    s.commit_for_tests(ops).unwrap();
    // The output is the one of the last valid value, and one warning says why.
    assert_eq!(ys(&s), vec![0.0, 50.0]);
    let warnings: Vec<String> = notices(&mut s)
        .into_iter()
        .filter(|w| w.contains("axis") && w.contains("diag"))
        .collect();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("s"), "{warnings:?}");
}

#[test]
fn a_stored_choice_the_signature_no_longer_allows_marks_the_component_stale_and_refuses_update() {
    let dir = tempfile::tempdir().unwrap();
    let generators = Choosy::new(&AXES);
    let mut s = session_at(&dir.path().join("talk"));
    s.set_generators(generators.clone());
    insert(
        &mut s,
        stack_component(vec![
            items(2),
            gap(10.0),
            axis_param(&AXES, Value::Str("h".into())),
        ]),
    );
    // The generator drops `h`.
    *generators.allowed.lock().unwrap() = ["", "x", "y", "z"].map(String::from).to_vec();
    let component = component(&s);
    let ElementKind::Component(c) = component.kind() else {
        panic!()
    };
    assert_eq!(
        fairyflow_server::components::disallowed_choice(&*generators, c).as_deref(),
        Some("axis = 'h'")
    );
    let ops = set_gap(&s, 20.0);
    let error = s.commit_for_tests(ops).unwrap_err().to_string();
    assert!(
        error.contains("choice no longer allowed: axis = 'h'"),
        "{error}"
    );
}

// ----- Outputs (feature 035) -----

/// `stack`, and `gate`, which reports `theta` = its `angle` parameter (unless told to stop).
#[derive(Default)]
struct Duo {
    stack: Stack,
    silent: AtomicBool,
}

impl Generators for Duo {
    fn has(&self, name: &str) -> bool {
        name == "stack" || name == "gate"
    }
    fn signature(&self, _name: &str) -> Option<Vec<ParamSpec>> {
        None
    }
    fn generate(
        &self,
        name: &str,
        inputs: &Inputs,
        env: &dyn std::any::Any,
    ) -> Result<Output, GenerateError> {
        if name == "stack" {
            return self.stack.generate(name, inputs, env);
        }
        let angle = inputs
            .params
            .iter()
            .find_map(|(n, a)| match (n.as_str(), a) {
                ("angle", ParamArg::Scalar(v)) => v.as_number(),
                _ => None,
            })
            .unwrap_or(0.0);
        let values = if self.silent.load(Ordering::SeqCst) {
            Vec::new()
        } else {
            vec![fairyflow_core::OutputValue::new("theta", number(angle))]
        };
        Ok(Output {
            children: Vec::new(),
            ports: Vec::new(),
            values,
        })
    }
    fn generation(&self, _name: &str) -> u64 {
        self.stack.generation("stack")
    }
    fn changes(&self) -> u64 {
        0
    }
}

fn gate_component(angle: f64) -> Element {
    let mut component = Component::new("gate", Coord::from_pixels(100), Coord::from_pixels(100));
    component.params = vec![Param::constant("angle", VarType::Number, number(angle))];
    Element::new(
        ElementId::new("component", 2),
        Placement::at(Coord::from_pixels(500), Coord::from_pixels(100)),
        ElementKind::Component(component),
    )
    .with_name("g")
}

fn set_angle(s: &Session, angle: f64) -> Vec<Op> {
    let id = ElementId::new("component", 2);
    let scene = s.document().scene(s.current_scene()).unwrap();
    let ElementKind::Component(mut component) = scene.element(&id).unwrap().kind().clone() else {
        panic!()
    };
    component.params[0] = Param::constant("angle", VarType::Number, number(angle));
    vec![Op::SetElementKind {
        scene: s.current_scene().clone(),
        id,
        kind: ElementKind::Component(component),
    }]
}

fn duo_session(dir: &tempfile::TempDir) -> (Session, Arc<Duo>) {
    let generators = Arc::new(Duo::default());
    let mut s = session_at(&dir.path().join("talk"));
    s.set_generators(generators.clone());
    (s, generators)
}

#[test]
fn a_component_reading_anothers_output_is_regenerated_from_its_new_value() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = duo_session(&dir);
    // The reader comes first in the document, so only an ordered refresh gets it right.
    insert(&mut s, gate_component(90.0));
    insert(&mut s, stack_component(vec![items(2), gap(10.0)]));
    let ops = vec![set_param(&s, bound_gap("g.outputs.theta / 10"))];
    s.commit_for_tests(ops).unwrap();
    // gap = 90 / 10.
    assert_eq!(ys(&s), vec![0.0, 49.0]);
    // One edit to the gate changes its output and the reader in the same commit.
    let ops = set_angle(&s, 200.0);
    s.commit_for_tests(ops).unwrap();
    assert_eq!(ys(&s), vec![0.0, 60.0]);
    // And one undo restores both.
    s.handle(ClientMessage::Undo);
    assert_eq!(ys(&s), vec![0.0, 49.0]);
}

#[test]
fn a_regeneration_that_stops_reporting_a_read_output_asks_first() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, generators) = duo_session(&dir);
    insert(&mut s, gate_component(90.0));
    insert(&mut s, stack_component(vec![items(2), gap(10.0)]));
    let ops = vec![set_param(&s, bound_gap("g.outputs.theta / 10"))];
    s.commit_for_tests(ops).unwrap();
    generators.silent.store(true, Ordering::SeqCst);
    let ops = set_angle(&s, 120.0);
    let error = s.commit_for_tests(ops).unwrap_err().to_string();
    assert!(
        error.contains("would break") && error.contains("outputs.theta"),
        "{error}"
    );
}

// ----- Chaining segments (feature 035) -----

/// `turn`: reports `theta` = `start` + `turn`, counting its runs.
#[derive(Default)]
struct Turner {
    calls: AtomicU64,
}

impl Generators for Turner {
    fn has(&self, name: &str) -> bool {
        name == "turn"
    }
    fn signature(&self, _name: &str) -> Option<Vec<ParamSpec>> {
        None
    }
    fn generate(
        &self,
        _name: &str,
        inputs: &Inputs,
        _env: &dyn std::any::Any,
    ) -> Result<Output, GenerateError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let read = |name: &str| {
            inputs
                .params
                .iter()
                .find_map(|(n, a)| match a {
                    ParamArg::Scalar(v) if n == name => v.as_number(),
                    _ => None,
                })
                .unwrap_or(0.0)
        };
        Ok(Output {
            children: Vec::new(),
            ports: Vec::new(),
            values: vec![fairyflow_core::OutputValue::new(
                "theta",
                number(read("start") + read("turn")),
            )],
        })
    }
    fn generation(&self, _name: &str) -> u64 {
        1
    }
}

/// Three segments with a `turn` component whose `start` carries `theta` from the segment before
/// and whose `turn` steps through `turns`.
fn turner_session(dir: &tempfile::TempDir, turns: [f64; 3]) -> (Session, Arc<Turner>) {
    let generators = Arc::new(Turner::default());
    let mut s = session_at(&dir.path().join("talk"));
    s.set_generators(generators.clone());
    let scene = s.current_scene().clone();
    let first = *s.document().scene(&scene).unwrap().segments()[0].id();
    let mut ops = Vec::new();
    for n in 2..=3u64 {
        ops.push(Op::InsertSegment {
            scene: scene.clone(),
            index: n as usize - 1,
            segment: fairyflow_core::Segment::new(fairyflow_core::SegmentId::new(n), None),
        });
    }
    s.commit_for_tests(ops).unwrap();
    let segments = [
        first,
        fairyflow_core::SegmentId::new(2),
        fairyflow_core::SegmentId::new(3),
    ];
    let keys = |turns: [f64; 3]| {
        segments
            .iter()
            .zip(turns)
            .map(|(seg, v)| fairyflow_core::Key {
                seg: *seg,
                at: 0,
                v: number(v),
                ease: fairyflow_core::Ease::Step,
            })
            .collect::<Vec<_>>()
    };
    let mut start = Param::constant("start", VarType::Number, number(0.0));
    start.carry = Some(
        fairyflow_core::Expr::parse_for_variable("self.outputs.previous.theta", number(0.0))
            .unwrap(),
    );
    let mut turn = Param::constant("turn", VarType::Number, number(0.0));
    turn.value = ParamValue::Scalar(fairyflow_core::VarValue::Keys(keys(turns)));
    let mut component = Component::new("turn", Coord::from_pixels(100), Coord::from_pixels(100));
    component.params = vec![start, turn];
    insert(
        &mut s,
        Element::new(
            ElementId::new("component", 1),
            Placement::at(Coord::from_pixels(0), Coord::from_pixels(0)),
            ElementKind::Component(component),
        )
        .with_name("q"),
    );
    (s, generators)
}

/// `theta` at the end of each segment, from the stored bake.
fn thetas(s: &Session) -> Vec<f64> {
    let scene = s.document().scene(s.current_scene()).unwrap();
    let element = scene.element(&ElementId::new("component", 1)).unwrap();
    (0..scene.segments().len())
        .map(|segment| {
            fairyflow_core::component::materialize_output(element, segment, 0.0)
                .and_then(|o| o.values.first().and_then(|v| v.value.as_number()))
                .unwrap()
        })
        .collect()
}

#[test]
fn a_chain_runs_segment_by_segment_and_one_edit_changes_every_later_segment() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = turner_session(&dir, [90.0, 180.0, 90.0]);
    assert_eq!(thetas(&s), vec![90.0, 270.0, 360.0]);
    // Changing the first turn flows through the later segments, in the same commit.
    let scene = s.current_scene().clone();
    let id = ElementId::new("component", 1);
    let ElementKind::Component(mut component) = s
        .document()
        .scene(&scene)
        .unwrap()
        .element(&id)
        .unwrap()
        .kind()
        .clone()
    else {
        panic!()
    };
    let ParamValue::Scalar(fairyflow_core::VarValue::Keys(keys)) = &mut component.params[1].value
    else {
        panic!()
    };
    keys[0].v = number(45.0);
    s.commit_for_tests(vec![Op::SetElementKind {
        scene,
        id,
        kind: ElementKind::Component(component),
    }])
    .unwrap();
    assert_eq!(thetas(&s), vec![45.0, 225.0, 315.0]);
    // One undo restores them all.
    s.handle(ClientMessage::Undo);
    assert_eq!(thetas(&s), vec![90.0, 270.0, 360.0]);
}

#[test]
fn an_edit_elsewhere_runs_no_generator_for_the_chain() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, generators) = turner_session(&dir, [90.0, 180.0, 90.0]);
    insert(&mut s, slider());
    let before = generators.calls.load(Ordering::SeqCst);
    let ops = move_slider(&s, 300);
    s.commit_for_tests(ops).unwrap();
    assert_eq!(generators.calls.load(Ordering::SeqCst), before);
}

#[test]
fn same_moment_cycles_among_outputs_are_refused_and_earlier_segment_readings_are_not() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = duo_session(&dir);
    insert(&mut s, gate_component(90.0));
    let bound = |text: &str| {
        let mut p = Param::constant("angle", VarType::Number, number(1.0));
        p.value = ParamValue::Scalar(fairyflow_core::VarValue::Expr(
            fairyflow_core::Expr::parse_for_variable(text, number(1.0)).unwrap(),
        ));
        p
    };
    let rebind = |s: &Session, id: u64, p: Param| {
        let id = ElementId::new("component", id);
        let scene = s.document().scene(s.current_scene()).unwrap();
        let ElementKind::Component(mut c) = scene.element(&id).unwrap().kind().clone() else {
            panic!()
        };
        c.params[0] = p;
        Op::SetElementKind {
            scene: s.current_scene().clone(),
            id,
            kind: ElementKind::Component(c),
        }
    };
    // Its own output at the same moment.
    let ops = vec![rebind(&s, 2, bound("g.outputs.theta"))];
    let error = s.commit_for_tests(ops).unwrap_err().to_string();
    assert!(error.contains("cycle"), "{error}");
    // Two gates reading each other's.
    let mut second = gate_component(5.0).with_name("k");
    second = Element::new(
        ElementId::new("component", 3),
        Placement::at(Coord::from_pixels(700), Coord::from_pixels(100)),
        second.kind().clone(),
    )
    .with_name("k");
    insert(&mut s, second);
    let ops = vec![
        rebind(&s, 2, bound("k.outputs.theta")),
        rebind(&s, 3, bound("g.outputs.theta")),
    ];
    let error = s.commit_for_tests(ops).unwrap_err().to_string();
    assert!(
        error.contains("cycle") && error.contains("g") && error.contains("k"),
        "{error}"
    );
    // Each reading the other's previous segment is no cycle.
    let ops = vec![
        rebind(&s, 2, bound("k.outputs.previous.theta")),
        rebind(&s, 3, bound("g.outputs.previous.theta")),
    ];
    s.commit_for_tests(ops).unwrap();
}

#[test]
fn a_carry_from_the_end_of_a_segment_the_component_is_alive_in_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = turner_session(&dir, [90.0, 180.0, 90.0]);
    let scene = s.current_scene().clone();
    let id = ElementId::new("component", 1);
    let with_carry = |s: &Session, text: &str| {
        let ElementKind::Component(mut c) = s
            .document()
            .scene(&scene)
            .unwrap()
            .element(&id)
            .unwrap()
            .kind()
            .clone()
        else {
            panic!()
        };
        c.params[0].carry =
            Some(fairyflow_core::Expr::parse_for_variable(text, number(0.0)).unwrap());
        Op::SetElementKind {
            scene: scene.clone(),
            id,
            kind: ElementKind::Component(c),
        }
    };
    let ops = vec![with_carry(&s, "self.outputs.at_end(2).theta")];
    let error = s.commit_for_tests(ops).unwrap_err().to_string();
    assert!(
        error.contains("segment 2") && error.contains("cycle"),
        "{error}"
    );
    // Alive from segment 3 only, the same carry reads a finished segment.
    let third = fairyflow_core::SegmentId::new(3);
    let ops = vec![
        Op::SetLifetime {
            scene: scene.clone(),
            id,
            lifetime: fairyflow_core::Lifetime {
                from: Some(third),
                to: None,
            },
        },
        with_carry(&s, "self.outputs.at_end(2).theta"),
    ];
    s.commit_for_tests(ops).unwrap();
}
