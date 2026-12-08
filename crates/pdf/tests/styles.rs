//! A PDF page draws styled elements as the editor does (feature 028, FR-023, SC-004).

#[path = "../../raster/tests/support/styled.rs"]
mod styled;

use fairyflow_core::evaluate;
use fairyflow_raster::{RenderContext, display_scene, render};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use std::sync::Arc;

#[test]
fn a_page_draws_styled_elements_as_the_editor_does() {
    let fonts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/fonts");
    let context = RenderContext::new(&[fonts], false);
    let settings = styled::settings();
    let resolved = evaluate(&styled::scene(), &settings, 0, 0.0, &context);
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
    // Everything is white on a dark slide. A pixel that is clearly ink in one output and clearly
    // background in the other is an outline, head or glyph drawn differently.
    let red = |data: &[u8]| -> Vec<u8> { data.as_chunks::<4>().0.iter().map(|p| p[0]).collect() };
    let (ours, theirs) = (red(editor.data()), red(page.data_as_u8_slice()));
    let ink = ours.iter().filter(|v| **v > 200).count();
    let misplaced = ours
        .iter()
        .zip(&theirs)
        .filter(|(a, b)| (**a > 200 && **b < 70) || (**b > 200 && **a < 70))
        .count();
    assert!(ink > 5_000, "the scene draws its elements: {ink}");
    assert!(
        misplaced * 1_000 <= ink,
        "{misplaced} of {ink} ink pixels are not where the editor has them"
    );
}
