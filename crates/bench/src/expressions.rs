//! Evaluation cost of plain elements, measured before feature 017 changes the evaluator (SC-005).
//!
//! `column_500` evaluates a column of 500 rects at 50 time points. `text_edit` changes one text
//! in that column and evaluates again with real font measuring. Both use only plain elements, so
//! the same scenarios give the baseline on `main` and the comparison after the change.

use fairyflow_core::eval::NullMeasurer;
use fairyflow_core::{
    Color, Coord, Direction, Element, ElementId, ElementKind, Group, Placement, Ratio, Rect, Scene,
    SceneId, Settings, Text, TextStyle, evaluate,
};
use fairyflow_raster::RenderContext;
use std::time::Instant;

use crate::slide::fixtures;

const CHILDREN: u64 = 500;
const TIME_POINTS: u32 = 50;

fn px(v: i32) -> Coord {
    Coord::from_pixels(v)
}

fn rect(n: u64) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::Auto { align: None },
        ElementKind::Rect(Rect::new(
            (px(100), px(10)),
            Color::from_rgba8(150, 138, 224, 255),
            None,
            Coord::ZERO,
        )),
    )
}

fn text(n: u64, markup: &str) -> Element {
    Element::new(
        ElementId::new("text", n),
        Placement::Auto { align: None },
        ElementKind::Text(Text::new(markup, TextStyle::default())),
    )
}

/// A column of 500 rects with one text in the middle.
fn column(markup: &str) -> Scene {
    let mut children: Vec<Element> = (1..=CHILDREN).map(rect).collect();
    children.insert(CHILDREN as usize / 2, text(1, markup));
    let group = Element::new(
        ElementId::new("group", 1),
        Placement::at(px(0), px(0)),
        ElementKind::Group(
            Group::run(
                Direction::Column,
                Ratio::from_ten_thousandths(5000),
                px(2),
                true,
            )
            .with_size(Some(px(400)), None),
        ),
    )
    .with_children(children);
    Scene::new(
        SceneId::parse("bench").unwrap(),
        "column".to_string(),
        vec![group],
    )
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

/// Median milliseconds of evaluating the scene once, over `TIME_POINTS` time points.
fn evaluate_ms<M: fairyflow_core::eval::Measurer>(
    scene: &Scene,
    settings: &Settings,
    measurer: &M,
) -> f64 {
    let times = (0..TIME_POINTS)
        .map(|i| {
            let started = Instant::now();
            let resolved = evaluate(scene, settings, 0, f64::from(i) * 0.1, measurer);
            std::hint::black_box(resolved);
            started.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    median(times)
}

/// Median milliseconds of changing the text and evaluating once, over several edits.
fn text_edit_ms(settings: &Settings, context: &RenderContext) -> f64 {
    // The first evaluation fills the font and layout caches, as in the editor.
    std::hint::black_box(evaluate(&column("Title"), settings, 0, 0.0, context));
    let times = (0..TIME_POINTS)
        .map(|i| {
            let scene = column(&format!("Title {i}"));
            let started = Instant::now();
            let resolved = evaluate(&scene, settings, 0, 0.0, context);
            std::hint::black_box(resolved);
            started.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    median(times)
}

/// 200 rects whose `y` follows one leader (`leader.y + i`): the cost of one frame of dragging
/// the leader, with real evaluation of every dependent (SC-004, budget 30 ms).
fn drag_dependents_ms() -> f64 {
    use fairyflow_core::expr::Expr;
    use fairyflow_core::{PropKey, Value};
    let leader = Element::new(
        ElementId::new("rect", 1000),
        Placement::at(px(0), px(0)),
        ElementKind::Rect(Rect::new(
            (px(40), px(20)),
            Color::from_rgba8(1, 2, 3, 255),
            None,
            Coord::ZERO,
        )),
    )
    .with_name("leader");
    let mut elements = vec![leader];
    for i in 0..200u64 {
        let key = PropKey::Y;
        let expr = Expr::parse(&format!("leader.y + {i}"), key)
            .unwrap()
            .with_fallback(Value::Number(Ratio::ZERO));
        elements.push(rect(i + 1).with_expr(key, expr));
    }
    let settings = Settings::default();
    let times = (0..TIME_POINTS)
        .map(|i| {
            let mut moved = elements.clone();
            moved[0] = moved[0]
                .clone()
                .with_placement(Placement::at(px(i as i32), px(i as i32 * 2)));
            let scene = Scene::new(SceneId::parse("drag").unwrap(), "drag".to_string(), moved);
            let started = Instant::now();
            std::hint::black_box(evaluate(&scene, &settings, 0, 0.0, &NullMeasurer));
            started.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    median(times)
}

/// A host standing in for a 0.1 ms Python function with a cache that remembers each site's last
/// argument, as the editor's newest-first cache does.
struct SlowHost {
    last: std::cell::RefCell<std::collections::HashMap<fairyflow_core::CallSite, (u64, f64)>>,
}

impl fairyflow_core::Calls for SlowHost {
    fn call(
        &self,
        site: &fairyflow_core::CallSite,
        _: &str,
        args: &[fairyflow_core::expr::EvalValue],
        _: fairyflow_core::Moment,
        _: &mut dyn fairyflow_core::Reader,
    ) -> Result<fairyflow_core::expr::EvalValue, fairyflow_core::expr::Problem> {
        let [fairyflow_core::expr::EvalValue::Number(n)] = args else {
            return Err(fairyflow_core::expr::Problem::Function("one number".into()));
        };
        if let Some((bits, result)) = self.last.borrow().get(site)
            && *bits == n.to_bits()
        {
            return Ok(fairyflow_core::expr::EvalValue::Number(*result));
        }
        let started = Instant::now();
        while started.elapsed().as_micros() < 100 {}
        let result = n * 2.0;
        self.last
            .borrow_mut()
            .insert(site.clone(), (n.to_bits(), result));
        Ok(fairyflow_core::expr::EvalValue::Number(result))
    }
    fn has(&self, _: &str) -> bool {
        true
    }
}

/// Median milliseconds to bake a 30 s scene with 20 call sites whose argument holds for 28 s and
/// moves for 2 s (plan.md: under 1 s).
fn bake_30s_ms() -> f64 {
    use fairyflow_core::{Ease, Key, PropKey, Property, SegmentId, Value};
    let key = |at: u32, v: f64| Key {
        seg: SegmentId::new(1),
        at,
        v: Value::Number(Ratio::from_f64(v).unwrap()),
        ease: Ease::Linear,
    };
    let clock = rect(1000).with_name("clock").with_track(
        Property::X,
        vec![key(0, 0.0), key(28_000, 0.0), key(30_000, 500.0)],
    );
    let mut elements: Vec<Element> = (1..=20)
        .map(|n| {
            let expr = fairyflow_core::Expr::parse(&format!("f(clock.x + {n})"), PropKey::Y)
                .unwrap()
                .with_fallback(fairyflow_core::Value::Number(Ratio::ZERO));
            rect(n)
                .with_name(format!("r{n}"))
                .with_expr(PropKey::Y, expr)
        })
        .collect();
    elements.push(clock);
    let scene = Scene::new(SceneId::parse("bake").unwrap(), "bake".into(), elements);
    let times = (0..5)
        .map(|_| {
            let host = SlowHost {
                last: Default::default(),
            };
            let started = Instant::now();
            let (baked, report) = fairyflow_core::bake::bake_scene(
                &scene,
                &Settings::default(),
                &NullMeasurer,
                &host,
                &fairyflow_core::Place::alone(&scene),
                &mut |_, _| {},
            );
            assert!(report.failures.is_empty());
            std::hint::black_box(baked);
            started.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    median(times)
}

pub fn run() -> serde_json::Value {
    let settings = Settings::default();
    let context = RenderContext::new(&[fixtures().join("fonts")], false);
    let scene = column("Title");
    serde_json::json!({
        "children": CHILDREN,
        "time_points": TIME_POINTS,
        "column_500_ms": evaluate_ms(&scene, &settings, &NullMeasurer),
        "text_edit_ms": text_edit_ms(&settings, &context),
        "drag_dependents_ms": drag_dependents_ms(),
        "bake_30s_ms": bake_30s_ms(),
    })
}
