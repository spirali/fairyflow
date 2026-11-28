use fairyflow_assets::kra::{KraError, read_merged_image};
use std::fs;
use std::io::{Cursor, Write};
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/kra")
}

fn krita_files() -> Vec<PathBuf> {
    fs::read_dir(fixtures())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "kra"))
        .collect()
}

#[test]
fn merged_image_matches_independent_extraction() {
    let files = krita_files();
    assert!(files.len() >= 3, "SC-008 needs at least 3 Krita files");
    for file in files {
        let actual = read_merged_image(&fs::read(&file).unwrap()).unwrap();
        let reference = file.with_extension("merged.png");
        let expected = image::load_from_memory(&fs::read(&reference).unwrap())
            .unwrap()
            .into_rgba8();
        assert_eq!(actual.dimensions(), expected.dimensions(), "{file:?}");
        assert!(actual.as_raw() == expected.as_raw(), "{file:?}");
    }
}

#[test]
fn slide_sized_fixture_is_present() {
    let image = read_merged_image(&fs::read(fixtures().join("slide.kra")).unwrap()).unwrap();
    assert_eq!(image.dimensions(), (1920, 1080));
}

#[test]
fn non_zip_data_is_an_error() {
    assert!(matches!(
        read_merged_image(b"this is not a zip file"),
        Err(KraError::NotZip(_))
    ));
}

#[test]
fn truncated_file_is_an_error() {
    let bytes = fs::read(fixtures().join("small.kra")).unwrap();
    assert!(read_merged_image(&bytes[..bytes.len() / 2]).is_err());
}

#[test]
fn zip_without_merged_image_is_an_error() {
    let mut buffer = Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(&mut buffer);
    zip.start_file("other.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"hello").unwrap();
    zip.finish().unwrap();
    assert!(matches!(
        read_merged_image(buffer.get_ref()),
        Err(KraError::MissingMergedImage)
    ));
}

#[test]
fn krita_autosave_has_no_merged_image() {
    let bytes = fs::read(fixtures().join("autosave_no_merged.kra.bad")).unwrap();
    assert!(matches!(
        read_merged_image(&bytes),
        Err(KraError::MissingMergedImage)
    ));
}

#[test]
fn undecodable_merged_image_is_an_error() {
    let mut buffer = Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(&mut buffer);
    zip.start_file("mergedimage.png", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"not a png").unwrap();
    zip.finish().unwrap();
    assert!(matches!(
        read_merged_image(buffer.get_ref()),
        Err(KraError::UndecodableImage(_))
    ));
}
