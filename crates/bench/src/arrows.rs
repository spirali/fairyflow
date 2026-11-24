//! How much 50 arrows bound to boxes add to evaluating a scene (feature 008).

use ff2_core::eval::NullMeasurer;
use ff2_core::expr::Expr;
use ff2_core::path_end::{Head, PathEnd, straight_body};
use ff2_core::{
    Color, Coord, Element, ElementId, ElementKind, Path, Placement, PropKey, Rect, Scene, SceneId,
    Settings, Stroke, Value, evaluate,
};
use std::time::Instant;

fn px(v: f64) -> Coord {
    Coord::from_f64(v).unwrap()
}

fn boxes() -> Vec<Element> {
    (0..50)
        .map(|i| {
            let (x, y) = (
                f64::from(i % 10) * 180.0 + 40.0,
                f64::from(i / 10) * 200.0 + 40.0,
            );
            Element::new(
                ElementId::new("rect", u64::from(i as u32) + 1),
                Placement::at(px(x), px(y)),
                ElementKind::Rect(Rect::new(
                    (px(120.0), px(80.0)),
                    Color::from_rgba8(150, 138, 224, 255),
                    None,
                    Coord::ZERO,
                )),
            )
        })
        .collect()
}

/// An arrow from each box's right to the next box's center, clipped at it (feature 017
/// expressions: `edge_toward` does what attachments did).
fn arrows() -> Vec<Element> {
    (0..50u64)
        .map(|i| {
            let mut body = straight_body();
            body = body.subdivide(0, 0.5).unwrap();
            let next = (i + 1) % 50 + 1;
            let arrow = Element::new(
                ElementId::new("path", i + 1 + 10),
                Placement::at(px(0.0), px(0.0)),
                ElementKind::Path(Path::arrow(
                    PathEnd::at(px(0.0), px(0.0)),
                    body,
                    Stroke {
                        color: Color::from_rgba8(255, 255, 255, 255).into(),
                        width: px(3.0),
                    },
                    Head::none(),
                    Head::triangle(),
                )),
            );
            let bound = |key: PropKey, text: String| {
                let expr = Expr::parse(&text, key)
                    .expect("the benchmark expressions parse")
                    .with_fallback(Value::Point(Coord::ZERO, Coord::ZERO));
                (key, expr)
            };
            let (k1, e1) = bound(PropKey::Pos, format!("rect{}.right_center", i + 1));
            let (k2, e2) = bound(
                PropKey::End,
                format!("rect{next}.edge_toward(rect{}.right_center, 8)", i + 1),
            );
            arrow.with_expr(k1, e1).with_expr(k2, e2)
        })
        .collect()
}

fn time(scene: &Scene, settings: &Settings) -> f64 {
    let runs = 200;
    let started = Instant::now();
    for i in 0..runs {
        let resolved = evaluate(scene, settings, 0, f64::from(i), &NullMeasurer);
        std::hint::black_box(resolved);
    }
    started.elapsed().as_secs_f64() * 1000.0 / f64::from(runs)
}

pub fn run() -> serde_json::Value {
    let settings = Settings::default();
    let id = SceneId::parse("bench").unwrap();
    let plain = Scene::new(id.clone(), "plain".to_string(), boxes());
    let mut elements = boxes();
    elements.extend(arrows());
    let with_arrows = Scene::new(id, "arrows".to_string(), elements);
    let base = time(&plain, &settings);
    let full = time(&with_arrows, &settings);
    serde_json::json!({
        "boxes": 50,
        "arrows": 50,
        "evaluate_boxes_ms": base,
        "evaluate_with_arrows_ms": full,
        "added_ms": full - base,
        "under_2ms_added": full - base < 2.0,
    })
}
