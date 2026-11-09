#[path = "support/golden.rs"]
mod golden;

use ff2_core::{
    Color, Coord, Element, ElementId, ElementKind, Rect, Scene, SceneId, Settings, Stroke, evaluate,
};
use ff2_raster::{Region, frame_size, render};
use golden::{assert_golden, test_context};

fn rect(number: u64, x: i32, y: i32, w: i32, h: i32, stroke: bool, radius: i32) -> Element {
    let fill = Color::from_rgba8(150, 138, 224, 220);
    let stroke = stroke.then_some(Stroke {
        color: Color::from_rgba8(231, 229, 254, 255),
        width: Coord::from_pixels(6),
    });
    Element::new(
        ElementId::new("rect", number),
        ElementKind::Rect(Rect::new(
            (Coord::from_pixels(x), Coord::from_pixels(y)),
            (Coord::from_pixels(w), Coord::from_pixels(h)),
            fill,
            stroke,
            Coord::from_pixels(radius),
        )),
    )
}

fn reference_scene() -> Scene {
    Scene::new(
        SceneId::parse("reference").unwrap(),
        "reference".to_string(),
        vec![
            rect(1, 200, 150, 700, 400, false, 0),
            rect(2, 600, 350, 900, 500, true, 48),
            rect(3, -100, 900, 500, 400, true, 0),
        ],
    )
}

#[test]
fn repeated_renders_are_identical() {
    let context = test_context();
    let settings = Settings::default();
    let resolved = evaluate(&reference_scene(), 0, 0.0);
    let first = render(&context, &resolved, &settings, 1280, None);
    for _ in 0..3 {
        let again = render(&context, &resolved, &settings, 1280, None);
        assert!(first.data() == again.data());
    }
}

#[test]
fn reference_scene_matches_its_golden_image() {
    let context = test_context();
    let resolved = evaluate(&reference_scene(), 0, 0.0);
    let pixmap = render(&context, &resolved, &Settings::default(), 960, None);
    assert_golden("resolved_rectangles", &pixmap);
}

#[test]
fn empty_scene_matches_its_golden_image() {
    let context = test_context();
    let scene = Scene::new(
        SceneId::parse("empty").unwrap(),
        "empty".to_string(),
        Vec::new(),
    );
    let pixmap = render(
        &context,
        &evaluate(&scene, 0, 0.0),
        &Settings::default(),
        320,
        None,
    );
    assert_golden("empty_scene", &pixmap);
}

#[test]
fn region_equals_the_same_area_of_a_full_render() {
    let context = test_context();
    let settings = Settings::default();
    let resolved = evaluate(&reference_scene(), 0, 0.0);
    let (width, _) = frame_size(&settings, 1280);
    let full = render(&context, &resolved, &settings, 1280, None);
    let region = Region {
        x: 300,
        y: 200,
        width: 400,
        height: 300,
    };
    let part = render(&context, &resolved, &settings, 1280, Some(region));
    let row_bytes = region.width as usize * 4;
    for row in 0..region.height as usize {
        let start = (region.y as usize + row) * width as usize * 4 + region.x as usize * 4;
        assert!(
            full.data()[start..start + row_bytes] == part.data()[row * row_bytes..][..row_bytes]
        );
    }
}
