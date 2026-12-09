//! A zoomed PDF page draws what the editor draws (feature 036, SC-002).

#[path = "../../raster/tests/support/zoom.rs"]
mod zoom;

use fairyflow_core::{Settings, evaluate};
use fairyflow_raster::{RenderContext, display_scene, render};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use std::sync::Arc;

#[test]
fn a_zoomed_page_matches_the_editor() {
    let root =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/content");
    let fonts =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/fonts");
    let context = RenderContext::new(&[fonts], false);
    context.set_project_root(root);
    let settings = Settings {
        resolution: (960, 540),
        ..Settings::default()
    };
    for case in zoom::cases() {
        let name = case.name;
        let resolved = evaluate(&case.scene, &settings, case.segment, case.t, &context);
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
        // Brightness of a pixel against the dark slide. One that is clearly ink in one output
        // and clearly background in the other is an edge more than about half a pixel out.
        let light = |data: &[u8]| -> Vec<u8> {
            data.as_chunks::<4>()
                .0
                .iter()
                .map(|p| ((u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2])) / 3) as u8)
                .collect()
        };
        let (ours, theirs) = (light(editor.data()), light(page.data_as_u8_slice()));
        let ink = ours.iter().filter(|v| **v > 120).count();
        let misplaced = ours
            .iter()
            .zip(&theirs)
            .filter(|(a, b)| (**a > 120 && **b < 50) || (**b > 120 && **a < 50))
            .count();
        // Glyph edges are anti-aliased differently by the two backends; every case has text.
        let room = 50;
        assert!(
            misplaced * room <= ink.max(1),
            "{name}: {misplaced} of {ink} ink pixels are not where the editor has them"
        );
    }
}
