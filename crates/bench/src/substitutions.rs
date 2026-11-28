//! Text that shows expression values: 300 texts with `{expression}` substitutions reading one
//! animated rect, evaluated with real font measuring and prepared for drawing at 100 moments.
//! It times the evaluation and the drawing preparation separately, without rasterizing.

use crate::percentile;
use crate::slide::fixtures;
use fairyflow_core::{
    Color, Coord, Ease, Element, ElementId, ElementKind, Key, Placement, Property, Ratio, Rect,
    Scene, SceneId, SegmentId, Settings, Text, TextStyle, Value, evaluate,
};
use fairyflow_raster::{RenderContext, display_scene};
use serde_json::{Value as Json, json};
use std::time::Instant;

const TEXTS: u64 = 300;
const MOMENTS: u32 = 100;

fn key(at: u32, value: f64) -> Key {
    Key {
        seg: SegmentId::new(1),
        at,
        v: Value::Number(Ratio::from_f64(value).unwrap()),
        ease: Ease::Linear,
    }
}

fn scene() -> Scene {
    let leader = Element::new(
        ElementId::new("rect", 1),
        Placement::at(Coord::from_pixels(0), Coord::from_pixels(0)),
        ElementKind::Rect(Rect::new(
            (Coord::from_pixels(80), Coord::from_pixels(40)),
            Color::from_rgba8(150, 138, 224, 255),
            None,
            Coord::ZERO,
        )),
    )
    .with_name("box")
    .with_track(Property::X, vec![key(0, 0.0), key(3000, 600.0)]);
    let mut elements = vec![leader];
    for n in 0..TEXTS {
        let (x, y) = ((n % 10) as i32 * 180, 60 + (n / 10) as i32 * 32);
        elements.push(Element::new(
            ElementId::new("text", n + 1),
            Placement::at(Coord::from_pixels(x), Coord::from_pixels(y)),
            ElementKind::Text(Text::new(
                format!("#{n}: x {{box.x:.1f}}, right {{box.x + box.w:.0f}}"),
                TextStyle::default(),
            )),
        ));
    }
    Scene::new(
        SceneId::parse("subs").unwrap(),
        "subs".to_string(),
        elements,
    )
}

fn stats(mut values: Vec<f64>) -> Json {
    values.sort_by(f64::total_cmp);
    json!({
        "count": values.len(),
        "median": percentile(&values, 0.5),
        "p95": percentile(&values, 0.95),
        "max": values[values.len() - 1],
    })
}

pub fn run() -> Json {
    let context = RenderContext::new(&[fixtures().join("fonts")], false);
    let settings = Settings::default();
    let scene = scene();
    // The first moment fills the font and layout caches, as in the editor.
    std::hint::black_box(display_scene(
        &context,
        &evaluate(&scene, &settings, 0, 0.0, &context),
        &settings,
    ));
    let (mut evaluating, mut preparing) = (Vec::new(), Vec::new());
    for i in 0..MOMENTS {
        let ms = f64::from(i) * 30.0;
        let started = Instant::now();
        let resolved = evaluate(&scene, &settings, 0, ms, &context);
        evaluating.push(started.elapsed().as_secs_f64() * 1000.0);
        let started = Instant::now();
        std::hint::black_box(display_scene(&context, &resolved, &settings));
        preparing.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    json!({ "texts": TEXTS, "evaluate_ms": stats(evaluating), "display_ms": stats(preparing) })
}
