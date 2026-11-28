//! The image dialog's listing, previews and path checks (research R-06).

mod support;

use fairyflow_server::assets;
use fairyflow_server::protocol::{ClientMessage, ServerMessage};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;
use support::*;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

fn project_with_assets() -> (
    tempfile::TempDir,
    fairyflow_server::session::Session,
    PathBuf,
) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let session = session_at(&root);
    let assets = root.join("assets");
    fs::create_dir_all(assets.join("sub")).unwrap();
    fs::copy(
        fixtures().join("content/gradient.png"),
        assets.join("gradient.png"),
    )
    .unwrap();
    fs::copy(
        fixtures().join("content/shape.svg"),
        assets.join("sub/shape.svg"),
    )
    .unwrap();
    fs::copy(fixtures().join("kra/small.kra"), assets.join("small.kra")).unwrap();
    fs::write(assets.join("notes.txt"), "not an image").unwrap();
    fs::write(assets.join("broken.png"), "not a png").unwrap();
    (dir, session, root)
}

/// Runs the session's background work as the event loop would, returning what it sends.
fn run_background(session: &mut fairyflow_server::session::Session) -> Vec<ServerMessage> {
    session
        .take_background_jobs()
        .into_iter()
        .filter_map(|job| job())
        .collect()
}

#[test]
fn listing_finds_placeable_files_sorted_and_skips_others() {
    let (_dir, mut s, _) = project_with_assets();
    s.take_outbound();
    s.handle(ClientMessage::ListAssets);
    let files = s
        .take_outbound()
        .into_iter()
        .find_map(|m| match m {
            ServerMessage::Assets { files } => Some(files),
            _ => None,
        })
        .unwrap();
    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "assets/broken.png",
            "assets/gradient.png",
            "assets/small.kra",
            "assets/sub/shape.svg"
        ]
    );
    assert_eq!(files[2].kind, "kra");
}

#[test]
fn listing_a_thousand_files_is_quick() {
    let dir = tempfile::tempdir().unwrap();
    let assets = dir.path().join("assets");
    fs::create_dir_all(&assets).unwrap();
    for i in 0..1000 {
        fs::write(assets.join(format!("img{i:04}.png")), b"x").unwrap();
    }
    let start = Instant::now();
    let files = assets::list(dir.path());
    assert_eq!(files.len(), 1000);
    assert!(start.elapsed().as_millis() < 200, "{:?}", start.elapsed());
}

fn preview_of(
    s: &mut fairyflow_server::session::Session,
    path: &str,
) -> (Option<String>, f64, Option<String>) {
    s.handle(ClientMessage::AssetPreview { path: path.into() });
    run_background(s)
        .into_iter()
        .find_map(|m| match m {
            ServerMessage::AssetPreview { png, w, error, .. } => Some((png, w, error)),
            _ => None,
        })
        .unwrap()
}

/// A PNG's width and height from its header.
fn png_size(base64: &str) -> (u32, u32) {
    let bytes = decode64(base64);
    let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    (w, h)
}

fn decode64(text: &str) -> Vec<u8> {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bits = 0u32;
    let mut count = 0;
    let mut out = Vec::new();
    for c in text.bytes().filter(|c| *c != b'=') {
        bits = (bits << 6) | alphabet.iter().position(|a| *a == c).unwrap() as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    out
}

#[test]
fn previews_are_at_most_256_pixels_for_every_kind() {
    let (_dir, mut s, _) = project_with_assets();
    for path in [
        "assets/gradient.png",
        "assets/sub/shape.svg",
        "assets/small.kra",
    ] {
        let (png, w, error) = preview_of(&mut s, path);
        assert_eq!(error, None, "{path}");
        assert!(w > 0.0);
        let (pw, ph) = png_size(&png.unwrap());
        assert!(pw.max(ph) <= 256 && pw > 0 && ph > 0, "{path}: {pw}×{ph}");
    }
    let (png, _, error) = preview_of(&mut s, "assets/broken.png");
    assert!(png.is_none() && error.is_some());
}

fn check(s: &mut fairyflow_server::session::Session, path: &str) -> (Option<f64>, Option<String>) {
    s.handle(ClientMessage::CheckImage { path: path.into() });
    run_background(s)
        .into_iter()
        .find_map(|m| match m {
            ServerMessage::ImageChecked { w, error, .. } => Some((w, error)),
            _ => None,
        })
        .unwrap()
}

#[test]
fn a_typed_path_is_checked() {
    let (_dir, mut s, root) = project_with_assets();
    assert!(check(&mut s, "assets/gradient.png").0.is_some());
    let outside = root.parent().unwrap().join("elsewhere.png");
    fs::copy(fixtures().join("content/gradient.png"), &outside).unwrap();
    assert!(
        check(&mut s, outside.to_str().unwrap()).0.is_some(),
        "absolute paths link"
    );
    assert!(
        check(&mut s, "/nonexistent.png")
            .1
            .unwrap()
            .contains("does not exist")
    );
    assert!(
        check(&mut s, "assets/notes.txt")
            .1
            .unwrap()
            .contains("not an image")
    );
    assert!(
        check(&mut s, "assets/broken.png")
            .1
            .unwrap()
            .contains("cannot be read")
    );
}

#[allow(dead_code)]
fn exists(root: &Path, path: &str) -> bool {
    root.join(path).exists()
}
