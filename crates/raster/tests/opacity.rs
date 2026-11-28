//! Which pixels of each image format count as painted, for clicks (FR-010a).

#[path = "support/golden.rs"]
#[allow(dead_code)]
mod golden;

use fairyflow_core::eval::Measurer;
use golden::test_context;
use image::{Rgba, RgbaImage};
use std::io::Write;
use std::path::{Path, PathBuf};

/// 20×10 pixels: the left half painted, the right half fully transparent.
fn half_painted() -> RgbaImage {
    RgbaImage::from_fn(20, 10, |x, _| {
        if x < 10 {
            Rgba([200, 0, 0, 255])
        } else {
            Rgba([0, 0, 0, 0])
        }
    })
}

fn png_bytes(image: &RgbaImage) -> Vec<u8> {
    let mut bytes = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
    bytes
}

fn check(dir: &Path, name: &str) {
    let context = test_context();
    context.set_project_root(dir.to_path_buf());
    assert_eq!(
        context.image_opaque_at(name, 0.25, 0.5),
        Some(true),
        "{name} painted"
    );
    assert_eq!(
        context.image_opaque_at(name, 0.75, 0.5),
        Some(false),
        "{name} transparent"
    );
}

#[test]
fn png_uses_its_alpha() {
    let dir = tempfile::tempdir().unwrap();
    half_painted().save(dir.path().join("a.png")).unwrap();
    check(dir.path(), "a.png");
}

#[test]
fn jpeg_is_painted_everywhere() {
    let dir = tempfile::tempdir().unwrap();
    image::DynamicImage::ImageRgba8(half_painted())
        .into_rgb8()
        .save(dir.path().join("a.jpg"))
        .unwrap();
    let context = test_context();
    context.set_project_root(dir.path().to_path_buf());
    assert_eq!(context.image_opaque_at("a.jpg", 0.75, 0.5), Some(true));
}

#[test]
fn krita_uses_its_merged_image() {
    let dir = tempfile::tempdir().unwrap();
    let mut zip = zip::ZipWriter::new(std::fs::File::create(dir.path().join("a.kra")).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("mimetype", options).unwrap();
    zip.write_all(b"application/x-krita").unwrap();
    zip.start_file("mergedimage.png", options).unwrap();
    zip.write_all(&png_bytes(&half_painted())).unwrap();
    zip.finish().unwrap();
    check(dir.path(), "a.kra");
}

#[test]
fn open_raster_is_painted_where_any_layer_is() {
    let dir = tempfile::tempdir().unwrap();
    let mut zip = zip::ZipWriter::new(std::fs::File::create(dir.path().join("a.ora")).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("mimetype", options).unwrap();
    zip.write_all(b"image/openraster").unwrap();
    zip.start_file("stack.xml", options).unwrap();
    zip.write_all(
        br#"<image w="20" h="10"><stack>
            <layer name="top" src="data/top.png" x="0" y="0"/>
            <layer name="bottom" src="data/bottom.png" x="0" y="5"/>
        </stack></image>"#,
    )
    .unwrap();
    // The top layer covers the left half's top; the bottom layer its lower part.
    let top = RgbaImage::from_fn(10, 5, |_, _| Rgba([0, 200, 0, 255]));
    let bottom = RgbaImage::from_fn(10, 5, |_, _| Rgba([0, 0, 200, 255]));
    zip.start_file("data/top.png", options).unwrap();
    zip.write_all(&png_bytes(&top)).unwrap();
    zip.start_file("data/bottom.png", options).unwrap();
    zip.write_all(&png_bytes(&bottom)).unwrap();
    zip.finish().unwrap();
    check(dir.path(), "a.ora");
    let context = test_context();
    context.set_project_root(dir.path().to_path_buf());
    assert_eq!(context.image_opaque_at("a.ora", 0.25, 0.9), Some(true));
}

#[test]
fn svg_uses_a_mask_of_what_it_draws() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("a.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="2000" height="1000"><rect width="1000" height="1000" fill="red"/></svg>"#,
    )
    .unwrap();
    check(dir.path(), "a.svg");
}

#[test]
fn a_missing_image_has_no_pixels_at_hand() {
    let context = test_context();
    context.set_project_root(PathBuf::from("/nonexistent"));
    assert_eq!(context.image_opaque_at("a.png", 0.5, 0.5), None);
}
