//! Clipped elements draw the same pixels from release to release (feature 032, SC-001). Each
//! golden image is reviewed by eye when it is first written.

#[path = "support/clip.rs"]
mod clip;
#[path = "support/golden.rs"]
#[allow(dead_code)]
mod golden;

use fairyflow_core::{Settings, evaluate};
use fairyflow_raster::render;
use golden::{assert_golden, test_context};

#[test]
fn clipped_elements_match_their_golden_images() {
    let context = test_context();
    context.set_project_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/content"),
    );
    let settings = Settings::default();
    for (name, elements) in clip::cases() {
        let resolved = evaluate(&clip::scene(elements), &settings, 0, 0.0, &context);
        assert!(
            resolved.diagnostics.is_empty(),
            "{name}: {:?}",
            resolved.diagnostics
        );
        assert_golden(name, &render(&context, &resolved, &settings, 960, None));
    }
}
