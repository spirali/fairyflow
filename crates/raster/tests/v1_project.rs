//! A project from the first file format must look exactly as it always has.

#[path = "support/golden.rs"]
mod golden;

use ff2_core::evaluate;
use ff2_project::open_or_create;
use ff2_raster::render;
use golden::{assert_golden, test_context};
use std::path::PathBuf;

#[test]
fn a_version_1_project_is_visually_unchanged() {
    let root =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/content/v1_project");
    let project = open_or_create(&root).ok().expect("the fixture opens");
    let scene = &project.document.scenes()[0];
    let context = test_context();
    let pixmap = render(
        &context,
        &evaluate(scene, project.document.settings(), 0, 0.0, &context),
        project.document.settings(),
        960,
        None,
    );
    assert_golden("v1_project", &pixmap);
}
