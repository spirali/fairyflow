//! New drawings are empty files Krita opens and saves (FR-016, SC-003).

mod support;

use ff2_assets::kra::read_merged_image;
use ff2_assets::kra_write::write_drawing;
use image::GenericImageView;
use std::io::{Cursor, Read};
use support::{krita_dir, krita_export};

fn entries(bytes: &[u8]) -> Vec<String> {
    let archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    archive.file_names().map(str::to_string).collect()
}

fn entry(bytes: &[u8], name: &str) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut data = Vec::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_end(&mut data)
        .unwrap();
    data
}

#[test]
fn the_file_has_one_empty_unlocked_layer() {
    let bytes = write_drawing(200, 100).unwrap();
    let mut names = entries(&bytes);
    assert_eq!(names[0], "mimetype");
    names.sort();
    assert_eq!(
        names,
        [
            "documentinfo.xml",
            "drawing/annotations/icc",
            "drawing/layers/layer1",
            "drawing/layers/layer1.defaultpixel",
            "drawing/layers/layer1.icc",
            "maindoc.xml",
            "mergedimage.png",
            "mimetype",
            "preview.png",
        ]
    );
    assert_eq!(entry(&bytes, "mimetype"), b"application/x-krita");
    let doc = String::from_utf8(entry(&bytes, "maindoc.xml")).unwrap();
    assert!(doc.contains(r#"width="200""#) && doc.contains(r#"height="100""#));
    assert_eq!(doc.matches("<layer ").count(), 1);
    assert!(doc.contains(r#"name="drawing""#) && doc.contains(r#"locked="0""#));
    assert!(entry(&bytes, "drawing/layers/layer1").ends_with(b"DATA 0\n"));
}

#[test]
fn the_layer_and_image_carry_the_profile_krita_expects() {
    // Without a layer profile, Krita warns "There were problems opening" the file.
    let bytes = write_drawing(64, 64).unwrap();
    let profile = entry(&bytes, "drawing/layers/layer1.icc");
    assert_eq!(profile, ff2_assets::kra_write::SRGB_PROFILE);
    assert_eq!(entry(&bytes, "drawing/annotations/icc"), profile);
    assert!(String::from_utf8_lossy(&profile).contains("sRGB-elle-V2-srgbtrc.icc"));
    let doc = String::from_utf8(entry(&bytes, "maindoc.xml")).unwrap();
    assert!(doc.contains(r#"profile="sRGB-elle-V2-srgbtrc.icc""#));
}

#[test]
fn the_merged_image_is_readable_at_once_and_transparent() {
    let bytes = write_drawing(300, 150).unwrap();
    let merged = read_merged_image(&bytes).unwrap();
    assert_eq!(merged.dimensions(), (300, 150));
    assert!(merged.pixels().all(|p| p.0[3] == 0));
}

#[test]
fn an_empty_size_is_refused() {
    assert!(write_drawing(0, 10).is_err());
    assert!(write_drawing(10, 0).is_err());
}

/// Exports and re-saves a new drawing with real Krita, checking it stays a
/// one-layer drawing of the same size.
fn round_trip_in_krita(test: &str, width: u32, height: u32) {
    let dir = krita_dir(test);
    let input = dir.join("new.kra");
    std::fs::write(&input, write_drawing(width, height).unwrap()).unwrap();

    let png = dir.join("out.png");
    let Some(exported) = krita_export(&input, &png) else {
        eprintln!("skipped");
        return;
    };
    assert!(exported, "Krita opens and exports the new drawing");
    assert_eq!(image::open(&png).unwrap().dimensions(), (width, height));

    let saved = dir.join("saved.kra");
    assert_eq!(
        krita_export(&input, &saved),
        Some(true),
        "Krita saves it as .kra"
    );
    let bytes = std::fs::read(&saved).unwrap();
    let doc = String::from_utf8(entry(&bytes, "maindoc.xml")).unwrap();
    assert!(doc.contains(r#"name="drawing""#));
    assert_eq!(
        read_merged_image(&bytes).unwrap().dimensions(),
        (width, height)
    );
}

#[test]
fn real_krita_opens_and_saves_a_small_drawing() {
    round_trip_in_krita("small_drawing", 800, 600);
}

#[test]
fn real_krita_opens_and_saves_a_slide_sized_drawing() {
    round_trip_in_krita("slide_sized_drawing", 3840, 2160);
}
