//! A PDF page has the editor's gradients, as vector shadings (feature 033, FR-010, SC-002).

#[path = "../../raster/tests/support/gradients.rs"]
#[allow(dead_code)]
mod gradients;

use fairyflow_core::{ResolvedScene, Settings, evaluate};
use fairyflow_raster::{RenderContext, display_scene, render};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use std::sync::Arc;

/// The editor's pixels, the PDF's bytes and the PDF's page rendered, all 960 × 540.
fn both(resolved: &ResolvedScene, settings: &Settings) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let context = RenderContext::new(&[], false);
    let editor = render(&context, resolved, settings, 960, None);
    let scene = display_scene(&context, resolved, settings);
    let bytes = fairyflow_pdf::render_pdf(&[scene], &context, (960.0, 540.0)).unwrap();
    let pdf = Pdf::new(Arc::new(bytes.clone())).unwrap();
    let page = hayro::render(
        &pdf.pages()[0],
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings {
            hinting: false,
            ..RenderSettings::default()
        },
        &PixmapSettings::default(),
    );
    assert_eq!((page.width(), page.height()), (960, 540));
    (
        editor.data().to_vec(),
        bytes,
        page.data_as_u8_slice().to_vec(),
    )
}

/// The largest channel difference between the outputs, over pixels away from edges: those
/// whose neighbors within 2 pixels are all close to them in the editor's image. A gradient
/// changes by a few levels per pixel; an edge by far more.
fn worst_difference(ours: &[u8], theirs: &[u8]) -> (u8, usize, (usize, usize)) {
    let (w, h) = (960usize, 540usize);
    let at = |x: usize, y: usize| &ours[(y * w + x) * 4..(y * w + x) * 4 + 3];
    let mut worst = (0u8, 0usize, (0, 0));
    for y in 2..h - 2 {
        for x in 2..w - 2 {
            let centre = at(x, y);
            let flat = (y - 2..=y + 2).all(|ny| {
                (x - 2..=x + 2).all(|nx| {
                    at(nx, ny)
                        .iter()
                        .zip(centre)
                        .all(|(a, b)| a.abs_diff(*b) <= 16)
                })
            });
            if !flat {
                continue;
            }
            worst.1 += 1;
            let i = (y * w + x) * 4;
            for c in 0..3 {
                let d = ours[i + c].abs_diff(theirs[i + c]);
                if d > worst.0 {
                    worst = (d, worst.1, (x, y));
                }
            }
        }
    }
    worst
}

#[test]
fn a_page_has_the_editors_gradients_as_shadings() {
    let settings = gradients::settings();
    let context = RenderContext::new(&[], false);
    let resolved = evaluate(&gradients::scene(), &settings, 0, 0.0, &context);
    let (ours, bytes, theirs) = both(&resolved, &settings);
    if let Some(folder) = std::env::var_os("FAIRYFLOW_SHOW") {
        let folder = std::path::Path::new(&folder);
        let size = tiny_skia::IntSize::from_wh(960, 540).unwrap();
        for (name, data) in [
            ("gradients_editor.png", &ours),
            ("gradients_pdf.png", &theirs),
        ] {
            tiny_skia::Pixmap::from_vec(data.clone(), size)
                .unwrap()
                .save_png(folder.join(name))
                .unwrap();
        }
    }
    let (difference, compared, at) = worst_difference(&ours, &theirs);
    assert!(
        compared > 100_000,
        "the comparison covers the shapes: {compared}"
    );
    assert!(
        difference <= 2,
        "the outputs differ by {difference} at {at:?} (SC-002)"
    );
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        text.contains("/ShadingType 2"),
        "a gradient is a vector shading, not an image (FR-010)"
    );
}

/// Keyed gradients half way between their keys: the page draws the blend the editor draws.
#[test]
fn a_page_has_the_editors_animated_gradients() {
    let settings = gradients::settings();
    let context = RenderContext::new(&[], false);
    let resolved = evaluate(
        &gradients::animated_scene(),
        &settings,
        0,
        gradients::ANIMATED_MS,
        &context,
    );
    let (ours, bytes, theirs) = both(&resolved, &settings);
    let (difference, compared, at) = worst_difference(&ours, &theirs);
    assert!(
        compared > 100_000,
        "the comparison covers the shapes: {compared}"
    );
    assert!(
        difference <= 2,
        "the outputs differ by {difference} at {at:?} (SC-002)"
    );
    assert!(String::from_utf8_lossy(&bytes).contains("/ShadingType 2"));
}
