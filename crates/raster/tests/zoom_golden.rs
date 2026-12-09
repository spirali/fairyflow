//! Zoom groups and the slide camera draw the same pixels from release to release (feature 036).
//! Each golden image is reviewed by eye when it is first written.

#[path = "support/golden.rs"]
#[allow(dead_code)]
mod golden;
#[path = "support/zoom.rs"]
mod zoom;

use fairyflow_core::{Settings, evaluate};
use fairyflow_raster::render;
use golden::{assert_golden, test_context};

#[test]
fn zoomed_scenes_match_their_golden_images() {
    let context = test_context();
    context.set_project_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/content"),
    );
    let settings = Settings::default();
    for case in zoom::cases() {
        let resolved = evaluate(&case.scene, &settings, case.segment, case.t, &context);
        assert!(
            resolved.diagnostics.is_empty(),
            "{}: {:?}",
            case.name,
            resolved.diagnostics
        );
        assert_golden(
            case.name,
            &render(&context, &resolved, &settings, 960, None),
        );
    }
}
