//! Cost of programmable components in the editor (feature 023, R-15, T063), with a generator
//! that takes 5 ms per run, as a Python generator of 20 elements might:
//!
//! - `resize_update_ms`: one resize step of a 20-child component (a commit of its new width).
//! - `rebake_2s_ms`: keying a parameter over two seconds, which bakes 61 frames (goal: < 400).
//! - `unaffected_commit_ms`: moving an element that a bound component does not read.

use fairyflow_core::component::{GenerateError, Generators, Inputs, Output, ParamArg, ParamSpec};
use fairyflow_core::model::{Component, Param, ParamType, ParamValue};
use fairyflow_core::{
    Color, Coord, Element, ElementId, ElementKind, Op, Placement, Ratio, Rect, Value, VarValue,
};
use fairyflow_server::session::Session;
use std::sync::Arc;
use std::time::{Duration, Instant};

use std::sync::atomic::{AtomicU64, Ordering};

const CHILDREN: usize = 20;
const DELAY: Duration = Duration::from_millis(5);

struct Cells;

impl Generators for Cells {
    fn has(&self, name: &str) -> bool {
        name == "cells"
    }
    fn signature(&self, _: &str) -> Option<Vec<ParamSpec>> {
        None
    }
    fn generate(
        &self,
        _: &str,
        inputs: &Inputs,
        _: &dyn std::any::Any,
    ) -> Result<Output, GenerateError> {
        std::thread::sleep(DELAY);
        let gap = inputs
            .params
            .iter()
            .find_map(|(n, a)| match (n.as_str(), a) {
                ("gap", ParamArg::Scalar(v)) => v.as_number(),
                _ => None,
            })
            .unwrap_or(0.0);
        let h = (inputs.h - gap * (CHILDREN as f64 - 1.0)) / CHILDREN as f64;
        let children = (0..CHILDREN)
            .map(|i| {
                Element::new(
                    ElementId::new("rect", i as u64 + 1),
                    Placement::at(Coord::ZERO, Coord::from_f64(i as f64 * (h + gap)).unwrap()),
                    ElementKind::Rect(Rect::new(
                        (
                            Coord::from_f64(inputs.w).unwrap(),
                            Coord::from_f64(h.max(1.0)).unwrap(),
                        ),
                        Color::from_rgba8(150, 138, 224, 255),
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
    fn generation(&self, _: &str) -> u64 {
        1
    }
}

/// `turn`: reports `theta` = `start` + `turn`, in 5 ms, counting its runs (feature 035).
#[derive(Default)]
struct Turn {
    runs: AtomicU64,
}

impl Generators for Turn {
    fn has(&self, name: &str) -> bool {
        name == "turn"
    }
    fn signature(&self, _: &str) -> Option<Vec<ParamSpec>> {
        None
    }
    fn generate(
        &self,
        _: &str,
        inputs: &Inputs,
        _: &dyn std::any::Any,
    ) -> Result<Output, GenerateError> {
        std::thread::sleep(DELAY);
        self.runs.fetch_add(1, Ordering::SeqCst);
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
                Value::Number(Ratio::from_f64(read("start") + read("turn")).unwrap()),
            )],
        })
    }
    fn generation(&self, _: &str) -> u64 {
        1
    }
}

/// A chain of three one-second segments: the first edit re-bakes all of them segment by segment,
/// and an unchanged commit runs no generator. Returns (re-bake ms, runs by an unchanged commit).
fn chain() -> (f64, u64) {
    let dir = tempfile::tempdir().unwrap();
    let generators = Arc::new(Turn::default());
    let project =
        fairyflow_project::open_or_create(&dir.path().join("talk")).expect("project opens");
    let mut s = Session::new(project);
    s.set_generators(generators.clone());
    let scene = s.current_scene().clone();
    let first = *s.document().scene(&scene).unwrap().segments()[0].id();
    let ids = [
        first,
        fairyflow_core::SegmentId::new(2),
        fairyflow_core::SegmentId::new(3),
    ];
    s.commit_for_tests(
        (2..=3u64)
            .map(|n| Op::InsertSegment {
                scene: scene.clone(),
                index: n as usize - 1,
                segment: fairyflow_core::Segment::new(fairyflow_core::SegmentId::new(n), None),
            })
            .collect(),
    )
    .unwrap();
    s.commit_for_tests(
        ids.iter()
            .map(|id| Op::SetSegmentLength {
                scene: scene.clone(),
                id: *id,
                min_ms: Some(1000),
            })
            .collect(),
    )
    .unwrap();
    let key = |seg, v: f64| fairyflow_core::Key {
        seg,
        at: 0,
        v: number(v),
        ease: fairyflow_core::Ease::Step,
    };
    let mut start = Param::constant("start", fairyflow_core::VarType::Number, number(0.0));
    start.carry = Some(
        fairyflow_core::Expr::parse_for_variable("self.outputs.previous.theta", number(0.0))
            .unwrap(),
    );
    let mut turn = Param::constant("turn", fairyflow_core::VarType::Number, number(0.0));
    turn.value = ParamValue::Scalar(VarValue::Keys(
        ids.iter().map(|id| key(*id, 90.0)).collect(),
    ));
    let mut c = Component::new("turn", Coord::from_pixels(100), Coord::from_pixels(100));
    c.params = vec![start, turn];
    insert(
        &mut s,
        Element::new(
            ElementId::new("component", 1),
            Placement::at(Coord::ZERO, Coord::ZERO),
            ElementKind::Component(c),
        )
        .with_name("q"),
    );
    // Editing the first turn re-bakes the chain.
    let op = kind_with(&s, |c| {
        c.params[1].value = ParamValue::Scalar(VarValue::Keys(
            ids.iter()
                .enumerate()
                .map(|(i, id)| key(*id, if i == 0 { 45.0 } else { 90.0 }))
                .collect(),
        ))
    });
    let begin = Instant::now();
    s.commit_for_tests(vec![op]).expect("re-bakes the chain");
    let rebake = ms(begin.elapsed());
    // A commit elsewhere runs nothing.
    insert(&mut s, rect(90, "slider", 40));
    let before = generators.runs.load(Ordering::SeqCst);
    s.commit_for_tests(vec![Op::SetPlacement {
        scene,
        id: ElementId::new("rect", 90),
        placement: Placement::at(Coord::from_pixels(50), Coord::ZERO),
    }])
    .expect("moves");
    (rebake, generators.runs.load(Ordering::SeqCst) - before)
}

fn number(v: f64) -> Value {
    Value::Number(Ratio::from_f64(v).unwrap())
}

fn component(gap: ParamValue) -> Element {
    let mut c = Component::new("cells", Coord::from_pixels(300), Coord::from_pixels(800));
    c.params = vec![Param {
        name: "gap".into(),
        ty: ParamType::Number,
        value: gap,
        choices: Vec::new(),
        carry: None,
    }];
    Element::new(
        ElementId::new("component", 1),
        Placement::at(Coord::from_pixels(100), Coord::from_pixels(100)),
        ElementKind::Component(c),
    )
    .with_name("s")
}

fn rect(n: u64, name: &str, x: i32) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::at(Coord::from_pixels(x), Coord::ZERO),
        ElementKind::Rect(Rect::new(
            (Coord::from_pixels(10), Coord::from_pixels(10)),
            Color::from_rgba8(1, 1, 1, 255),
            None,
            Coord::ZERO,
        )),
    )
    .with_name(name)
}

fn session(dir: &tempfile::TempDir) -> Session {
    let project =
        fairyflow_project::open_or_create(&dir.path().join("talk")).expect("project opens");
    let mut s = Session::new(project);
    s.set_generators(Arc::new(Cells));
    s
}

fn insert(s: &mut Session, element: Element) {
    let scene = s.current_scene().clone();
    s.commit_for_tests(vec![Op::InsertElement {
        scene,
        parent: None,
        index: 0,
        element,
    }])
    .expect("inserts");
}

fn kind_with(s: &Session, f: impl FnOnce(&mut Component)) -> Op {
    let scene = s.current_scene().clone();
    let id = ElementId::new("component", 1);
    let ElementKind::Component(mut c) = s
        .document()
        .scene(&scene)
        .unwrap()
        .element(&id)
        .unwrap()
        .kind()
        .clone()
    else {
        unreachable!()
    };
    f(&mut c);
    Op::SetElementKind {
        scene,
        id,
        kind: ElementKind::Component(c),
    }
}

fn ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 1000.0 * 100.0).round() / 100.0
}

pub fn run() -> serde_json::Value {
    // Resize steps.
    let dir = tempfile::tempdir().unwrap();
    let mut s = session(&dir);
    insert(
        &mut s,
        component(ParamValue::Scalar(VarValue::Const(number(4.0)))),
    );
    let steps = 20;
    let start = Instant::now();
    for i in 0..steps {
        let op = kind_with(&s, |c| c.w = Coord::from_pixels(300 + 7 * (i + 1)));
        s.commit_for_tests(vec![op]).expect("resizes");
    }
    let resize = start.elapsed() / steps as u32;

    // Keying the gap over two seconds: a bake of 61 frames.
    let scene = s.current_scene().clone();
    let segment = *s.document().scene(&scene).unwrap().segments()[0].id();
    s.commit_for_tests(vec![Op::SetSegmentLength {
        scene: scene.clone(),
        id: segment,
        min_ms: Some(2000),
    }])
    .unwrap();
    let key = |at: u32, v: f64| fairyflow_core::Key {
        seg: segment,
        at,
        v: number(v),
        ease: fairyflow_core::Ease::Linear,
    };
    let op = kind_with(&s, |c| {
        c.params[0].value = ParamValue::Scalar(VarValue::Keys(vec![key(0, 0.0), key(2000, 20.0)]))
    });
    let start = Instant::now();
    s.commit_for_tests(vec![op]).expect("bakes");
    let rebake = start.elapsed();

    // A commit the bound component does not read.
    let dir = tempfile::tempdir().unwrap();
    let mut s = session(&dir);
    insert(&mut s, rect(90, "slider", 40));
    insert(&mut s, rect(91, "other", 0));
    insert(
        &mut s,
        component(ParamValue::Scalar(VarValue::Expr(
            fairyflow_core::Expr::parse_for_variable("slider.x / 10", number(4.0)).unwrap(),
        ))),
    );
    let scene = s.current_scene().clone();
    let moves = 10;
    let start = Instant::now();
    for i in 0..moves {
        s.commit_for_tests(vec![Op::SetPlacement {
            scene: scene.clone(),
            id: ElementId::new("rect", 91),
            placement: Placement::at(Coord::from_pixels(i + 1), Coord::ZERO),
        }])
        .expect("moves");
    }
    let unaffected = start.elapsed() / moves as u32;
    let (chain_rebake, chain_idle_runs) = chain();
    serde_json::json!({
        "chain_rebake_ms": chain_rebake,
        "chain_idle_generator_runs": chain_idle_runs,
        "children": CHILDREN,
        "generator_ms": DELAY.as_millis() as u64,
        "resize_update_ms": ms(resize),
        "rebake_2s_ms": ms(rebake),
        "unaffected_commit_ms": ms(unaffected),
    })
}
