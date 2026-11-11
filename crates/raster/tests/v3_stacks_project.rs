//! A project saved with stacks (schema 3) must look exactly as it did once stacks became groups
//! with a direction (feature 011, SC-003).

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
fn a_schema_3_project_with_stacks_is_visually_unchanged() {
    let fixture =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/schema3-stacks");
    // Opening may migrate files in place, so work on a copy.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    copy_dir(&fixture, &root);
    let project = open_or_create(&root).ok().expect("the fixture opens");
    let scene = &project.document.scenes()[0];
    let context = test_context();
    context.set_project_root(root);
    for segment in 0..scene.segments().len() {
        let resolved = evaluate(scene, project.document.settings(), segment, 0.0, &context);
        assert!(
            resolved.diagnostics.is_empty(),
            "{:?}",
            resolved.diagnostics
        );
        let pixmap = render(&context, &resolved, project.document.settings(), 960, None);
        assert_golden(&format!("schema3_stacks_segment{}", segment + 1), &pixmap);
    }
}
