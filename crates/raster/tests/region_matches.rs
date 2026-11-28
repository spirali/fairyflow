//! A region render equals the same area of a full render, for every kind of content.

#[path = "support/golden.rs"]
#[allow(dead_code)]
mod golden;

use fairyflow_core::{
    Code, Color, Coord, Element, ElementId, ElementKind, Ellipse, Group, Path, Placement, Ratio,
    Rect, ResolvedScene, Scene, SceneId, Settings, Stroke, Text, Transform, evaluate,
};
use fairyflow_raster::{Region, frame_size, render};
use golden::test_context;

const WIDTH: u32 = 960;

fn px(value: i32) -> Coord {
    Coord::from_pixels(value)
}

fn rect(n: u64, x: i32, y: i32) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::at(px(x), px(y)),
        ElementKind::Rect(Rect::new(
            (px(300), px(160)),
            Color::from_rgba8(150, 138, 224, 255),
            None,
            px(12),
        )),
    )
}

pub fn group(transform: Transform, children: Vec<Element>) -> Element {
    Element::new(
        ElementId::new("group", 1),
        Placement::at(px(200), px(100)),
        ElementKind::Group(Group::default()),
    )
    .with_transform(transform)
    .with_children(children)
}

/// The rasterizer anti-aliases with 16 levels per pixel, and clipping a rotated
/// path to a region can shift an edge by a sample or two. That is two steps of
/// 16 on an edge pixel. Everything axis-aligned must match exactly.
const ROTATED_TOLERANCE: u8 = 32;

pub fn assert_region_matches(elements: Vec<Element>, settings: &Settings, tolerance: u8) {
    let context = test_context();
    let scene = Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), elements);
    let resolved: ResolvedScene = evaluate(&scene, settings, 0, 0.0, &context);
    let (width, height) = frame_size(settings, WIDTH);
    let full = render(&context, &resolved, settings, WIDTH, None);
    for (x, y, w, h) in [(0, 0, 200, 200), (150, 80, 500, 300), (600, 300, 360, 240)] {
        let region = Region {
            x,
            y,
            width: w.min(width - x),
            height: h.min(height - y),
        };
        let part = render(&context, &resolved, settings, WIDTH, Some(region));
        let row_bytes = region.width as usize * 4;
        for row in 0..region.height as usize {
            let start = (region.y as usize + row) * width as usize * 4 + region.x as usize * 4;
            let expected = &full.data()[start..start + row_bytes];
            let actual = &part.data()[row * row_bytes..][..row_bytes];
            let worst = expected
                .iter()
                .zip(actual)
                .map(|(x, y)| x.abs_diff(*y))
                .max()
                .unwrap();
            assert!(
                worst <= tolerance,
                "row {row} of {region:?} differs by {worst}"
            );
        }
    }
}

#[test]
fn rectangles() {
    assert_region_matches(
        vec![rect(1, 100, 100), rect(2, 500, 300)],
        &Settings::default(),
        0,
    );
}

#[test]
fn a_rotated_group_with_opacity() {
    let kind = Transform::new(
        Ratio::from_f64(1.5).unwrap(),
        Ratio::ONE,
        px(30),
        Ratio::from_f64(0.5).unwrap(),
    );
    assert_region_matches(
        vec![group(kind, vec![rect(1, 100, 100), rect(2, 300, 200)])],
        &Settings::default(),
        ROTATED_TOLERANCE,
    );
}

fn text_settings() -> Settings {
    let mut settings = Settings::default();
    for (name, style) in &mut settings.styles {
        match name.as_str() {
            "text" => style.props.font = Some("DejaVu Sans".to_string()),
            "code" => style.props.font = Some("DejaVu Sans Mono".to_string()),
            _ => {}
        }
    }
    settings
}

#[test]
fn text_and_code() {
    let text = Element::new(
        ElementId::new("text", 1),
        Placement::at(px(100), px(100)),
        ElementKind::Text(Text::new("Some text\nacross lines", golden::text_style())),
    );
    let code = Element::new(
        ElementId::new("code", 1),
        Placement::at(px(300), px(400)),
        ElementKind::Code(Code::new(
            "fn main() {}\nlet x = 1;",
            "rust",
            fairyflow_core::model::BUILTIN_THEME,
            golden::code_style(),
        )),
    );
    assert_region_matches(vec![text, code], &text_settings(), 0);
}

#[test]
fn ellipses_and_lines() {
    let stroke = Stroke::solid(Color::from_rgba8(255, 255, 255, 255), px(6));
    let ellipse = Element::new(
        ElementId::new("ellipse", 1),
        Placement::at(px(100), px(100)),
        ElementKind::Ellipse(Ellipse::new((px(500), px(300)), None, Some(stroke.clone()))),
    );
    let line = Element::new(
        ElementId::new("path", 21),
        Placement::at(px(300), px(600)),
        ElementKind::Path(Path::line((px(900), px(-400)), stroke)),
    );
    assert_region_matches(vec![ellipse, line], &Settings::default(), ROTATED_TOLERANCE);
}

/// A dashed ellipse is drawn with cubic curves, whose edges clipping shifts by more than the
/// conics of a solid one: under four of the rasterizer's coverage levels, as between bands.
#[test]
fn dashed_outlines() {
    let dashed = Stroke {
        dash: vec![px(24), px(12)],
        ..Stroke::solid(Color::from_rgba8(255, 255, 255, 255), px(6))
    };
    let ellipse = Element::new(
        ElementId::new("ellipse", 1),
        Placement::at(px(100), px(100)),
        ElementKind::Ellipse(Ellipse::new((px(500), px(300)), None, Some(dashed.clone()))),
    );
    let line = Element::new(
        ElementId::new("path", 21),
        Placement::at(px(300), px(600)),
        ElementKind::Path(Path::line((px(900), px(-400)), dashed)),
    );
    assert_region_matches(vec![ellipse, line], &Settings::default(), 64);
}
