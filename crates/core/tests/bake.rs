//! Baking the results of functions per call site, and playing from a bake (feature 021, US2).

use fairyflow_core::bake::{BakedCalls, BakedScene, BakedValue, RunKind, TimePoint, bake_scene};
use fairyflow_core::eval::{NullMeasurer, evaluate_with};
use fairyflow_core::expr::{EvalValue, Expr, Problem};
use fairyflow_core::{
    CallSite, Calls, Color, Coord, Ease, Element, ElementId, ElementKind, Key, Moment, Place,
    Placement, PropKey, Property, Ratio, Reader, Rect, Scene, SceneId, Segment, SegmentId,
    Settings, Value,
};
use std::cell::{Cell, RefCell};

mod support;
use support::px;

type Rule = dyn Fn(&str, &[EvalValue], Moment, &mut dyn Reader) -> Result<EvalValue, Problem>;

/// A host made of one closure that counts its calls.
struct Host {
    rule: Box<Rule>,
    calls: Cell<usize>,
    sites: RefCell<Vec<CallSite>>,
}

impl Host {
    fn new(
        rule: impl Fn(&str, &[EvalValue], Moment, &mut dyn Reader) -> Result<EvalValue, Problem>
        + 'static,
    ) -> Host {
        Host {
            rule: Box::new(rule),
            calls: Cell::new(0),
            sites: RefCell::new(Vec::new()),
        }
    }

    /// A function of the time alone.
    fn of_time(f: impl Fn(f64) -> EvalValue + 'static) -> Host {
        Host::new(move |_, _, moment, _| Ok(f(moment.t)))
    }
}

impl Calls for Host {
    fn call(
        &self,
        site: &CallSite,
        name: &str,
        args: &[EvalValue],
        moment: Moment,
        reader: &mut dyn Reader,
    ) -> Result<EvalValue, Problem> {
        self.calls.set(self.calls.get() + 1);
        self.sites.borrow_mut().push(site.clone());
        (self.rule)(name, args, moment, reader)
    }
    fn has(&self, _: &str) -> bool {
        true
    }
}

fn number(value: f64) -> Value {
    Value::Number(Ratio::from_f64(value).unwrap())
}

fn rect(n: u64) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::at(px(0), px(0)),
        ElementKind::Rect(Rect::new(
            (px(10), px(10)),
            Color::from_rgba8(1, 2, 3, 255),
            None,
            Coord::ZERO,
        )),
    )
    .with_name(format!("r{n}"))
}

fn bound(element: Element, key: PropKey, text: &str) -> Element {
    let expr = Expr::parse(text, key).unwrap().with_fallback(number(-1.0));
    element.with_expr(key, expr)
}

fn key(segment: u64, at: u32, value: f64, ease: Ease) -> Key {
    Key {
        seg: SegmentId::new(segment),
        at,
        v: number(value),
        ease,
    }
}

/// `r1.y` is bound to `text`; `r2.x` animates `0 -> 1000` over one second, so it reads the time.
fn scene(text: &str) -> Scene {
    let clock = rect(2).with_track(
        Property::X,
        vec![
            key(1, 0, 0.0, Ease::Linear),
            key(1, 1000, 1000.0, Ease::Linear),
        ],
    );
    Scene::new(
        SceneId::parse("s").unwrap(),
        "s".to_string(),
        vec![bound(rect(1), PropKey::Y, text), clock],
    )
}

fn bake(scene: &Scene, host: &Host) -> (BakedScene, fairyflow_core::bake::BakeReport) {
    bake_scene(
        scene,
        &Settings::default(),
        &NullMeasurer,
        host,
        &Place::alone(scene),
        &mut |_, _| {},
    )
}

fn site() -> CallSite {
    CallSite {
        owner: fairyflow_core::SiteOwner::Prop(ElementId::new("rect", 1), PropKey::Y),
        ordinal: 0,
    }
}

fn runs(baked: &BakedScene) -> &[fairyflow_core::bake::Run] {
    &baked.sites[&site()].segments[0].runs
}

fn at(baked: &BakedScene, t: f64) -> Option<BakedValue> {
    baked.sites[&site()].segments[0].value_at(t)
}

fn frame(k: u32) -> f64 {
    f64::from(k) * 1000.0 / 30.0
}

fn num(value: Option<BakedValue>) -> f64 {
    match value {
        Some(BakedValue::Number(n)) => n,
        other => panic!("not a number: {other:?}"),
    }
}

#[test]
fn a_one_second_segment_is_baked_on_frames_zero_to_thirty() {
    let scene = scene("f(1)");
    let host = Host::of_time(|_| EvalValue::Number(5.0));
    let mut steps = Vec::new();
    let (_, report) = bake_scene(
        &scene,
        &Settings::default(),
        &NullMeasurer,
        &host,
        &Place::alone(&scene),
        &mut |done, total| steps.push((done, total)),
    );
    assert_eq!(host.calls.get(), 31);
    assert_eq!(report.calls, 31);
    assert_eq!(steps.first(), Some(&(1, 31)));
    assert_eq!(steps.last(), Some(&(31, 31)));
}

#[test]
fn a_constant_result_is_one_held_run_with_one_value() {
    let host = Host::of_time(|_| EvalValue::Number(5.0));
    let (baked, report) = bake(&scene("f(1)"), &host);
    assert!(report.failures.is_empty());
    let found = runs(&baked);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, RunKind::Held);
    assert_eq!(found[0].start, TimePoint::Frame(0));
    assert_eq!(found[0].values, vec![BakedValue::Number(5.0)]);
}

#[test]
fn a_linear_result_is_one_interpolated_run_with_a_value_per_frame() {
    let host = Host::of_time(|t| EvalValue::Number(t / 10.0));
    let (baked, _) = bake(&scene("f(1)"), &host);
    let found = runs(&baked);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, RunKind::Interpolated);
    assert_eq!(found[0].values.len(), 31);
    // Exact on frames, blended between them.
    assert_eq!(num(at(&baked, frame(7))), frame(7) / 10.0);
    let between = (frame(7) + frame(8)) / 2.0;
    assert!((num(at(&baked, between)) - between / 10.0).abs() < 1e-9);
}

#[test]
fn bools_and_strings_only_hold_and_change_at_the_frame_they_change() {
    let flag = Host::of_time(|t| EvalValue::Bool(t >= 500.0));
    let (baked, _) = bake(&scene("f(1)"), &flag);
    let found = runs(&baked);
    assert_eq!(found.len(), 2);
    assert!(
        found
            .iter()
            .all(|r| r.kind == RunKind::Held && r.values.len() == 1)
    );
    assert_eq!(found[1].start, TimePoint::Frame(15));
    assert_eq!(at(&baked, frame(15) - 1.0), Some(BakedValue::Bool(false)));
    assert_eq!(at(&baked, frame(15)), Some(BakedValue::Bool(true)));

    let text = Host::of_time(|t| EvalValue::Str(if t < 500.0 { "a" } else { "b" }.to_string()));
    let (baked, _) = bake(&scene("f(1)"), &text);
    assert!(runs(&baked).iter().all(|r| r.kind == RunKind::Held));
    assert_eq!(at(&baked, 600.0), Some(BakedValue::Str("b".to_string())));
}

#[test]
fn a_single_frame_spike_is_exact_at_that_frame_and_not_in_its_neighbours() {
    let host = Host::of_time(|t| {
        EvalValue::Number(if (t - frame(3)).abs() < 1e-9 {
            9.0
        } else {
            5.0
        })
    });
    let (baked, _) = bake(&scene("f(1)"), &host);
    assert_eq!(num(at(&baked, frame(2))), 5.0);
    assert_eq!(num(at(&baked, frame(3))), 9.0);
    assert_eq!(num(at(&baked, frame(4))), 5.0);
    assert_eq!(num(at(&baked, frame(10))), 5.0);
    assert_eq!(num(at(&baked, frame(30))), 5.0);
}

/// `r2.x` jumps from 0 to 900 at 515 ms (a step key).
fn stepped(text: &str) -> Scene {
    let clock = rect(2).with_track(
        Property::X,
        vec![
            key(1, 0, 0.0, Ease::Linear),
            key(1, 515, 900.0, Ease::Step),
            key(1, 1000, 900.0, Ease::Linear),
        ],
    );
    Scene::new(
        SceneId::parse("s").unwrap(),
        "s".to_string(),
        vec![bound(rect(1), PropKey::Y, text), clock],
    )
}

#[test]
fn a_step_key_starts_a_run_at_its_exact_time_with_no_ramp() {
    let host = Host::new(|_, args, _, _| match args {
        [EvalValue::Number(n)] => Ok(EvalValue::Number(*n + 1.0)),
        _ => Err(Problem::Function("one number".into())),
    });
    let (baked, report) = bake(&stepped("f(r2.x)"), &host);
    assert!(report.failures.is_empty());
    let found = runs(&baked);
    assert!(
        found.iter().any(|r| r.start == TimePoint::Ms(515)),
        "{found:?}"
    );
    assert_eq!(num(at(&baked, 514.0)), 1.0);
    assert_eq!(num(at(&baked, 515.0)), 901.0);
    assert_eq!(num(at(&baked, 600.0)), 901.0);
    // 515 ms and the frames around it are all evaluated.
    assert_eq!(host.calls.get(), 32);
}

#[test]
fn a_call_in_a_branch_not_taken_is_absent() {
    let host = Host::of_time(|_| EvalValue::Number(5.0));
    let (baked, _) = bake(&scene("if(r2.x < 500, f(1), 0)"), &host);
    let found = runs(&baked);
    assert_eq!(found.last().unwrap().kind, RunKind::Absent);
    assert_eq!(found.last().unwrap().start, TimePoint::Frame(15));
    assert_eq!(num(at(&baked, frame(14))), 5.0);
    assert_eq!(at(&baked, frame(15)), None);
    // And BakedCalls says so.
    let calls = BakedCalls { baked: &baked };
    let scene = scene("if(r2.x < 500, f(1), 0)");
    let resolved = evaluate_with(
        &scene,
        &Settings::default(),
        0,
        700.0,
        &NullMeasurer,
        &calls,
        &Place::alone(&scene),
        false,
    );
    assert!(
        resolved.diagnostics.is_empty(),
        "{:?}",
        resolved.diagnostics
    );
}

#[test]
fn failures_are_all_collected_and_baking_continues() {
    let host = Host::new(|_, _, moment, _| {
        if (100.0..=200.0).contains(&moment.t) {
            Err(Problem::Function("boom".into()))
        } else {
            Ok(EvalValue::Number(5.0))
        }
    });
    let (baked, report) = bake(&scene("f(1)"), &host);
    assert_eq!(report.failures.len(), 1);
    let failure = &report.failures[0];
    assert_eq!(failure.segment, 0);
    assert_eq!(failure.ms, frame(3));
    assert_eq!(failure.element_path, "r1");
    assert_eq!(failure.property, "y");
    assert_eq!(failure.problem, Problem::Function("boom".into()));
    // The rest was baked, with the failed frames absent.
    assert_eq!(num(at(&baked, frame(1))), 5.0);
    assert_eq!(at(&baked, frame(4)), None);
    assert_eq!(num(at(&baked, frame(8))), 5.0);
}

#[test]
fn baking_twice_gives_the_same_scene_and_the_same_bytes() {
    // `libm`, as the expression language does, so the bits do not depend on the C library.
    let make = || Host::of_time(|t| EvalValue::Number(libm::sin(t / 100.0)));
    let scene = scene("f(1) + g(2)");
    let (a, _) = bake(&scene, &make());
    let (b, _) = bake(&scene, &make());
    assert_eq!(a, b);
    assert_eq!(
        serde_json::to_string(&a).unwrap(),
        serde_json::to_string(&b).unwrap()
    );
    let back: BakedScene = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
    assert_eq!(back, a);
}

#[test]
fn a_scene_without_calls_bakes_nothing_and_calls_nothing() {
    let host = Host::of_time(|_| EvalValue::Number(5.0));
    let (baked, report) = bake(&scene("sin(r2.x)"), &host);
    assert!(baked.sites.is_empty());
    assert_eq!(report.calls, 0);
    assert_eq!(host.calls.get(), 0);
}

// ----- Parity (SC-001) -----

/// A scene with two call sites: one nested in arithmetic, one passed an element.
fn two_sites() -> Scene {
    let clock = rect(2).with_track(
        Property::X,
        vec![
            key(1, 0, 0.0, Ease::Linear),
            key(1, 1000, 300.0, Ease::EaseInOut),
        ],
    );
    Scene::new(
        SceneId::parse("s").unwrap(),
        "s".to_string(),
        vec![
            bound(rect(1), PropKey::Y, "wave(r2.x) * 2 + 10"),
            bound(rect(3), PropKey::X, "size_of(r2) + 1"),
            clock,
        ],
    )
}

fn parity_host() -> Host {
    Host::new(|name, args, _, reader| match (name, args) {
        // Monotone, as the claim is about a function that changes smoothly between frames.
        ("wave", [EvalValue::Number(n)]) => Ok(EvalValue::Number(n * 0.5 + 3.0)),
        ("size_of", [EvalValue::Element(index)]) => reader.member(*index, "x", &[]),
        _ => Err(Problem::Function("unexpected call".into())),
    })
}

fn y_of(scene: &Scene, calls: &dyn Calls, t: f64) -> (f64, f64) {
    let resolved = evaluate_with(
        scene,
        &Settings::default(),
        0,
        t,
        &NullMeasurer,
        calls,
        &Place::alone(scene),
        false,
    );
    assert!(
        resolved.diagnostics.is_empty(),
        "{:?}",
        resolved.diagnostics
    );
    let y = resolved.get(&ElementId::new("rect", 1)).unwrap().local.y;
    let x = resolved.get(&ElementId::new("rect", 3)).unwrap().local.x;
    (y, x)
}

#[test]
fn baked_values_equal_live_values_on_every_frame_and_stay_close_between() {
    let scene = two_sites();
    let live = parity_host();
    let (baked, report) = bake(&scene, &live);
    assert!(report.failures.is_empty());
    let host = BakedCalls { baked: &baked };
    for k in 0..=30 {
        let t = frame(k);
        assert_eq!(y_of(&scene, &host, t), y_of(&scene, &live, t), "frame {k}");
    }
    // Between frames the baked value is within the change between the neighbouring frames.
    for k in 0..30 {
        let (a, b) = (
            y_of(&scene, &live, frame(k)),
            y_of(&scene, &live, frame(k + 1)),
        );
        let change = ((b.0 - a.0).abs(), (b.1 - a.1).abs());
        let t = frame(k) + 11.0;
        let (y, x) = y_of(&scene, &host, t);
        let (ly, lx) = y_of(&scene, &live, t);
        assert!((y - ly).abs() <= change.0 + 0.01, "frame {k}: {y} vs {ly}");
        assert!((x - lx).abs() <= change.1 + 0.01, "frame {k}: {x} vs {lx}");
    }
}

#[test]
fn a_second_segment_is_baked_on_its_own_grid() {
    let clock = rect(2).with_track(
        Property::X,
        vec![
            key(1, 1000, 100.0, Ease::Linear),
            key(2, 500, 200.0, Ease::Linear),
        ],
    );
    let scene = Scene::new(
        SceneId::parse("s").unwrap(),
        "s".to_string(),
        vec![bound(rect(1), PropKey::Y, "f(1)"), clock],
    )
    .with_segments(vec![
        Segment::new(SegmentId::new(1), Some("a".into())),
        Segment::new(SegmentId::new(2), None),
    ]);
    let host = Host::of_time(EvalValue::Number);
    let (baked, _) = bake(&scene, &host);
    let second = &baked.sites[&site()].segments[1];
    assert_eq!(num(second.value_at(250.0)), 250.0);
    assert_eq!(host.calls.get(), 31 + 16);
}

// ----- Skipping calls (US3) -----

/// Remembers the last argument it was called with, as the newest-first cache does.
struct Remembering {
    last: RefCell<Option<(f64, f64)>>,
    underlying: Cell<usize>,
}

impl Calls for Remembering {
    fn call(
        &self,
        _: &CallSite,
        _: &str,
        args: &[EvalValue],
        _: Moment,
        _: &mut dyn Reader,
    ) -> Result<EvalValue, Problem> {
        let [EvalValue::Number(n)] = args else {
            return Err(Problem::Function("one number".into()));
        };
        if let Some((arg, result)) = *self.last.borrow()
            && arg.to_bits() == n.to_bits()
        {
            return Ok(EvalValue::Number(result));
        }
        self.underlying.set(self.underlying.get() + 1);
        *self.last.borrow_mut() = Some((*n, n * 2.0));
        Ok(EvalValue::Number(n * 2.0))
    }
    fn has(&self, _: &str) -> bool {
        true
    }
}

#[test]
fn an_argument_that_holds_for_five_seconds_and_then_moves_costs_one_plus_thirty_calls() {
    let clock = rect(2).with_track(
        Property::X,
        vec![
            key(1, 0, 0.0, Ease::Linear),
            key(1, 5000, 0.0, Ease::Linear),
            key(1, 6000, 300.0, Ease::Linear),
        ],
    );
    let scene = Scene::new(
        SceneId::parse("s").unwrap(),
        "s".to_string(),
        vec![bound(rect(1), PropKey::Y, "f(r2.x)"), clock],
    );
    let host = Remembering {
        last: RefCell::new(None),
        underlying: Cell::new(0),
    };
    let (_, report) = bake_scene(
        &scene,
        &Settings::default(),
        &NullMeasurer,
        &host,
        &Place::alone(&scene),
        &mut |_, _| {},
    );
    assert!(report.failures.is_empty());
    assert_eq!(host.underlying.get(), 1 + 30);
}

#[test]
fn a_bound_dash_offset_plays_from_the_bake() {
    // A package has no Python: the offset's calls come from the bake (feature 027).
    let dashed = fairyflow_core::Stroke {
        dash: vec![px(4), px(4)],
        ..fairyflow_core::Stroke::solid(Color::from_rgba8(0, 0, 0, 255), px(2))
    };
    let kind = rect(1).kind().with_stroke(Some(dashed)).unwrap();
    let element = Element::new(ElementId::new("rect", 1), Placement::at(px(0), px(0)), kind)
        .with_expr(
            PropKey::DashOffset,
            Expr::parse("f(1)", PropKey::DashOffset)
                .unwrap()
                .with_fallback(number(-1.0)),
        );
    let clock = rect(2).with_track(
        Property::X,
        vec![
            key(1, 0, 0.0, Ease::Linear),
            key(1, 1000, 1000.0, Ease::Linear),
        ],
    );
    let scene = Scene::new(
        SceneId::parse("s").unwrap(),
        "s".to_string(),
        vec![element, clock],
    );
    let (baked, report) = bake(&scene, &Host::of_time(|t| EvalValue::Number(t / 10.0)));
    assert!(report.failures.is_empty());
    let resolved = evaluate_with(
        &scene,
        &Settings::default(),
        0,
        500.0,
        &NullMeasurer,
        &BakedCalls { baked: &baked },
        &Place::alone(&scene),
        false,
    );
    let stroke = resolved.elements[0].kind.stroke().unwrap();
    assert!((stroke.dash_offset - 50.0).abs() < 0.1, "{stroke:?}");
}
