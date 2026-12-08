//! Files an SVG links to: resolved from the SVG's folder, recorded for export, and served from a
//! table where the file system is not used (feature 014, R-05a).

use fairyflow_raster::RenderContext;
use fairyflow_raster::image_cache::{self, CachedImageKind};
use std::collections::BTreeMap;
use std::path::Path;

const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">
  <image href="photo.png" width="20" height="20"/>
  <image href="gone.png" x="20" width="20" height="20"/>
</svg>"##;

fn red_png() -> Vec<u8> {
    let mut pixmap = tiny_skia::Pixmap::new(4, 4).unwrap();
    pixmap.fill(tiny_skia::Color::from_rgba8(255, 0, 0, 255));
    pixmap.encode_png().unwrap()
}

fn project(root: &Path) {
    std::fs::create_dir_all(root.join("art")).unwrap();
    std::fs::write(root.join("art/logo.svg"), SVG).unwrap();
    std::fs::write(root.join("art/photo.png"), red_png()).unwrap();
}

fn context(root: &Path) -> RenderContext {
    let context = RenderContext::new(&[], false);
    context.set_project_root(root.to_path_buf());
    context
}

/// The color the loaded image paints at the middle of its left half.
fn left_pixel(context: &RenderContext, path: &str) -> [u8; 4] {
    let image = image_cache::load_image_checked(context, path).unwrap();
    let CachedImageKind::Svg { tree, .. } = &image.kind else {
        panic!("not an SVG");
    };
    let mut pixmap = tiny_skia::Pixmap::new(40, 20).unwrap();
    resvg::render(tree, tiny_skia::Transform::identity(), &mut pixmap.as_mut());
    let p = pixmap.pixel(10, 10).unwrap();
    [p.red(), p.green(), p.blue(), p.alpha()]
}

#[test]
fn a_relative_link_resolves_against_the_svgs_folder() {
    let dir = tempfile::tempdir().unwrap();
    project(dir.path());
    // The working directory of the test is the crate's folder, which has no `photo.png`.
    assert_eq!(
        left_pixel(&context(dir.path()), "art/logo.svg"),
        [255, 0, 0, 255]
    );
}

#[test]
fn the_recorder_lists_each_link_with_its_bytes_and_the_missing_ones() {
    let dir = tempfile::tempdir().unwrap();
    project(dir.path());
    let context = context(dir.path());
    context.record_fonts(true);
    left_pixel(&context, "art/logo.svg");
    let links = context.recorded_svg_links("art/logo.svg");
    assert_eq!(links.found.keys().collect::<Vec<_>>(), ["photo.png"]);
    assert_eq!(*links.found["photo.png"], red_png());
    assert_eq!(links.missing.iter().collect::<Vec<_>>(), ["gone.png"]);
}

#[test]
fn a_link_table_replaces_the_file_system() {
    let dir = tempfile::tempdir().unwrap();
    project(dir.path());
    let svg = std::fs::read(dir.path().join("art/logo.svg")).unwrap();
    std::fs::remove_file(dir.path().join("art/photo.png")).unwrap();
    let context = context(dir.path());
    context.set_svg_links(
        "art/logo.svg",
        BTreeMap::from([("photo.png".to_string(), red_png())]),
    );
    let file = image_cache::image_file(&context, "art/logo.svg");
    let image = image_cache::decode_as(&context, &file, "svg", svg).unwrap();
    image_cache::install(&context, &file, image);
    assert_eq!(left_pixel(&context, "art/logo.svg"), [255, 0, 0, 255]);

    // A href that is not in the table resolves to nothing, even when the file is there.
    std::fs::write(dir.path().join("art/gone.png"), red_png()).unwrap();
    let image = image_cache::load_image_checked(&context, "art/logo.svg").unwrap();
    let CachedImageKind::Svg { tree, .. } = &image.kind else {
        panic!("not an SVG");
    };
    let mut pixmap = tiny_skia::Pixmap::new(40, 20).unwrap();
    resvg::render(tree, tiny_skia::Transform::identity(), &mut pixmap.as_mut());
    assert_eq!(pixmap.pixel(30, 10).unwrap().alpha(), 0);
}

#[test]
fn svg_text_reports_its_faces() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("words.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="40">
  <text x="0" y="30" font-family="DejaVu Sans Mono" font-size="24">words</text>
</svg>"##,
    )
    .unwrap();
    let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/fonts");
    let context = RenderContext::new(std::slice::from_ref(&fonts), false);
    context.set_project_root(dir.path().to_path_buf());
    context.record_fonts(true);
    image_cache::load_image_checked(&context, "words.svg").unwrap();
    let families: Vec<String> = context
        .recorded_fonts()
        .into_iter()
        .map(|f| f.family)
        .collect();
    assert_eq!(families, ["DejaVu Sans Mono"]);
}
