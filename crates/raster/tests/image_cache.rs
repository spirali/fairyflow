//! One image file is read once, however many elements use it (FR-015, SC-006).

#[path = "support/golden.rs"]
#[allow(dead_code)]
mod golden;

use fairyflow_core::eval::Measurer;
use fairyflow_raster::image_cache::image_load_count;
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

fn gradient_copy(dir: &std::path::Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::copy(fixtures().join("gradient.png"), &path).unwrap();
    path
}

fn pixels(image: &fairyflow_raster::image_cache::CachedImage) -> Vec<u8> {
    match &image.kind {
        fairyflow_raster::image_cache::CachedImageKind::Raster { pixmap } => pixmap.data.clone(),
        _ => panic!("expected a raster image"),
    }
}

#[test]
fn an_installed_image_replaces_the_old_one_but_held_copies_keep_theirs() {
    use fairyflow_raster::image_cache::{decode_file, install, load_image_checked};
    let dir = tempfile::tempdir().unwrap();
    let path = gradient_copy(dir.path(), "a.png");
    let context = test_context();
    context.set_project_root(dir.path().to_path_buf());
    let held = load_image_checked(&context, "a.png").unwrap();
    let before = pixels(&held);

    image::RgbaImage::from_pixel(10, 20, image::Rgba([255, 0, 0, 255]))
        .save(&path)
        .unwrap();
    let fresh = decode_file(&context, &path).unwrap();
    // Decoding alone changes nothing.
    assert_eq!(
        pixels(&load_image_checked(&context, "a.png").unwrap()),
        before
    );
    install(&context, &path, fresh);
    let after = load_image_checked(&context, "a.png").unwrap();
    assert_ne!(pixels(&after), before);
    assert_eq!(pixels(&held), before);
}

#[test]
fn a_failed_decode_leaves_the_cached_version() {
    use fairyflow_raster::image_cache::{decode_file, load_image_checked};
    let dir = tempfile::tempdir().unwrap();
    let path = gradient_copy(dir.path(), "a.png");
    let context = test_context();
    context.set_project_root(dir.path().to_path_buf());
    load_image_checked(&context, "a.png").unwrap();
    std::fs::write(&path, b"truncated").unwrap();
    assert!(decode_file(&context, &path).is_err());
    assert_eq!(context.image_size("a.png"), Ok((64.0, 48.0)));
}

#[test]
fn a_removed_file_still_answers_from_the_cache_even_in_a_rebuilt_context() {
    use fairyflow_raster::image_cache::carry_images;
    let dir = tempfile::tempdir().unwrap();
    let path = gradient_copy(dir.path(), "a.png");
    let context = test_context();
    context.set_project_root(dir.path().to_path_buf());
    assert_eq!(context.image_size("a.png"), Ok((64.0, 48.0)));
    std::fs::remove_file(&path).unwrap();
    assert_eq!(context.image_size("a.png"), Ok((64.0, 48.0)));

    let rebuilt = test_context();
    rebuilt.set_project_root(dir.path().to_path_buf());
    carry_images(&context, &rebuilt);
    assert_eq!(rebuilt.image_size("a.png"), Ok((64.0, 48.0)));
}
