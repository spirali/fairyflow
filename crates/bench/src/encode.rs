//! What the editor's render worker spends on one frame of the playback slide at 1920 pixels
//! across: the whole frame, and one region of a quarter of it, each as drawing alone
//! (`render_regions`) and as the messages the browser is sent (`render_frame`). The difference
//! is the cost of encoding the pixels.

use crate::{percentile, playback};
use fairyflow_core::{Settings, evaluate};
use fairyflow_raster::{Region, RenderContext, render_regions};
use fairyflow_server::render_worker::{RenderJob, render_frame};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

const WIDTH: u32 = 1920;
const ROUNDS: usize = 60;

fn stats(mut values: Vec<f64>) -> Value {
    values.sort_by(f64::total_cmp);
    json!({
        "count": values.len(),
        "median": percentile(&values, 0.5),
        "p95": percentile(&values, 0.95),
    })
}

fn time(mut work: impl FnMut()) -> Value {
    work();
    stats(
        (0..ROUNDS)
            .map(|_| {
                let start = Instant::now();
                work();
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect(),
    )
}

pub fn run(fixtures: &Path) -> Value {
    let context = Arc::new(RenderContext::new(&[fixtures.join("fonts")], false));
    let settings = Arc::new(Settings::default());
    let scene = playback::scene(fixtures);
    let resolved = Arc::new(evaluate(&scene, &settings, 0, 1500.0, &*context));
    let quarter = Region {
        x: 240,
        y: 135,
        width: 960,
        height: 540,
    };
    let mut report = json!({ "width": WIDTH });
    for (name, region) in [("whole", None), ("quarter", Some(quarter))] {
        let regions = vec![region];
        let draw = time(|| {
            std::hint::black_box(render_regions(
                &context, &resolved, &settings, WIDTH, &regions,
            ));
        });
        let job = RenderJob {
            context: context.clone(),
            seq: 1,
            resolved: resolved.clone(),
            settings: settings.clone(),
            target_width: WIDTH,
            regions: region.map(|r| vec![r]),
        };
        let encode = time(|| {
            std::hint::black_box(render_frame(&job));
        });
        report[name] = json!({ "render_regions_ms": draw, "render_frame_ms": encode });
    }
    report
}
