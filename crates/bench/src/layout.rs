//! How much feature 011's layout adds to evaluating a scene of 50 nested groups (R-17).

use fairyflow_core::eval::NullMeasurer;
use fairyflow_core::{
    Color, Coord, Direction, Element, ElementId, ElementKind, Group, Placement, PropKey, Ratio,
    Rect, Scene, SceneId, Settings, Value, evaluate,
};
use std::time::Instant;

fn px(v: i32) -> Coord {
    Coord::from_pixels(v)
}

/// A rectangle; with `fill` its size follows the parent's content box (an expression).
fn rect(n: u64, placement: Placement, w: Coord, h: Coord, fill: bool) -> Element {
    let element = Element::new(
        ElementId::new("rect", n),
        placement,
        ElementKind::Rect(Rect::new(
            (w, h),
            Color::from_rgba8(150, 138, 224, 255),
            None,
            Coord::ZERO,
        )),
    );
    if !fill {
        return element;
    }
    let bound = |key: PropKey| {
        fairyflow_core::expr::Expr::parse("fill", key)
            .expect("fill parses")
            .with_fallback(Value::Number(Ratio::from_ten_thousandths(100_000)))
    };
    element
        .with_expr(PropKey::W, bound(PropKey::W))
        .with_expr(PropKey::H, bound(PropKey::H))
}

/// 50 groups nested inside each other, each holding one rectangle: plain groups with absolute
/// positions, or sized, padded groups with an automatic child, a fill background and every fifth
/// one a column.
fn nested(layout: bool) -> Vec<Element> {
    let mut inner: Option<Element> = None;
    for i in (1..=50u64).rev() {
        let mut children = Vec::new();
        let group = if layout {
            children.push(rect(
                i * 2,
                Placement::Auto { align: None },
                px(10),
                px(10),
                true,
            ));
            children.push(rect(
                i * 2 + 1,
                Placement::Auto { align: None },
                px(20),
                px(10),
                false,
            ));
            let size = px(1000 - i as i32 * 10);
            let base = Group::default()
                .with_size(Some(size), Some(size))
                .with_padding(px(4));
            if i % 5 == 0 {
                Group::run(
                    Direction::Column,
                    Ratio::from_ten_thousandths(5000),
                    px(2),
                    true,
                )
                .with_size(Some(size), Some(size))
                .with_padding(px(4))
            } else {
                base
            }
        } else {
            children.push(rect(
                i * 2,
                Placement::at(px(1), px(1)),
                px(20),
                px(10),
                false,
            ));
            Group::default()
        };
        if let Some(previous) = inner.take() {
            children.push(previous);
        }
        let placement = if layout {
            Placement::Auto { align: None }
        } else {
            Placement::at(px(2), px(2))
        };
        inner = Some(
            Element::new(
                ElementId::new("group", i),
                placement,
                ElementKind::Group(group),
            )
            .with_children(children),
        );
    }
    vec![inner.unwrap()]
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
    let plain = Scene::new(id.clone(), "plain".to_string(), nested(false));
    let laid_out = Scene::new(id, "layout".to_string(), nested(true));
    let base = time(&plain, &settings);
    let full = time(&laid_out, &settings);
    serde_json::json!({
        "nested_groups": 50,
        "evaluate_plain_groups_ms": base,
        "evaluate_laid_out_groups_ms": full,
        "added_ms": full - base,
        "under_2ms_added": full - base < 2.0,
    })
}
