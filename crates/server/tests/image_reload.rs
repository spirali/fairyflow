//! Image files saved by other programs reload by themselves (US1).

mod support;

use fairyflow_core::ElementId;
use fairyflow_core::eval::evaluate;
use fairyflow_raster::image_cache::{CachedImageKind, cached, image_load_count};
use fairyflow_server::image_reload::{Loaded, load_blocking};
use fairyflow_server::protocol::{ClientMessage, FileStatusRow, ServerMessage, Tool};
use fairyflow_server::session::Session;
use fairyflow_server::thumbnails::ThumbnailWorker;
use image::{Rgba, RgbaImage};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use support::*;

const RED: Rgba<u8> = Rgba([255, 0, 0, 255]);
const BLUE: Rgba<u8> = Rgba([0, 0, 255, 255]);

fn write_png(path: &Path, w: u32, h: u32, color: Rgba<u8>) {
    RgbaImage::from_pixel(w, h, color).save(path).unwrap();
}

/// A project whose first scene holds `elements`, opened in a new session.
fn project(elements: &str) -> (tempfile::TempDir, PathBuf, Session) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let id = session_at(&root).current_scene().to_string();
    let scene = format!(r#"{{ "schema_version": 9, "id": "{id}", "elements": [{elements}] }}"#);
    fs::write(root.join("scenes/scene-1.json"), scene).unwrap();
    let session = session_at(&root);
    (dir, root, session)
}

fn image_json(id: &str, path: &str, x: u32, size: Option<(u32, u32)>) -> String {
    let size = size.map_or(String::new(), |(w, h)| format!(r#", "w": {w}, "h": {h}"#));
    format!(r#"{{ "id": "{id}", "kind": "image", "x": {x}, "y": 0, "path": "{path}"{size} }}"#)
}

/// Shorter than the editor's waits, which are tuned for people saving files, not for tests.
const RETRY: Duration = Duration::from_millis(20);
const GIVE_UP: Duration = Duration::from_millis(500);

fn reload(session: &mut Session, path: &Path) {
    let loaded = load_blocking(&session.render_context(), path, RETRY, GIVE_UP);
    session.images_loaded(vec![loaded]);
}

fn first_pixel(session: &Session, path: &Path) -> [u8; 4] {
    let image = cached(&session.render_context(), path).expect("the image is cached");
    match &image.kind {
        CachedImageKind::Raster { pixmap } => pixmap.data[..4].try_into().unwrap(),
        _ => panic!("expected a raster image"),
    }
}

fn evaluate_current(session: &Session) -> fairyflow_core::eval::ResolvedScene {
    let scene = session.document().scene(session.current_scene()).unwrap();
    evaluate(
        scene,
        session.document().settings(),
        0,
        0.0,
        &*session.render_context(),
    )
}

fn bounds(session: &Session, id: &str) -> fairyflow_core::eval::Bounds {
    evaluate_current(session)
        .bounds_of(&ElementId::parse(id).unwrap())
        .unwrap()
}

/// Draws the current scene so its images are loaded, as the canvas would.
fn show(session: &mut Session) {
    evaluate_current(session);
}

fn file_rows(session: &mut Session) -> Option<Vec<FileStatusRow>> {
    session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::FileStatus { files } => Some(files),
            _ => None,
        })
        .next_back()
}

fn problems(session: &mut Session) -> Option<Vec<String>> {
    session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Problems { items } => Some(items.into_iter().map(|p| p.text).collect()),
            _ => None,
        })
        .next_back()
}

#[test]
fn a_saved_file_shows_its_new_content_with_no_undo_step() {
    let (_dir, root, _) = project(&image_json("img1", "a.png", 0, None));
    write_png(&root.join("a.png"), 8, 8, RED);
    let mut session = session_at(&root);
    show(&mut session);
    let path = root.join("a.png");
    assert_eq!(first_pixel(&session, &path), [255, 0, 0, 255]);
    let could_undo = session.can_undo();
    let shown = session.next_render().expect("a first frame");
    session.handle(ClientMessage::FrameAck { seq: shown.seq });
    session.take_outbound();

    write_png(&path, 8, 8, BLUE);
    reload(&mut session, &path);

    assert_eq!(first_pixel(&session, &path), [0, 0, 255, 255]);
    assert_eq!(
        session.can_undo(),
        could_undo,
        "a reload is not an undo step (FR-008)"
    );
    let job = session.next_render().expect("a new frame");
    assert!(job.regions.is_none(), "the whole frame is redrawn");
    let rows = file_rows(&mut session).expect("the file status is sent");
    assert!(rows[0].reloaded_at_ms.is_some());
}

#[test]
fn a_file_used_in_ten_scenes_is_read_once_and_thumbnails_update() {
    let (_dir, root, mut session) = project(&image_json("img1", "a.png", 0, None));
    let path = root.join("a.png");
    write_png(&path, 8, 8, RED);
    for _ in 0..9 {
        let id = session.current_scene().to_string();
        session.handle(ClientMessage::DuplicateScene {
            id,
            with_history: false,
        });
    }
    assert_eq!(session.document().scenes().len(), 10);
    let context = session.render_context();
    for scene in session.document().scenes() {
        evaluate(scene, session.document().settings(), 0, 0.0, &*context);
    }
    let mut worker = fairyflow_server::thumbnails::ThumbnailWorker::default();
    for job in session.take_thumbnail_jobs(std::time::Instant::now() + Duration::from_secs(5)) {
        worker.changed(&job);
    }

    write_png(&path, 8, 8, BLUE);
    let before = image_load_count(&context);
    reload(&mut session, &path);
    for scene in session.document().scenes() {
        evaluate(scene, session.document().settings(), 0, 0.0, &*context);
    }
    assert_eq!(image_load_count(&context) - before, 1, "SC-006");
    let redrawn: usize = session
        .take_thumbnail_jobs(std::time::Instant::now() + Duration::from_secs(5))
        .iter()
        .map(|job| worker.changed(job).len())
        .sum();
    assert_eq!(
        redrawn, 1,
        "the segment thumbnail is redrawn with the new pixels"
    );
}

#[test]
fn two_elements_using_one_file_both_change() {
    let elements = format!(
        "{}, {}",
        image_json("img1", "a.png", 0, None),
        image_json("img2", "a.png", 100, None)
    );
    let (_dir, root, mut session) = project(&elements);
    let path = root.join("a.png");
    write_png(&path, 8, 8, RED);
    show(&mut session);
    write_png(&path, 20, 10, BLUE);
    reload(&mut session, &path);
    assert_eq!(bounds(&session, "img1").w, 20.0);
    assert_eq!(bounds(&session, "img2").w, 20.0);
}

#[test]
fn a_file_written_in_pieces_shows_only_complete_versions() {
    let (_dir, root, mut session) = project(&image_json("img1", "a.png", 0, None));
    let path = root.join("a.png");
    write_png(&path, 8, 8, RED);
    show(&mut session);
    let mut blue = Vec::new();
    RgbaImage::from_pixel(64, 64, BLUE)
        .write_to(
            &mut std::io::Cursor::new(&mut blue),
            image::ImageFormat::Png,
        )
        .unwrap();

    // 100 saves, each written in two halves with a pause between (SC-004).
    for save in 0..100 {
        let color = if save % 2 == 0 { BLUE } else { RED };
        let mut bytes = Vec::new();
        RgbaImage::from_pixel(64, 64, color)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        let writer = {
            let path = path.clone();
            std::thread::spawn(move || {
                let mut file = fs::File::create(&path).unwrap();
                let half = bytes.len() / 2;
                file.write_all(&bytes[..half]).unwrap();
                file.flush().unwrap();
                std::thread::sleep(Duration::from_millis(if save % 10 == 0 { 120 } else { 2 }));
                file.write_all(&bytes[half..]).unwrap();
            })
        };
        // Only partial writes are worth the time of a read during the write.
        if save % 10 == 0 {
            std::thread::sleep(Duration::from_millis(30));
            reload(&mut session, &path);
            let pixel = first_pixel(&session, &path);
            assert!(pixel == [255, 0, 0, 255] || pixel == [0, 0, 255, 255]);
        }
        writer.join().unwrap();
    }
    reload(&mut session, &path);
    assert_eq!(
        first_pixel(&session, &path),
        [255, 0, 0, 255],
        "ends on the last save"
    );
}

#[test]
fn a_removed_file_keeps_its_last_version_and_warns_until_it_returns() {
    let (_dir, root, mut session) = project(&image_json("img1", "a.png", 0, None));
    let path = root.join("a.png");
    write_png(&path, 8, 8, RED);
    show(&mut session);
    session.take_outbound();

    let moved = root.join("a-moved.png");
    fs::rename(&path, &moved).unwrap();
    session.images_loaded(vec![Loaded {
        path: path.clone(),
        result: Err("a.png cannot be found.".to_string()),
    }]);
    assert_eq!(first_pixel(&session, &path), [255, 0, 0, 255], "FR-006");
    assert_eq!(bounds(&session, "img1").w, 8.0);
    let listed = problems(&mut session).expect("the problem is listed");
    assert_eq!(listed, vec!["a.png: a.png cannot be found.".to_string()]);

    fs::rename(&moved, &path).unwrap();
    reload(&mut session, &path);
    assert_eq!(problems(&mut session), Some(vec![]), "FR-007");
}

#[test]
fn a_krita_file_with_no_merged_image_keeps_its_last_version() {
    let (_dir, root, mut session) = project(&image_json("img1", "d.kra", 0, None));
    let path = root.join("d.kra");
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/kra");
    fs::copy(fixtures.join("small.kra"), &path).unwrap();
    show(&mut session);
    let before = bounds(&session, "img1");
    session.take_outbound();
    fs::copy(fixtures.join("autosave_no_merged.kra.bad"), &path).unwrap();
    let loaded = load_blocking(&session.render_context(), &path, RETRY, GIVE_UP);
    let reason = loaded.result.as_ref().err().cloned().expect("unreadable");
    assert_eq!(
        reason,
        "d.kra cannot be read: file has no merged image (Krita autosaves do not store one)"
    );
    session.images_loaded(vec![loaded]);
    assert_eq!(bounds(&session, "img1"), before);
    assert!(problems(&mut session).unwrap()[0].contains("no merged image"));
}

#[test]
fn every_placeable_format_reloads() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let pairs: [(&str, PathBuf, PathBuf); 4] = [
        (
            "a.kra",
            fixtures.join("kra/small.kra"),
            fixtures.join("kra/medium.kra"),
        ),
        ("a.svg", fixtures.join("content/shape.svg"), PathBuf::new()),
        ("a.jpg", PathBuf::new(), PathBuf::new()),
        ("a.ora", PathBuf::new(), PathBuf::new()),
    ];
    for (name, first, second) in pairs {
        let (_dir, root, mut session) = project(&image_json("img1", name, 0, None));
        let path = root.join(name);
        write_format(&path, &first, 8);
        show(&mut session);
        let before = bounds(&session, "img1");
        write_format(&path, &second, 16);
        reload(&mut session, &path);
        assert_ne!(bounds(&session, "img1"), before, "{name} reloads (FR-025)");
    }
}

/// Writes a file of the format its name says: a copy of `source` when given,
/// otherwise an image `size` pixels wide made here.
fn write_format(path: &Path, source: &Path, size: u32) {
    if source.is_file() {
        fs::copy(source, path).unwrap();
        return;
    }
    match path.extension().and_then(|e| e.to_str()) {
        Some("svg") => fs::write(
            path,
            format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="4"><rect width="{size}" height="4"/></svg>"#),
        )
        .unwrap(),
        Some("jpg") => image::DynamicImage::ImageRgba8(RgbaImage::from_pixel(size, 4, RED))
            .into_rgb8()
            .save(path)
            .unwrap(),
        Some("ora") => write_ora(path, size),
        Some("kra") => panic!("Krita fixtures are copied"),
        _ => write_png(path, size, 4, RED),
    }
}

fn write_ora(path: &Path, size: u32) {
    let mut layer = Vec::new();
    RgbaImage::from_pixel(size, 4, RED)
        .write_to(
            &mut std::io::Cursor::new(&mut layer),
            image::ImageFormat::Png,
        )
        .unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"image/openraster").unwrap();
    zip.start_file("stack.xml", stored).unwrap();
    write!(
        zip,
        r#"<image w="{size}" h="4"><stack><layer name="l" src="data/l.png" x="0" y="0"/></stack></image>"#
    )
    .unwrap();
    zip.start_file("data/l.png", stored).unwrap();
    zip.write_all(&layer).unwrap();
    zip.finish().unwrap();
}

#[test]
fn a_reload_waits_for_a_gesture_and_keeps_only_the_latest() {
    let elements = format!(
        r##"{}, {{ "id": "rect1", "kind": "rect", "x": 500, "y": 500, "w": 100, "h": 100, "fill": "#112233ff", "corner_radius": 0 }}"##,
        image_json("img1", "a.png", 0, None)
    );
    let (_dir, root, mut session) = project(&elements);
    let path = root.join("a.png");
    write_png(&path, 8, 8, RED);
    show(&mut session);

    down(&mut session, 550.0, 550.0, Tool::Select, false);
    session.handle(ClientMessage::PointerMove {
        x: 560.0,
        y: 560.0,
        snap: false,
        constrain: false,
        alt: false,
    });
    write_png(&path, 8, 8, Rgba([0, 255, 0, 255]));
    reload(&mut session, &path);
    write_png(&path, 8, 8, BLUE);
    reload(&mut session, &path);
    assert_eq!(
        first_pixel(&session, &path),
        [255, 0, 0, 255],
        "waits (FR-009)"
    );
    session.handle(ClientMessage::PointerUp {
        x: 560.0,
        y: 560.0,
        snap: false,
        constrain: false,
        alt: false,
    });
    assert_eq!(first_pixel(&session, &path), [0, 0, 255, 255], "the latest");
}

#[test]
fn a_reload_waits_for_playback() {
    let (_dir, root, mut session) = {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("talk");
        let id = session_at(&root).current_scene().to_string();
        let scene = format!(
            r##"{{ "schema_version": 9, "id": "{id}",
  "elements": [ {{ "id": "img1", "kind": "image", "x": 0, "y": 0, "path": "a.png",
     "tracks": {{ "opacity": [
        {{ "seg": "s1", "at": 0, "v": 0, "ease": "linear" }},
        {{ "seg": "s1", "at": 5000, "v": 1, "ease": "linear" }} ] }} }} ] }}"##
        );
        fs::write(root.join("scenes/scene-1.json"), scene).unwrap();
        let session = session_at(&root);
        (dir, root, session)
    };
    let path = root.join("a.png");
    write_png(&path, 8, 8, RED);
    show(&mut session);
    session.handle(ClientMessage::Play);
    assert!(session.is_playing());
    write_png(&path, 8, 8, BLUE);
    reload(&mut session, &path);
    assert_eq!(first_pixel(&session, &path), [255, 0, 0, 255]);
    session.handle(ClientMessage::Play);
    assert!(!session.is_playing());
    assert_eq!(first_pixel(&session, &path), [0, 0, 255, 255]);
}

#[test]
fn an_image_with_no_size_takes_the_new_size_and_bound_elements_follow() {
    let elements = format!(
        r##"{}, {{ "id": "rect1", "kind": "rect",
            "x": 0, "y": 0, "w": 10, "h": 10, "fill": "#112233ff", "corner_radius": 0,
            "exprs": {{ "x": {{ "=": "ids.img1.right", "fallback": 8 }} }} }}"##,
        image_json("img1", "a.png", 0, None)
    );
    let (_dir, root, mut session) = project(&elements);
    let path = root.join("a.png");
    write_png(&path, 8, 8, RED);
    show(&mut session);
    assert_eq!(bounds(&session, "rect1").x, 8.0);
    write_png(&path, 40, 8, RED);
    reload(&mut session, &path);
    assert_eq!(bounds(&session, "img1").w, 40.0, "FR-005");
    assert_eq!(bounds(&session, "rect1").x, 40.0);
}

#[test]
fn undoing_other_edits_leaves_image_files_alone() {
    let (_dir, root, mut session) = project(&image_json("img1", "a.png", 0, None));
    let path = root.join("a.png");
    write_png(&path, 8, 8, RED);
    show(&mut session);
    draw(&mut session, 500.0, 500.0);
    write_png(&path, 8, 8, BLUE);
    reload(&mut session, &path);
    let bytes = fs::read(&path).unwrap();
    session.handle(ClientMessage::Undo);
    assert_eq!(fs::read(&path).unwrap(), bytes, "FR-008");
    assert_eq!(first_pixel(&session, &path), [0, 0, 255, 255]);
}

/// The image thumbnails the worker would send for the pending job.
fn image_thumbnails(
    session: &mut Session,
    worker: &mut ThumbnailWorker,
) -> Vec<(String, Option<String>)> {
    session
        .take_thumbnail_jobs(std::time::Instant::now() + Duration::from_secs(5))
        .iter()
        .flat_map(|job| worker.images(job))
        .map(|message| match message {
            ServerMessage::ImageThumbnail { path, png } => (path, png),
            other => panic!("unexpected {other:?}"),
        })
        .collect()
}

#[test]
fn each_image_file_has_one_thumbnail_renewed_when_it_reloads() {
    let elements = [
        image_json("img1", "a.png", 0, None),
        image_json("img2", "a.png", 100, None),
        image_json("img3", "gone.png", 200, None),
    ]
    .join(", ");
    let (_dir, root, _) = project(&elements);
    let path = root.join("a.png");
    write_png(&path, 8, 8, RED);
    let mut session = session_at(&root);
    let mut worker = ThumbnailWorker::default();

    let first = image_thumbnails(&mut session, &mut worker);
    let [(a, Some(red)), (gone, None)] = first.as_slice() else {
        panic!("one picture and one missing file, not {first:?}");
    };
    assert_eq!((a.as_str(), gone.as_str()), ("a.png", "gone.png"));

    write_png(&path, 8, 8, BLUE);
    reload(&mut session, &path);
    let second = image_thumbnails(&mut session, &mut worker);
    let [(a, Some(blue))] = second.as_slice() else {
        panic!("only the reloaded file, not {second:?}");
    };
    assert_eq!(a, "a.png");
    assert_ne!(blue, red);

    // A file that can no longer be read has no picture, though the canvas keeps the last one.
    fs::remove_file(&path).unwrap();
    reload(&mut session, &path);
    assert_eq!(
        image_thumbnails(&mut session, &mut worker),
        [("a.png".to_string(), None)]
    );

    // A new window needs them all.
    session.client_connected();
    assert_eq!(image_thumbnails(&mut session, &mut worker).len(), 2);
}
