//! A project saved before animation existed must look exactly as it did.

#[path = "support/golden.rs"]
mod golden;

use ff2_core::evaluate;
use ff2_project::open_or_create;
use ff2_raster::render;
use golden::{assert_golden, test_context};
use std::path::PathBuf;

#[test]
fn a_version_2_project_is_visually_unchanged() {
    let root =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/content/v2_project");
    let project = open_or_create(&root).ok().expect("the fixture opens");
    let scene = &project.document.scenes()[0];
    let context = test_context();
    context.set_project_root(root);
    let resolved = evaluate(scene, project.document.settings(), 0, 0.0, &context);
    assert!(
        resolved.diagnostics.is_empty(),
        "{:?}",
        resolved.diagnostics
    );
    let pixmap = render(&context, &resolved, project.document.settings(), 960, None);
    assert_golden("v2_project", &pixmap);
}
