//! The representative slide for the drag benchmark: 200 rectangles, three text
//! blocks and a full-slide image, with one rectangle moved per frame.

use fairyflow_raster::build::{self, RectStyle, StrokeStyle, TextOptions};
use fairyflow_raster::{Color, Region, RenderContext, Scene};
use std::path::PathBuf;

pub const SLIDE_WIDTH: f64 = 1920.0;
pub const SLIDE_HEIGHT: f64 = 1080.0;

const MOVING_X: f64 = 200.0;
const MOVING_Y: f64 = 900.0;
const MOVING_WIDTH: f64 = 300.0;
const MOVING_HEIGHT: f64 = 120.0;

fn offset(frame: u32) -> f64 {
    f64::from(frame % 800)
}

/// The device pixels that differ between two frames, with a margin for
/// anti-aliasing, clamped to `full`.
pub fn changed_region(previous: u32, current: u32, scale: f32, full: Region) -> Region {
    let scale = f64::from(scale);
    let (a, b) = (offset(previous), offset(current));
    let left = ((MOVING_X + a.min(b)) * scale).floor() - 2.0;
    let right = ((MOVING_X + a.max(b) + MOVING_WIDTH) * scale).ceil() + 2.0;
    let top = (MOVING_Y * scale).floor() - 2.0;
    let bottom = ((MOVING_Y + MOVING_HEIGHT) * scale).ceil() + 2.0;
    let x = left.max(0.0) as u32;
    let y = top.max(0.0) as u32;
    Region {
        x,
        y,
        width: (right as u32).min(full.width) - x,
        height: (bottom as u32).min(full.height) - y,
    }
}

pub fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

pub fn slide(context: &RenderContext, frame: u32) -> Scene {
    let white = Color::from_rgba8(233, 233, 237, 255);
    let background = fixtures().join("bench/background.png");
    let mut nodes = vec![build::image(
        1,
        0.0,
        0.0,
        SLIDE_WIDTH,
        SLIDE_HEIGHT,
        background.to_str().expect("fixture path is UTF-8"),
        false,
    )];
    for i in 0..200u32 {
        let (column, row) = (f64::from(i % 20), f64::from(i / 20));
        nodes.push(build::rect(
            u64::from(i) + 10,
            60.0 + column * 90.0,
            200.0 + row * 70.0,
            70.0,
            50.0,
            RectStyle {
                fill: Color::from_rgba8(150, 138, 224, 200),
                stroke: Some(StrokeStyle::solid(white.clone(), 2.0)),
                corner_radius: 8.0,
            },
        ));
    }
    for (i, line) in [
        "Representative slide title",
        "A subtitle with some more text in it",
        "fn main() { println!(\"code on a slide\"); }",
    ]
    .iter()
    .enumerate()
    {
        nodes.push(build::text(
            context,
            1000 + (i as u64) * 10,
            60.0,
            30.0 + (i as f64) * 50.0,
            line,
            TextOptions {
                family: "DejaVu Sans",
                size: 36.0,
                color: white.clone(),
            },
        ));
    }
    nodes.push(build::rect(
        2000,
        MOVING_X + offset(frame),
        MOVING_Y,
        MOVING_WIDTH,
        MOVING_HEIGHT,
        RectStyle {
            fill: Color::from_rgba8(240, 180, 90, 255),
            stroke: None,
            corner_radius: 0.0,
        },
    ));
    build::scene(
        SLIDE_WIDTH,
        SLIDE_HEIGHT,
        Color::from_rgba8(20, 21, 31, 255),
        nodes,
    )
}
