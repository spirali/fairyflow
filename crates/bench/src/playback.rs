//! Whether a segment can play at 30 frames per second: a rich slide with ten
//! elements animating far apart, through the real evaluator and renderer.

use fairyflow_core::{
    Code, Color, Coord, Ease, Element, ElementId, ElementKind, Image, Key, Placement, Property,
    Ratio, Rect, ResolvedScene, Scene, SceneId, SegmentId, Settings, Text, Value, evaluate,
};
use fairyflow_raster::{Region, RenderContext, render};
use std::path::{Path, PathBuf};
use std::time::Instant;

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const FRAMES: u32 = 300;
const BUDGET_MS: f64 = 33.0;
/// What is left for the budget after sending and painting a changed area,
/// from the drag benchmark, which measured 4 to 5 ms for a region.
const TRANSFER_MS: f64 = 8.0;

fn px(value: i32) -> Coord {
    Coord::from_pixels(value)
}

fn rect(n: u64, x: i32, y: i32) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::at(px(x), px(y)),
        ElementKind::Rect(Rect::new(
            (px(60), px(60)),
            Color::from_rgba8(150, 138, 224, 255),
            None,
            px(6),
        )),
    )
}

fn key(at: u32, value: f64) -> Key {
    Key {
        seg: SegmentId::new(1),
        at,
        v: Value::Number(Ratio::from_f64(value).unwrap()),
        ease: Ease::EaseInOut,
    }
}

pub(crate) fn scene(fixtures: &Path) -> Scene {
    let code: String = (0..20).map(|i| format!("let value{i} = {i};\n")).collect();
    let mut elements = vec![
        Element::new(
            ElementId::new("text", 1),
            Placement::at(px(80), px(20)),
            ElementKind::Text(Text::new(
                "A title with <text color='red'>styled</text> words",
                text_style(),
            )),
        ),
        Element::new(
            ElementId::new("code", 1),
            Placement::at(px(1000), px(120)),
            ElementKind::Code(Code::new(
                code,
                "rust",
                fairyflow_core::model::BUILTIN_THEME,
                fairyflow_core::TextStyle {
                    font: "DejaVu Sans Mono".to_string(),
                    size: px(26),
                    ..fairyflow_core::style::code_text_style()
                },
            )),
        ),
        Element::new(
            ElementId::new("img", 1),
            Placement::at(px(80), px(800)),
            ElementKind::Image(Image::new(
                fixtures.join("content/gradient.png").to_string_lossy(),
                Some(px(256)),
                None,
            )),
        ),
    ];
    for n in 0..50 {
        elements.push(rect(
            n + 1,
            80 + (n % 10) as i32 * 80,
            150 + (n / 10) as i32 * 90,
        ));
    }
    // Ten elements spread across the whole slide, moving, turning and fading.
    for n in 0..10u64 {
        let x = 60 + (n % 5) as i32 * 380;
        let y = 640 + (n / 5) as i32 * 200;
        elements.push(
            rect(100 + n, x, y)
                .with_track(
                    Property::X,
                    vec![key(0, f64::from(x)), key(3000, f64::from(x) + 200.0)],
                )
                .with_track(Property::Rotation, vec![key(0, 0.0), key(3000, 90.0)])
                .with_track(Property::Opacity, vec![key(0, 0.3), key(3000, 1.0)]),
        );
    }
    Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), elements)
}

use crate::percentile;

fn regions(now: &ResolvedScene, before: &ResolvedScene, scale: f64) -> Vec<Region> {
    now.changed_areas(before)
        .into_iter()
        .map(|a| {
            let left = ((a.x * scale).floor() - 2.0).max(0.0);
            let top = ((a.y * scale).floor() - 2.0).max(0.0);
            let right = (((a.x + a.w) * scale).ceil() + 2.0).min(f64::from(WIDTH));
            let bottom = (((a.y + a.h) * scale).ceil() + 2.0).min(f64::from(HEIGHT));
            Region {
                x: left as u32,
                y: top as u32,
                width: (right - left).max(1.0) as u32,
                height: (bottom - top).max(1.0) as u32,
            }
        })
        .collect()
}

/// The frame times in milliseconds, sorted, and the changed areas of each frame, for a scene
/// played through the evaluator and the renderer.
struct Measured {
    times: Vec<f64>,
    rectangle_counts: Vec<usize>,
    covered: Vec<f64>,
}

/// With `whole`, every frame is drawn whole, so a slide that does not change costs what one that
/// does would.
fn measure(scene: &Scene, context: &RenderContext, settings: &Settings, whole: bool) -> Measured {
    let scale = f64::from(WIDTH) / 1920.0;
    let mut previous = evaluate(scene, settings, 0, 0.0, context);
    let mut times = Vec::new();
    let mut rectangle_counts = Vec::new();
    let mut covered = Vec::new();
    for frame in 1..=FRAMES {
        let t = f64::from(frame % 90) * 1000.0 / 30.0;
        let start = Instant::now();
        let resolved = evaluate(scene, settings, 0, t, context);
        let rects = regions(&resolved, &previous, scale);
        if whole {
            std::hint::black_box(render(context, &resolved, settings, WIDTH, None));
        } else {
            for region in &rects {
                std::hint::black_box(render(context, &resolved, settings, WIDTH, Some(*region)));
            }
        }
        times.push(start.elapsed().as_secs_f64() * 1000.0);
        rectangle_counts.push(rects.len());
        covered.push(
            rects
                .iter()
                .map(|r| u64::from(r.width) * u64::from(r.height))
                .sum::<u64>() as f64
                / (f64::from(WIDTH) * f64::from(HEIGHT)),
        );
        previous = resolved;
    }
    times.sort_by(f64::total_cmp);
    Measured {
        times,
        rectangle_counts,
        covered,
    }
}

/// A full-slide image and a group of 20 texts, which wipe in with `clip_right` going from 1 to
/// 0 when `wiped` (feature 032, SC-005).
fn wipe_scene(fixtures: &Path, wiped: bool) -> Scene {
    let wipe = |element: Element| {
        if wiped {
            element.with_track(Property::ClipRight, vec![key(0, 1.0), key(3000, 0.0)])
        } else {
            element
        }
    };
    let image = wipe(Element::new(
        ElementId::new("img", 1),
        Placement::at(px(0), px(0)),
        ElementKind::Image(Image::new(
            fixtures.join("content/gradient.png").to_string_lossy(),
            Some(px(1920)),
            Some(px(1080)),
        )),
    ));
    let texts: Vec<Element> = (0..20u64)
        .map(|n| {
            Element::new(
                ElementId::new("text", n + 1),
                Placement::at(px(80 + (n % 4) as i32 * 400), px(60 + (n / 4) as i32 * 160)),
                ElementKind::Text(Text::new(
                    format!("Line {n} with <text color='red'>styled</text> words"),
                    text_style(),
                )),
            )
        })
        .collect();
    let group = wipe(
        Element::new(
            ElementId::new("group", 1),
            Placement::at(px(0), px(0)),
            ElementKind::Group(fairyflow_core::Group::default()),
        )
        .with_children(texts),
    );
    Scene::new(
        SceneId::parse("w").unwrap(),
        "w".to_string(),
        vec![image, group],
    )
}

/// Runs the benchmark and returns its report as JSON.
pub fn run(fixtures: PathBuf) -> serde_json::Value {
    let context = RenderContext::new(&[fixtures.join("fonts")], false);
    let mut settings = Settings::default();
    for (style, font) in [("text", "DejaVu Sans"), ("code", "DejaVu Sans Mono")] {
        if let Some((_, found)) = settings.styles.iter_mut().find(|(n, _)| n == style) {
            found.props.font = Some(font.to_string());
        }
    }
    let Measured {
        times,
        rectangle_counts,
        covered,
    } = measure(&scene(&fixtures), &context, &settings, false);
    let within = times
        .iter()
        .filter(|t| **t + TRANSFER_MS <= BUDGET_MS)
        .count();
    let plain = measure(&wipe_scene(&fixtures, false), &context, &settings, true);
    let wiped = measure(&wipe_scene(&fixtures, true), &context, &settings, true);
    let (plain_p50, wiped_p50) = (percentile(&plain.times, 0.5), percentile(&wiped.times, 0.5));
    serde_json::json!({
        "size": [WIDTH, HEIGHT],
        "frames": FRAMES,
        "render_p50_ms": percentile(&times, 0.5),
        "render_p95_ms": percentile(&times, 0.95),
        "render_max_ms": times[times.len() - 1],
        "assumed_transfer_ms": TRANSFER_MS,
        "fraction_within_33ms": within as f64 / times.len() as f64,
        "mean_rectangles": rectangle_counts.iter().sum::<usize>() as f64 / rectangle_counts.len() as f64,
        "mean_fraction_of_slide": covered.iter().sum::<f64>() / covered.len() as f64,
        // A full-slide image and 20 texts wiping in, beside the same slide unclipped, both drawn
        // whole every frame.
        "wipe": {
            "unclipped_p50_ms": plain_p50,
            "wiped_p50_ms": wiped_p50,
            "wiped_p95_ms": percentile(&wiped.times, 0.95),
            "wiped_over_unclipped": wiped_p50 / plain_p50,
        },
    })
}

/// The benchmark texts' style: the fixture font, as the project defaults would give.
fn text_style() -> fairyflow_core::TextStyle {
    fairyflow_core::TextStyle {
        font: "DejaVu Sans".to_string(),
        ..fairyflow_core::TextStyle::default()
    }
}
