//! How much 50 attached arrows add to evaluating a scene (feature 008).

use ff2_core::eval::NullMeasurer;
use ff2_core::path_end::{Head, PathEnd, straight_body};
use ff2_core::{
    Anchor, Color, Coord, Element, ElementId, ElementKind, Path, Placement, Rect, Reference,
    Relative, Scene, SceneId, Settings, Stroke, evaluate,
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

/// An arrow from each box's right to the next box's center, clipped at it.
fn arrows() -> Vec<Element> {
    (0..50u64)
        .map(|i| {
            let relation = |own, target: u64, anchor| Relative {
                own_anchor: own,
                reference: Reference::Element {
                    id: ElementId::new("rect", target),
                    part: None,
                },
                anchor,
                dx: Coord::ZERO,
                dy: Coord::ZERO,
                held: None,
            };
            let mut body = straight_body();
            body = body.subdivide(0, 0.5).unwrap();
            Element::new(
                ElementId::new("arrow", i + 1),
                Placement::Relative(relation(Anchor::Start, i + 1, Anchor::Right)),
                ElementKind::Path(Path::arrow(
                    PathEnd {
                        placement: Placement::Relative(relation(
                            Anchor::End,
                            (i + 1) % 50 + 1,
                            Anchor::Center,
                        )),
                        gap: px(8.0),
                    },
                    body,
                    Stroke {
                        color: Color::from_rgba8(255, 255, 255, 255).into(),
                        width: px(3.0),
                    },
                    Head::none(),
                    Head::triangle(),
                )),
            )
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
