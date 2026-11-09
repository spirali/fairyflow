//! One image file is read once, however many elements use it (FR-015, SC-006).

#[path = "support/golden.rs"]
#[allow(dead_code)]
mod golden;

use ff2_core::eval::Measurer;
use ff2_raster::image_cache::image_load_count;
use golden::test_context;
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/content")
}

#[test]
fn a_file_used_ten_times_loads_once() {
    let context = test_context();
    context.set_project_root(fixtures());
    for _ in 0..10 {
        assert_eq!(context.image_size("gradient.png"), Ok((64.0, 48.0)));
    }
    assert_eq!(image_load_count(&context), 1);
}

#[test]
fn each_format_reports_its_size() {
    let context = test_context();
    context.set_project_root(fixtures());
    assert_eq!(context.image_size("shape.svg"), Ok((100.0, 50.0)));
    assert!(context.image_size("drawing.kra").is_ok());
}

#[test]
fn a_broken_file_is_not_read_again_until_it_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.png");
    std::fs::write(&path, b"not an image").unwrap();
    let context = test_context();
    context.set_project_root(dir.path().to_path_buf());
    assert!(context.image_size("broken.png").is_err());
    assert!(context.image_size("broken.png").is_err());
    assert_eq!(image_load_count(&context), 1);
    std::fs::write(&path, b"still not an image at all").unwrap();
    assert!(context.image_size("broken.png").is_err());
    assert_eq!(image_load_count(&context), 2);
}

#[test]
fn a_missing_file_can_appear_later() {
    let dir = tempfile::tempdir().unwrap();
    let context = test_context();
    context.set_project_root(dir.path().to_path_buf());
    assert!(context.image_size("later.png").is_err());
    std::fs::copy(
        fixtures().join("gradient.png"),
        dir.path().join("later.png"),
    )
    .unwrap();
    assert_eq!(context.image_size("later.png"), Ok((64.0, 48.0)));
}
