//! Gradient fills draw the same pixels from release to release (feature 033). Each golden image
//! is reviewed by eye when it is first written.

#[path = "support/golden.rs"]
#[allow(dead_code)]
mod golden;
#[path = "support/gradients.rs"]
#[allow(dead_code)]
mod gradients;

use fairyflow_core::evaluate;
use fairyflow_raster::render;
use golden::{assert_golden, test_context};
use gradients::*;
use tiny_skia::Pixmap;

fn rgb(pixmap: &Pixmap, (x, y): (i32, i32)) -> [u8; 3] {
    let p = pixmap.pixel(x as u32, y as u32).unwrap().demultiply();
    [p.red(), p.green(), p.blue()]
}

fn near(actual: [u8; 3], expected: [u8; 3], tolerance: u8) -> bool {
    actual
        .iter()
        .zip(expected)
        .all(|(a, e)| a.abs_diff(e) <= tolerance)
}

#[track_caller]
fn assert_near(pixmap: &Pixmap, at: (i32, i32), expected: [u8; 3], tolerance: u8) {
    let actual = rgb(pixmap, at);
    assert!(
        near(actual, expected, tolerance),
        "at {at:?}: {actual:?} is not about {expected:?}"
    );
}

#[test]
fn gradient_fills_match_their_golden_image() {
    let (context, settings) = (test_context(), settings());
    let resolved = evaluate(&scene(), &settings, 0, 0.0, &context);
    let drawn = render(&context, &resolved, &settings, 960, None);
    assert_golden("gradients", &drawn);

    let (red, blue) = ([255, 0, 0], [0, 0, 255]);
    // 90°: red at the left edge, blue at the right, for rects, ellipses and curved paths.
    let (x, y, w, h) = RECT_90;
    assert_near(&drawn, (x + 2, y + h / 2), red, 12);
    assert_near(&drawn, (x + w - 3, y + h / 2), blue, 12);
    let (x, y, w, h) = ELLIPSE_90;
    assert_near(&drawn, (x + 3, y + h / 2), red, 12);
    assert_near(&drawn, (x + w - 4, y + h / 2), blue, 12);
    // The box is the curve's: its left and right ends reach the end colors.
    let (px, py) = PATH_90;
    assert_near(&drawn, (px + 2, py + 50), red, 12);
    assert_near(&drawn, (px + 197, py + 50), blue, 12);
    // 0°: red at the bottom, blue at the top.
    let (x, y, w, h) = RECT_0;
    assert_near(&drawn, (x + w / 2, y + h - 2), red, 12);
    assert_near(&drawn, (x + w / 2, y + 2), blue, 12);
    // A sharp edge at 30%: black before, white after.
    let (x, y, w, h) = SHARP;
    let edge = x + w * 3 / 10;
    assert_near(&drawn, (edge - 3, y + h / 2), [0, 0, 0], 2);
    assert_near(&drawn, (edge + 3, y + h / 2), [255, 255, 255], 2);
    // The transparent end shows the yellow behind it.
    let (x, y, w, h) = FADE;
    assert_near(&drawn, (x + 2, y + h / 2), red, 12);
    assert_near(&drawn, (x + w - 3, y + h / 2), [255, 255, 0], 12);
}

#[test]
fn animated_gradient_fills_match_their_golden_image() {
    let (context, settings) = (test_context(), settings());
    let scene = animated_scene();
    scene.validate().unwrap();
    let resolved = evaluate(&scene, &settings, 0, ANIMATED_MS, &context);
    let drawn = render(&context, &resolved, &settings, 960, None);
    assert_golden("gradients_animated", &drawn);

    // Half way from solid red to blue → white: purple at the left, pink at the right.
    let (x, y, w, h) = BLEND;
    assert_near(&drawn, (x + 2, y + h / 2), [128, 0, 128], 4);
    assert_near(&drawn, (x + w - 3, y + h / 2), [255, 128, 128], 4);
    // The sharp edge is half way across.
    let (x, y, w, h) = SWEEP;
    let edge = x + w / 2;
    assert_near(&drawn, (edge - 3, y + h / 2), [0, 0, 0], 2);
    assert_near(&drawn, (edge + 3, y + h / 2), [255, 255, 255], 2);
}
