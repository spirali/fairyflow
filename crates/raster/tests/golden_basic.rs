#[path = "support/golden.rs"]
mod golden;

use fairyflow_raster::build::{self, RectStyle, StrokeStyle, TextOptions};
use fairyflow_raster::{Color, render_scene};
use golden::{assert_golden, test_context};

#[test]
fn rectangles_and_text() {
    let context = test_context();
    let white = Color::from_rgba8(233, 233, 237, 255);
    let scene = build::scene(
        640.0,
        360.0,
        Color::from_rgba8(20, 21, 31, 255),
        vec![
            build::rect(
                1,
                40.0,
                40.0,
                200.0,
                120.0,
                RectStyle {
                    fill: Color::from_rgba8(150, 138, 224, 255),
                    stroke: None,
                    corner_radius: 0.0,
                },
            ),
            build::rect(
                2,
                180.0,
                100.0,
                240.0,
                140.0,
                RectStyle {
                    fill: Color::from_rgba8(66, 58, 106, 255),
                    stroke: Some(StrokeStyle::solid(white.clone(), 3.0)),
                    corner_radius: 16.0,
                },
            ),
            build::text(
                &context,
                3,
                40.0,
                280.0,
                "Golden text",
                TextOptions {
                    family: "DejaVu Sans",
                    size: 32.0,
                    color: white,
                },
            ),
        ],
    );
    assert_golden("raster_basic", &render_scene(&context, &scene, 1.0));
}

#[test]
fn region_render_matches_the_same_area_of_a_full_render() {
    use fairyflow_raster::{RasterRenderer, Region};
    let context = test_context();
    let white = Color::from_rgba8(233, 233, 237, 255);
    let scene = build::scene(
        1920.0,
        1080.0,
        Color::from_rgba8(20, 21, 31, 255),
        vec![
            build::rect(
                1,
                100.5,
                90.25,
                700.0,
                500.0,
                RectStyle {
                    fill: Color::from_rgba8(150, 138, 224, 200),
                    stroke: Some(StrokeStyle::solid(white.clone(), 3.0)),
                    corner_radius: 24.0,
                },
            ),
            build::text(
                &context,
                3,
                200.0,
                300.0,
                "Region text",
                TextOptions {
                    family: "DejaVu Sans",
                    size: 72.0,
                    color: white,
                },
            ),
        ],
    );
    let renderer = RasterRenderer { context: &context };
    let scale = 1280.0 / 1920.0;
    let full = renderer.render_scene(&scene, scale);
    let region = Region {
        x: 57,
        y: 41,
        width: 400,
        height: 300,
    };
    let part = renderer.render_region(&scene, scale, region);
    for row in 0..region.height as usize {
        let start = (region.y as usize + row) * full.width() as usize * 4 + region.x as usize * 4;
        let expected = &full.data()[start..start + region.width as usize * 4];
        let actual_start = row * region.width as usize * 4;
        let actual = &part.data()[actual_start..actual_start + region.width as usize * 4];
        assert!(expected == actual, "row {row} differs");
    }
}
