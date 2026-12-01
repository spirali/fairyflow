//! M0 drag benchmark. Serves a page that simulates a drag and measures the time
//! from a pointer move to the matching frame on screen.
//!
//! `cargo run --release -p fairyflow-bench [-- --out <file.json>] [--dirty]`
//!
//! `--slide500 [--compare <before.json>]` runs the editor interactions on a 500-element slide
//! (feature 024).
//!
//! `--player [--twin] [--paced]` plays the feature 005 playback slide through the native player's
//! drawing, without windows (feature 014). With `--paced` it draws one frame each 1/60 s, as a
//! window does, instead of back to back; idle cores between frames change the timings.
//!
//! `--encode` times drawing a 1920-pixel frame against encoding it as the browser's messages.
//!
//! `--substitutions` times evaluating and preparing 300 texts with `{expression}` groups.
//!
//! `--export` times the package and PDF export of a 30-scene talk, and the player's start on
//! the package (feature 014).
//!
//! `--math` times a frame of 30 formulas against one of 30 texts of the same sizes while one is
//! dragged (feature 031, SC-003), and fails when the formulas are over 10% slower.
//!
//! With `--dirty`, each frame after the first re-renders and sends only the
//! region that changed.
//!
//! Set `FAIRYFLOW_BENCH_BROWSER` to the browser command. By default it uses `chromium`
//! under Wayland with a throwaway profile.

mod arrows;
mod components;
mod encode;
mod export;
mod expressions;
mod layout;
mod math;
mod playback;
mod player;
mod present;
mod reload;
mod slide;
mod slide500;
mod substitutions;

use anyhow::{Context, Result};
use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::{Html, IntoResponse};
use axum::routing::get;
use fairyflow_raster::{RasterRenderer, Region, RenderContext};
use serde_json::{Value, json};
use slide::{SLIDE_WIDTH, changed_region, fixtures, slide};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc as std_mpsc;
use std::time::Instant;
use tokio::sync::{mpsc, oneshot};

const PAGE: &str = include_str!("../web/index.html");
const GATE_WIDTH: u64 = 1280;
const GATE_MS: f64 = 30.0;
const GATE_FRACTION: f64 = 0.95;

struct RenderRequest {
    seq: u32,
    width: u32,
    height: u32,
}

struct RenderedFrame {
    bytes: Vec<u8>,
    render_ms: f64,
}

#[derive(Clone)]
struct App {
    results: mpsc::Sender<Value>,
    requests: std_mpsc::Sender<(RenderRequest, mpsc::Sender<RenderedFrame>)>,
}

/// Renders on a dedicated thread. The socket task sends at most one request at
/// a time, so this queue never grows.
fn spawn_render_worker(
    dirty: bool,
) -> std_mpsc::Sender<(RenderRequest, mpsc::Sender<RenderedFrame>)> {
    let (sender, receiver) = std_mpsc::channel::<(RenderRequest, mpsc::Sender<RenderedFrame>)>();
    std::thread::spawn(move || {
        let context = RenderContext::new(&[fixtures().join("fonts")], false);
        // Previous frame's sequence for the current size; a new size starts full.
        let mut previous: Option<(u32, u32)> = None;
        while let Ok((request, reply)) = receiver.recv() {
            let start = Instant::now();
            let scale = request.width as f32 / SLIDE_WIDTH as f32;
            let full = Region {
                x: 0,
                y: 0,
                width: request.width,
                height: request.height,
            };
            let region = match previous {
                Some((width, seq)) if dirty && width == request.width => {
                    changed_region(seq, request.seq, scale, full)
                }
                _ => full,
            };
            previous = Some((request.width, request.seq));
            let renderer = RasterRenderer { context: &context };
            let pixmap = renderer.render_region(&slide(&context, request.seq), scale, region);
            let mut bytes = Vec::with_capacity(20 + pixmap.data().len());
            bytes.extend_from_slice(&request.seq.to_le_bytes());
            bytes.extend_from_slice(&region.x.to_le_bytes());
            bytes.extend_from_slice(&region.y.to_le_bytes());
            bytes.extend_from_slice(&pixmap.width().to_le_bytes());
            bytes.extend_from_slice(&pixmap.height().to_le_bytes());
            bytes.extend_from_slice(pixmap.data());
            let render_ms = start.elapsed().as_secs_f64() * 1000.0;
            let _ = reply.blocking_send(RenderedFrame { bytes, render_ms });
        }
    });
    sender
}

async fn socket(upgrade: WebSocketUpgrade, State(app): State<App>) -> impl IntoResponse {
    upgrade
        .max_message_size(64 * 1024 * 1024)
        .on_upgrade(move |socket| run_socket(socket, app))
}

async fn run_socket(mut socket: WebSocket, app: App) {
    let (frame_tx, mut frame_rx) = mpsc::channel::<RenderedFrame>(1);
    let (mut width, mut height) = (0, 0);
    let (mut latest, mut last_requested) = (0u32, 0u32);
    let mut in_flight = false;
    let mut render_times: Vec<f64> = Vec::new();

    let mut send_next = |in_flight: &mut bool, latest: u32, width, height| {
        if !*in_flight && latest != last_requested && width > 0 {
            last_requested = latest;
            *in_flight = true;
            let request = RenderRequest {
                seq: latest,
                width,
                height,
            };
            app.requests
                .send((request, frame_tx.clone()))
                .expect("render worker stopped");
        }
    };

    loop {
        tokio::select! {
            Some(frame) = frame_rx.recv() => {
                render_times.push(frame.render_ms);
                if socket.send(Message::Binary(frame.bytes.into())).await.is_err() {
                    return;
                }
            }
            message = socket.recv() => {
                let Some(Ok(message)) = message else { return };
                let Message::Text(text) = message else { continue };
                let value: Value = serde_json::from_str(&text).expect("valid page message");
                match value["type"].as_str() {
                    Some("config") => {
                        width = value["width"].as_u64().expect("width") as u32;
                        height = value["height"].as_u64().expect("height") as u32;
                        render_times.clear();
                    }
                    Some("move") => {
                        latest = value["seq"].as_u64().expect("seq") as u32;
                        send_next(&mut in_flight, latest, width, height);
                    }
                    Some("frame_ack") => {
                        in_flight = false;
                        send_next(&mut in_flight, latest, width, height);
                    }
                    Some("run_result") => {
                        let mut result = value["result"].clone();
                        result["server_render_ms"] = summary(&mut render_times);
                        render_times.clear();
                        app.results.send(result).await.expect("collector stopped");
                    }
                    Some("done") => {
                        app.results.send(Value::Null).await.expect("collector stopped");
                        return;
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Nearest-rank percentile of sorted values, the one every benchmark reports (feature 024).
pub(crate) fn percentile(sorted: &[f64], fraction: f64) -> f64 {
    let index = ((sorted.len() as f64 * fraction).ceil() as usize).saturating_sub(1);
    sorted[index.min(sorted.len() - 1)]
}

fn summary(values: &mut [f64]) -> Value {
    values.sort_by(f64::total_cmp);
    if values.is_empty() {
        return json!({ "frames": 0 });
    }
    json!({
        "frames": values.len(),
        "p50": percentile(values, 0.5),
        "p95": percentile(values, 0.95),
        "max": values[values.len() - 1],
    })
}

fn open_browser(url: &str) -> Result<Child> {
    let child = if let Ok(command) = std::env::var("FAIRYFLOW_BENCH_BROWSER") {
        let mut parts = command.split_whitespace();
        let program = parts.next().context("FAIRYFLOW_BENCH_BROWSER is empty")?;
        Command::new(program).args(parts).arg(url).spawn()?
    } else {
        // The profile must be under the home folder for the snap build to reach it.
        let profile = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/bench-profile");
        Command::new("chromium")
            .arg("--ozone-platform=wayland")
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg("--no-first-run")
            .arg("--disable-background-timer-throttling")
            .arg("--disable-renderer-backgrounding")
            .arg(format!("--app={url}"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("cannot start chromium; set FAIRYFLOW_BENCH_BROWSER")?
    };
    Ok(child)
}

fn gate_passed(runs: &[Value]) -> bool {
    runs.iter().any(|run| {
        run["width"].as_u64() == Some(GATE_WIDTH)
            && run["move_to_animation_frame_ms"]["fraction_under_30ms"]
                .as_f64()
                .is_some_and(|f| f >= GATE_FRACTION)
    })
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--math") {
        let report = math::run(&fixtures().canonicalize()?);
        println!("{report:#}");
        if let Some(path) = args
            .iter()
            .position(|a| a == "--out")
            .and_then(|i| args.get(i + 1))
        {
            std::fs::write(path, format!("{report:#}\n"))?;
        }
        if report["pass"] != true {
            std::process::exit(1);
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--reload") {
        let report = reload::run();
        println!("{report:#}");
        if let Some(path) = args
            .iter()
            .position(|a| a == "--out")
            .and_then(|i| args.get(i + 1))
        {
            std::fs::write(path, format!("{report:#}\n"))?;
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--components") {
        let report = components::run();
        println!("{report:#}");
        if let Some(path) = args
            .iter()
            .position(|a| a == "--out")
            .and_then(|i| args.get(i + 1))
        {
            std::fs::write(path, format!("{report:#}\n"))?;
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--encode") {
        let report = encode::run(&fixtures().canonicalize()?);
        println!("{report:#}");
        if let Some(path) = args
            .iter()
            .position(|a| a == "--out")
            .and_then(|i| args.get(i + 1))
        {
            std::fs::write(path, format!("{report:#}\n"))?;
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--substitutions") {
        let report = substitutions::run();
        println!("{report:#}");
        if let Some(path) = args
            .iter()
            .position(|a| a == "--out")
            .and_then(|i| args.get(i + 1))
        {
            std::fs::write(path, format!("{report:#}\n"))?;
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--expressions") {
        let report = expressions::run();
        println!("{report:#}");
        if let Some(path) = args
            .iter()
            .position(|a| a == "--out")
            .and_then(|i| args.get(i + 1))
        {
            std::fs::write(path, format!("{report:#}\n"))?;
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--layout") {
        let report = layout::run();
        println!("{report:#}");
        if let Some(path) = args
            .iter()
            .position(|a| a == "--out")
            .and_then(|i| args.get(i + 1))
        {
            std::fs::write(path, format!("{report:#}\n"))?;
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--arrows") {
        let report = arrows::run();
        println!("{report:#}");
        if let Some(path) = args
            .iter()
            .position(|a| a == "--out")
            .and_then(|i| args.get(i + 1))
        {
            std::fs::write(path, format!("{report:#}\n"))?;
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--present") {
        let report = present::run(fixtures());
        println!("{report:#}");
        if let Some(path) = args
            .iter()
            .position(|a| a == "--out")
            .and_then(|i| args.get(i + 1))
        {
            std::fs::write(path, format!("{report:#}\n"))?;
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--slide500") {
        let report = slide500::run(&fixtures());
        let report = match args
            .iter()
            .position(|a| a == "--compare")
            .and_then(|i| args.get(i + 1))
        {
            Some(before) => {
                let before: Value = serde_json::from_str(&std::fs::read_to_string(before)?)?;
                json!({ "report": report, "compare": slide500::compare(&before, &report) })
            }
            None => report,
        };
        println!("{report:#}");
        if let Some(path) = args
            .iter()
            .position(|a| a == "--out")
            .and_then(|i| args.get(i + 1))
        {
            std::fs::write(path, format!("{report:#}\n"))?;
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--player") {
        let report = player::run(
            &fixtures(),
            args.iter().any(|a| a == "--twin"),
            args.iter().any(|a| a == "--paced"),
        )?;
        println!("{report:#}");
        if let Some(path) = args
            .iter()
            .position(|a| a == "--out")
            .and_then(|i| args.get(i + 1))
        {
            std::fs::write(path, format!("{report:#}\n"))?;
        }
        println!(
            "GATE {}",
            if report["gate"]["passed"] == true {
                "PASS"
            } else {
                "FAIL"
            }
        );
        return Ok(());
    }
    if args.iter().any(|a| a == "--export") {
        let report = export::run(&fixtures())?;
        println!("{report:#}");
        if let Some(path) = args
            .iter()
            .position(|a| a == "--out")
            .and_then(|i| args.get(i + 1))
        {
            std::fs::write(path, format!("{report:#}\n"))?;
        }
        println!(
            "GATE {}",
            if report["gate"]["passed"] == true {
                "PASS"
            } else {
                "FAIL"
            }
        );
        return Ok(());
    }
    if args.iter().any(|a| a == "--playback") {
        let report = playback::run(fixtures());
        println!("{report:#}");
        if let Some(path) = args
            .iter()
            .position(|a| a == "--out")
            .and_then(|i| args.get(i + 1))
        {
            std::fs::write(path, format!("{report:#}\n"))?;
        }
        return Ok(());
    }
    let out = args
        .iter()
        .position(|a| a == "--out")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);

    let (results, mut received) = mpsc::channel(16);
    let app = App {
        results,
        requests: spawn_render_worker(args.iter().any(|a| a == "--dirty")),
    };
    let router = Router::new()
        .route("/", get(|| async { Html(PAGE) }))
        .route("/ws", get(socket))
        .with_state(app);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    let url = format!("http://{}/", listener.local_addr()?);
    let (stop, stopped) = oneshot::channel::<()>();
    let server = tokio::spawn(async move {
        axum::serve(listener, router)
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .await
    });

    eprintln!("benchmark at {url}; keep the window visible");
    let mut browser = open_browser(&url)?;

    let mut runs = Vec::new();
    while let Some(result) = received.recv().await {
        if result.is_null() {
            break;
        }
        runs.push(result);
    }
    let _ = browser.kill();
    let _ = browser.wait();
    let _ = stop.send(());
    let _ = server.await;

    let report = json!({
        "gate": {
            "width": GATE_WIDTH,
            "under_ms": GATE_MS,
            "fraction": GATE_FRACTION,
            "passed": gate_passed(&runs),
        },
        "runs": runs,
    });
    let text = serde_json::to_string_pretty(&report)?;
    println!("{text}");
    if let Some(out) = out {
        std::fs::write(&out, format!("{text}\n"))?;
    }
    println!("GATE {}", if gate_passed(&runs) { "PASS" } else { "FAIL" });
    Ok(())
}
