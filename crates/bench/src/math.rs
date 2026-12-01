//! 30 formulas against 30 texts of the same sizes, while one of them is dragged (feature 031,
//! SC-003): a frame with formulas may take at most 10% longer.

use crate::percentile;
use fairyflow_core::eval::Measurer;
use fairyflow_core::{
    Coord, Element, ElementId, ElementKind, Math, Placement, Scene, SceneId, Settings, Text,
    TextStyle, evaluate,
};
use fairyflow_raster::{RenderContext, render};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Instant;

const COUNT: usize = 30;
const SIZE: i32 = 24;
const FRAMES: usize = 300;
const WIDTH: u32 = 1280;
/// How far a text's box may differ from its formula's, as a fraction.
const LIKE: f64 = 0.2;
const ALLOWED: f64 = 1.1;

fn px(value: i32) -> Coord {
    Coord::from_pixels(value)
}

fn style() -> TextStyle {
    TextStyle {
        font: "DejaVu Sans".to_string(),
        size: px(SIZE),
        ..TextStyle::default()
    }
}

/// The quickstart's sums.
fn formula(i: usize) -> Math {
    let (a, b) = (i + 2, i + 3);
    Math::new(
        format!("sum_(k=1)^({a}) k^2 = ({a}({b})(2 dot {a}+1))/6"),
        style(),
    )
}

/// The text whose box is closest to `w` by `h`: as many lines as reach the height, each as long
/// as reaches the width.
fn text_like(context: &RenderContext, settings: &Settings, (w, h): (f64, f64)) -> (Text, f64) {
    let measure = |lines: usize, length: usize| {
        let line: String = "sum of k squared is n(n+1)(2n+1)/6 and so on and on "
            .chars()
            .cycle()
            .take(length)
            .collect();
        let text = Text::new(vec![line; lines].join("\n"), style());
        let metrics = context.text(&text, settings);
        let off = ((metrics.w - w).abs() / w).max((metrics.h - h).abs() / h);
        (text, off)
    };
    (1..=6)
        .flat_map(|lines| (1..=80).map(move |length| (lines, length)))
        .map(|(lines, length)| measure(lines, length))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .expect("there are candidates")
}

fn scene(kinds: &[ElementKind], dragged: i32) -> Scene {
    let elements = kinds
        .iter()
        .enumerate()
        .map(|(i, kind)| {
            let (column, row) = ((i % 6) as i32, (i / 6) as i32);
            let offset = if i == 0 { dragged } else { 0 };
            let prefix = kind.id_prefix();
            Element::new(
                ElementId::new(prefix, i as u64 + 1),
                Placement::at(px(40 + column * 310 + offset), px(60 + row * 200 + offset)),
                kind.clone(),
            )
        })
        .collect();
    Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), elements)
}

/// The median and 95th percentile of drawing a frame while the first element moves.
fn drag(context: &RenderContext, settings: &Settings, kinds: &[ElementKind]) -> (f64, f64) {
    let frame = |step: usize| {
        let scene = scene(kinds, (step % 90) as i32);
        let start = Instant::now();
        let resolved = evaluate(&scene, settings, 0, 0.0, context);
        std::hint::black_box(render(context, &resolved, settings, WIDTH, None));
        start.elapsed().as_secs_f64() * 1000.0
    };
    // Everything is typeset and laid out before anything is timed.
    (0..30).for_each(|step| {
        frame(step);
    });
    let mut times: Vec<f64> = (0..FRAMES).map(frame).collect();
    times.sort_by(f64::total_cmp);
    (percentile(&times, 0.5), percentile(&times, 0.95))
}

/// Runs the benchmark. The report's `pass` says whether the formulas are within the bound.
pub fn run(fixtures: &Path) -> Value {
    let context = RenderContext::new(&[fixtures.join("fonts")], false);
    context.set_typesetter(Some(fairyflow_math::shared()));
    let settings = Settings::default();
    let mut worst: f64 = 0.0;
    let (math, text): (Vec<ElementKind>, Vec<ElementKind>) = (0..COUNT)
        .map(|i| {
            let math = formula(i);
            let size = context.math(&math, &settings);
            assert!(size.error.is_none(), "{:?}", size.error);
            let (text, off) = text_like(&context, &settings, (size.w, size.h));
            worst = worst.max(off);
            (ElementKind::Math(math), ElementKind::Text(text))
        })
        .unzip();
    // Taken in turns, so that a busy moment does not fall on one of them only.
    let rounds: Vec<_> = (0..3)
        .map(|_| {
            (
                drag(&context, &settings, &text),
                drag(&context, &settings, &math),
            )
        })
        .collect();
    let middle = |mut values: Vec<f64>| {
        values.sort_by(f64::total_cmp);
        values[values.len() / 2]
    };
    let text_p50 = middle(rounds.iter().map(|r| r.0.0).collect());
    let math_p50 = middle(rounds.iter().map(|r| r.1.0).collect());
    json!({
        "formulas": COUNT,
        "frames": FRAMES,
        "largest_box_difference": worst,
        "text_p50_ms": text_p50,
        "text_p95_ms": middle(rounds.iter().map(|r| r.0.1).collect()),
        "math_p50_ms": math_p50,
        "math_p95_ms": middle(rounds.iter().map(|r| r.1.1).collect()),
        "ratio": math_p50 / text_p50,
        "pass": worst <= LIKE && math_p50 <= ALLOWED * text_p50,
    })
}
