//! A PDF page has its dashes where the editor draws them (feature 027, FR-009, SC-002).

#[path = "../../raster/tests/support/dashes.rs"]
mod dashes;

use fairyflow_core::evaluate;
use fairyflow_raster::{RenderContext, display_scene, render};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use std::sync::Arc;

#[test]
fn a_page_has_the_editors_dashes() {
    let (context, settings) = (RenderContext::new(&[], false), dashes::settings());
    let resolved = evaluate(&dashes::scene(), &settings, 0, 0.0, &context);
    let editor = render(&context, &resolved, &settings, 960, None);
    let scene = display_scene(&context, &resolved, &settings);
    let bytes = fairyflow_pdf::render_pdf(&[scene], &context, (960.0, 540.0)).unwrap();
    let pdf = Pdf::new(Arc::new(bytes)).unwrap();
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
    // The strokes are white on a dark slide. A pixel that is clearly ink in one output and
    // clearly background in the other is a dash more than about half a pixel out of place.
    let red = |data: &[u8]| -> Vec<u8> { data.as_chunks::<4>().0.iter().map(|p| p[0]).collect() };
    let (ours, theirs) = (red(editor.data()), red(page.data_as_u8_slice()));
    let ink = ours.iter().filter(|v| **v > 200).count();
    let misplaced = ours
        .iter()
        .zip(&theirs)
        .filter(|(a, b)| (**a > 200 && **b < 70) || (**b > 200 && **a < 70))
        .count();
    if let Some(folder) = std::env::var_os("FAIRYFLOW_SHOW") {
        let folder = std::path::Path::new(&folder);
        editor.save_png(folder.join("dashes_editor.png")).unwrap();
        let size = tiny_skia::IntSize::from_wh(960, 540).unwrap();
        tiny_skia::Pixmap::from_vec(page.data_as_u8_slice().to_vec(), size)
            .unwrap()
            .save_png(folder.join("dashes_pdf.png"))
            .unwrap();
    }
    assert!(ink > 5_000, "the scene draws its strokes: {ink}");
    assert!(
        misplaced * 1_000 <= ink,
        "{misplaced} of {ink} ink pixels are not where the editor has them"
    );
}
