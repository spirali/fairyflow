//! A project saved with lines and arrows (schema 4) must look exactly as it did once lines and
//! arrows became paths (feature 012, SC-003). The references were rendered by the schema 4 build.

#[path = "support/golden.rs"]
mod golden;

use ff2_core::evaluate;
use ff2_project::open_or_create;
use ff2_raster::render;
use golden::{assert_golden, test_context};
use std::path::{Path, PathBuf};

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn a_schema_4_project_with_lines_and_arrows_is_visually_unchanged() {
    let fixture =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/schema4-lines-arrows");
    // Opening may migrate files in place, so work on a copy.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    copy_dir(&fixture, &root);
    let project = open_or_create(&root).ok().expect("the fixture opens");
    let scene = &project.document.scenes()[0];
    let context = test_context();
    context.set_project_root(root);
    for segment in 0..scene.segments().len() {
        for (step, t) in [0.0, 300.0].into_iter().enumerate() {
            let resolved = evaluate(scene, project.document.settings(), segment, t, &context);
            assert!(
                resolved.diagnostics.is_empty(),
                "{:?}",
                resolved.diagnostics
            );
            let pixmap = render(&context, &resolved, project.document.settings(), 960, None);
            assert_golden(
                &format!("schema4_paths_segment{}_{step}", segment + 1),
                &pixmap,
            );
        }
    }
}
