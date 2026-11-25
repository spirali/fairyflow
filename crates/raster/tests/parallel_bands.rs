//! Drawing in parallel bands gives the frame drawing in one piece gives (feature 014, R-15), up
//! to anti-aliasing. A band is drawn with a transform moved by its offset, and tiny-skia then
//! rounds some edges differently by a few coverage levels, as in a region render
//! (`region_matches.rs`). Only edge pixels may differ, and only slightly.

#[path = "support/golden.rs"]
#[allow(dead_code)]
mod golden;

use ff2_core::{
    Code, Color, Coord, Element, ElementId, ElementKind, Ellipse, Image, Placement, Ratio, Rect,
    Scene, SceneId, Settings, Stroke, Text, Transform, evaluate,
};
use ff2_raster::{display_scene, render_scene_fitted, render_scene_fitted_parallel};
use golden::test_context;
use tiny_skia::Pixmap;

fn px(value: i32) -> Coord {
    Coord::from_pixels(value)
}

fn ratio(value: f64) -> Ratio {
    Ratio::from_f64(value).unwrap()
}

fn element(prefix: &str, n: u64, x: i32, y: i32, kind: ElementKind) -> Element {
    Element::new(ElementId::new(prefix, n), Placement::at(px(x), px(y)), kind)
}

fn upright() -> Vec<Element> {
    let image = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/content/gradient.png");
    let mut elements = vec![
        element(
            "text",
            1,
            80,
            30,
            ElementKind::Text(Text::new(
                "Bands across a title\nand a second line",
                golden::text_style(),
            )),
        ),
        element(
            "code",
            1,
            900,
            100,
            ElementKind::Code(Code::new(
                (0..24)
                    .map(|i| format!("let value{i} = {i};\n"))
                    .collect::<String>(),
                "rust",
                ff2_core::model::BUILTIN_THEME,
                golden::code_style(),
            )),
        ),
        element(
            "img",
            1,
            80,
            600,
            ElementKind::Image(Image::new(image.to_string_lossy(), Some(px(700)), None)),
        ),
    ];
    for n in 0..8 {
        elements.push(element(
            "rect",
            n + 1,
            80 + n as i32 * 90,
            200 + n as i32 * 100,
            ElementKind::Rect(Rect::new(
                (px(200), px(130)),
                Color::from_rgba8(150, 138, 224, 180),
                None,
                Coord::ZERO,
            )),
        ));
    }
    elements
}

/// Rotated and curved shapes, whose edges are where bands could differ.
fn turned() -> Vec<Element> {
    let mut elements = upright();
    for n in 0..12u64 {
        let shape = if n % 2 == 0 {
            ElementKind::Ellipse(Ellipse::new(
                (px(260), px(180)),
                Some(Color::from_rgba8(233, 196, 106, 200).into()),
                None,
            ))
        } else {
            ElementKind::Rect(Rect::new(
                (px(260), px(120)),
                Color::from_rgba8(90, 200, 160, 200),
                Some(Stroke {
                    color: Color::from_rgba8(255, 255, 255, 255).into(),
                    width: px(3),
                }),
                px(30),
            ))
        };
        let prefix = if n % 2 == 0 { "ellipse" } else { "rect" };
        elements.push(
            element(
                prefix,
                100 + n,
                100 + n as i32 * 140,
                120 + n as i32 * 70,
                shape,
            )
            .with_transform(Transform::new(
                ratio(1.0),
                ratio(1.0),
                Coord::from_f64(7.0 + 13.0 * n as f64).unwrap(),
                ratio(1.0),
            )),
        );
    }
    elements
}

fn frames(elements: Vec<Element>, width: u32, height: u32) -> (Pixmap, Pixmap) {
    let context = test_context();
    let settings = Settings::default();
    let scene = Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), elements);
    let resolved = evaluate(&scene, &settings, 0, 0.0, &context);
    let display = display_scene(&context, &resolved, &settings);
    let black = ff2_raster::Color::from_rgba8(0, 0, 0, 255);
    (
        render_scene_fitted(&context, &display, width, height),
        render_scene_fitted_parallel(&context, &display, width, height, &black),
    )
}

/// The largest difference of a color level on an edge pixel: under four of the rasterizer's
/// sixteen coverage levels.
const EDGE_TOLERANCE: u8 = 64;
/// The largest share of the frame's bytes that may differ at all.
const EDGE_SHARE: f64 = 0.002;

/// Checks that the frames differ only on a few edge pixels.
fn assert_same(whole: &Pixmap, bands: &Pixmap, what: &str) {
    assert_eq!(
        (whole.width(), whole.height()),
        (bands.width(), bands.height())
    );
    let (count, most) = whole
        .data()
        .iter()
        .zip(bands.data())
        .filter(|(x, y)| x != y)
        .fold((0usize, 0u8), |(count, most), (x, y)| {
            (count + 1, most.max(x.abs_diff(*y)))
        });
    assert!(most <= EDGE_TOLERANCE, "{what}: a byte differs by {most}");
    let share = count as f64 / whole.data().len() as f64;
    assert!(
        share <= EDGE_SHARE,
        "{what}: {count} bytes differ ({share:.4})"
    );
}

const SIZES: [(u32, u32); 4] = [(1920, 1080), (1280, 720), (1000, 900), (641, 355)];

#[test]
fn upright_content_matches() {
    for (width, height) in SIZES {
        let (whole, bands) = frames(upright(), width, height);
        assert_same(&whole, &bands, &format!("{width}x{height}"));
    }
}

#[test]
fn turned_shapes_match() {
    for (width, height) in SIZES {
        let (whole, bands) = frames(turned(), width, height);
        assert_same(&whole, &bands, &format!("{width}x{height}"));
    }
}

#[test]
fn the_area_around_the_slide_has_the_background() {
    let context = test_context();
    let settings = Settings::default();
    let scene = Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), Vec::new());
    let resolved = evaluate(&scene, &settings, 0, 0.0, &context);
    let display = display_scene(&context, &resolved, &settings);
    let red = ff2_raster::Color::from_rgba8(255, 0, 0, 255);
    let frame = render_scene_fitted_parallel(&context, &display, 400, 400, &red);
    let at = |x, y| {
        let p = frame.pixel(x, y).unwrap();
        [p.red(), p.green(), p.blue()]
    };
    // The slide is 400 x 225, centered.
    assert_eq!(at(200, 10), [255, 0, 0]);
    assert_eq!(at(200, 390), [255, 0, 0]);
    assert_eq!(at(200, 200), [0x14, 0x15, 0x1f]);
}
