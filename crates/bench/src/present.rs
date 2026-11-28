//! The present window's playback (feature 013, SC-004): the 005 playback slide played
//! through a `PresentSession` at 1920×1080, in real time, rendering and encoding every
//! frame as the server does. Browser painting is not included; the drag benchmark puts
//! it at a few milliseconds for a changed area.

use fairyflow_core::{Document, Settings};
use fairyflow_raster::RenderContext;
use fairyflow_server::present::PresentSession;
use fairyflow_server::present_protocol::{PresentClientMessage, PresentStart};
use fairyflow_server::render_worker::render_frame;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

const WIDTH: f64 = 1920.0;
const SEGMENT_MS: f64 = 3000.0;
const RUNS: usize = 5;

use crate::percentile;

/// Runs the benchmark and returns its report as JSON.
pub fn run(fixtures: PathBuf) -> serde_json::Value {
    let context = Arc::new(RenderContext::new(&[fixtures.join("fonts")], false));
    let mut settings = Settings::default();
    for (style, font) in [("text", "DejaVu Sans"), ("code", "DejaVu Sans Mono")] {
        if let Some((_, found)) = settings.styles.iter_mut().find(|(n, _)| n == style) {
            found.props.font = Some(font.to_string());
        }
    }
    let scene = crate::playback::scene(&fixtures);
    let id = scene.id().clone();
    let document = Document::new(settings, vec![scene]).expect("the slide is valid");
    let expected = (SEGMENT_MS / 1000.0 * 30.0).round() as usize;

    let mut shown_fractions = Vec::new();
    let mut overruns = Vec::new();
    let mut frame_times = Vec::new();
    let mut full_frame_ms = Vec::new();
    for _ in 0..RUNS {
        let mut present = PresentSession::default();
        present.start(&document, PresentStart::Scene, &id, 0);
        present.connected();
        let now = Instant::now();
        present.handle(
            &document,
            PresentClientMessage::Viewport {
                width: WIDTH,
                height: 1080.0,
                dpr: 1.0,
            },
            now,
        );
        // The first, whole frame, as on opening the window.
        if let Some(job) = present.next_render(&document, &context, &|_| {
            fairyflow_server::baking::CallsNow::Nothing
        }) {
            let start = Instant::now();
            std::hint::black_box(render_frame(&job));
            full_frame_ms.push(start.elapsed().as_secs_f64() * 1000.0);
            present.handle(
                &document,
                PresentClientMessage::FrameAck { seq: job.seq },
                Instant::now(),
            );
        }
        let started = Instant::now();
        present.next(&document, started);
        let mut frames = 0usize;
        while present.is_playing() {
            if let Some(deadline) = present.deadline() {
                let now = Instant::now();
                if deadline > now {
                    std::thread::sleep(deadline - now);
                }
            }
            present.tick(&document, Instant::now());
            if let Some(job) = present.next_render(&document, &context, &|_| {
                fairyflow_server::baking::CallsNow::Nothing
            }) {
                let start = Instant::now();
                std::hint::black_box(render_frame(&job));
                frame_times.push(start.elapsed().as_secs_f64() * 1000.0);
                frames += 1;
                present.handle(
                    &document,
                    PresentClientMessage::FrameAck { seq: job.seq },
                    Instant::now(),
                );
            }
            if started.elapsed() > Duration::from_secs(10) {
                break;
            }
        }
        let elapsed = started.elapsed().as_secs_f64() * 1000.0;
        shown_fractions.push((frames as f64 / expected as f64).min(1.0));
        overruns.push(elapsed - SEGMENT_MS);
    }
    frame_times.sort_by(f64::total_cmp);
    let worst_shown = shown_fractions.iter().copied().fold(1.0, f64::min);
    let worst_overrun = overruns.iter().copied().fold(f64::MIN, f64::max);
    serde_json::json!({
        "size": [1920, 1080],
        "runs": RUNS,
        "expected_frames": expected,
        "fraction_shown_per_run": shown_fractions,
        "overrun_ms_per_run": overruns,
        "frame_render_p50_ms": percentile(&frame_times, 0.5),
        "frame_render_p95_ms": percentile(&frame_times, 0.95),
        "full_frame_ms": full_frame_ms,
        "gate": {
            "fraction_shown_at_least": 0.95,
            "overrun_below_ms": 100.0,
            "passed": worst_shown >= 0.95 && worst_overrun < 100.0,
        },
    })
}
