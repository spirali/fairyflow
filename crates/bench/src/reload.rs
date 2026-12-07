//! How long a saved drawing takes to reach the slide (SC-001): from the moment
//! the file is completely written, through the watcher, the reload worker, the
//! session and the renderer, as the editor runs them.

use fairyflow_assets::kra_write::write_drawing;
use fairyflow_server::image_reload::{self, Request};
use fairyflow_server::protocol::ClientMessage;
use fairyflow_server::render_worker::render_frame;
use fairyflow_server::session::Session;
use image::{Rgba, RgbaImage};
use std::io::{Cursor, Read, Write};
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const SAVES: usize = 10;
const WIDTH: u32 = 3840;
const HEIGHT: u32 = 2160;
const GOAL_MS: f64 = 2000.0;

/// A default-size drawing as Krita saves it, with a painted merged image.
fn saved_drawing(shade: u8) -> Vec<u8> {
    // About a third painted with noisy color, so the merged image is several
    // megabytes, like a real painting, rather than compressing to nothing.
    let mut seed: u32 = 0x9e37_79b9 ^ u32::from(shade);
    let painted = RgbaImage::from_fn(WIDTH, HEIGHT, |x, y| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let noise = (seed >> 24) as u8;
        let stroke = (x / 9 + y / 13) % 3 == 0;
        if stroke {
            Rgba([shade ^ noise, (x % 256) as u8 ^ noise, (y % 256) as u8, 255])
        } else {
            Rgba([0, 0, 0, 0])
        }
    });
    let mut merged = Vec::new();
    painted
        .write_to(&mut Cursor::new(&mut merged), image::ImageFormat::Png)
        .unwrap();
    let new = write_drawing(WIDTH, HEIGHT).unwrap();
    let mut archive = zip::ZipArchive::new(Cursor::new(&new)).unwrap();
    let mut out = Vec::new();
    let mut zip = zip::ZipWriter::new(Cursor::new(&mut out));
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).unwrap();
        let name = file.name().unwrap().to_string();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        if name == "mergedimage.png" {
            data = merged.clone();
        }
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&data).unwrap();
    }
    zip.finish().unwrap();
    out
}

fn save_like_krita(path: &Path, bytes: &[u8]) {
    let temporary = path.with_extension("kra.saving");
    std::fs::write(&temporary, bytes).unwrap();
    std::fs::rename(&temporary, path).unwrap();
}

pub fn run() -> serde_json::Value {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let project = fairyflow_project::open_or_create(&root).unwrap();
    let mut session = Session::new(project);
    session.client_connected();
    session.handle(ClientMessage::Viewport {
        width: 1280.0,
        height: 720.0,
        dpr: 1.0,
    });
    session.launcher_mut().search_path = Some(dir.path().join("no-programs").into_os_string());
    // The largest common case: a drawing the size of the slide.
    session.handle(ClientMessage::NewDrawing {
        name: Some("bench".to_string()),
        w: 1920.0,
        h: 1080.0,
    });
    let file = root.join("assets/bench.kra");
    let full =
        fairyflow_raster::image_cache::image_file(&session.render_context(), "assets/bench.kra");

    let (changed_tx, changed) = mpsc::channel();
    let mut watcher = fairyflow_project::watcher::ImageWatcher::new(move |paths| {
        let _ = changed_tx.send(paths);
    })
    .unwrap();
    watcher.set_files(&session.watched_paths());
    let (loaded_tx, loaded) = mpsc::channel();
    let worker = image_reload::spawn(move |batch| {
        let _ = loaded_tx.send(batch);
    });
    let drawings: Vec<Vec<u8>> = (0..SAVES).map(|i| saved_drawing((i * 20) as u8)).collect();
    std::thread::sleep(Duration::from_millis(200));

    let mut times = Vec::new();
    for bytes in &drawings {
        if let Some(job) = session.next_render() {
            render_frame(&job);
            session.handle(ClientMessage::FrameAck { seq: job.seq });
        }
        save_like_krita(&file, bytes);
        let written = Instant::now();
        let paths = changed
            .recv_timeout(Duration::from_secs(10))
            .expect("a change");
        worker
            .send(Request {
                paths,
                context: session.render_context(),
            })
            .unwrap();
        let batch = loaded
            .recv_timeout(Duration::from_secs(10))
            .expect("a reload");
        assert!(batch.iter().all(|l| l.path == full && l.result.is_ok()));
        session.images_loaded(batch);
        let job = session.next_render().expect("a frame with the new image");
        render_frame(&job);
        session.handle(ClientMessage::FrameAck { seq: job.seq });
        times.push(written.elapsed().as_secs_f64() * 1000.0);
        std::thread::sleep(Duration::from_millis(400));
    }
    times.sort_by(f64::total_cmp);
    serde_json::json!({
        "saves": SAVES,
        "file_pixels": [WIDTH, HEIGHT],
        "file_bytes": drawings[0].len(),
        "save_to_frame_p50_ms": times[SAVES / 2],
        "save_to_frame_max_ms": times[SAVES - 1],
        "goal_ms": GOAL_MS,
        "within_goal": times[SAVES - 1] <= GOAL_MS,
    })
}
