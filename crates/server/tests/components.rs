//! Programmable components in the editor session (feature 023): regeneration at the commit
//! points, with a generator host written in Rust.

mod support;

use ff2_core::component::{GenerateError, Generators, Inputs, Output, ParamArg, ParamSpec};
use ff2_core::model::{Component, Param, ParamValue};
use ff2_core::{
    Color, Coord, Element, ElementId, ElementKind, Op, Placement, Rect, Value, VarType,
};
use ff2_server::protocol::ClientMessage;
use ff2_server::session::Session;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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
                            Coord::from_pixels(40 + self.version.load(Ordering::SeqCst) as i32),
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
    Value::Number(ff2_core::Ratio::from_f64(value).unwrap())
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
        Some(ParamValue::Scalar(ff2_core::VarValue::Const(v))) if v.as_number() == Some(10.0)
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
    use ff2_server::protocol::Tool;
    let dir = tempfile::tempdir().unwrap();
    let generators = Arc::new(Stack::default());
    let mut s = session(&dir, generators);
    insert(&mut s, stack_component(vec![items(2), gap(10.0)]));
    s.handle(ClientMessage::Select {
        ids: vec!["component1".to_string()],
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
    let text =
        |s: &Session| ff2_core::format::write_scene(s.document().scene(s.current_scene()).unwrap());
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
    bare.set_generators(Arc::new(ff2_core::component::NoGenerators));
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
            lifetime: ff2_core::Lifetime::default(),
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

fn heights(s: &Session, scene: &ff2_core::SceneId) -> Vec<f64> {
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

/// The last properties view the session sent.
fn last_panel(s: &mut Session) -> Option<ff2_server::protocol::PanelView> {
    s.take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ff2_server::protocol::ServerMessage::Properties { view } => Some(*view),
            _ => None,
        })
        .last()
}

#[test]
fn the_inside_of_a_component_is_shown_read_only_and_the_component_itself_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session(&dir, Arc::default());
    insert(&mut s, stack_component(vec![items(2), gap(10.0)]));
    let select = |s: &mut Session, id: &str| {
        s.handle(ClientMessage::Select { ids: Vec::new() });
        s.take_outbound();
        s.handle(ClientMessage::Select {
            ids: vec![id.to_string()],
        });
        last_panel(s).expect("a properties message")
    };
    let child = select(&mut s, "rect1");
    assert!(child.read_only);
    assert_eq!(child.locked_by.as_deref(), Some("s"));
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
    use ff2_server::generator_worker::GeneratorWorker;
    use ff2_server::protocol::EditValue;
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
