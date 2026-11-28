//! Renders frames on a dedicated thread.

use fairyflow_core::{ResolvedScene, Settings};
use fairyflow_raster::{Region, RenderContext, frame_size, render_regions};
use std::sync::{Arc, mpsc};

pub struct RenderJob {
    pub context: Arc<RenderContext>,
    pub seq: u32,
    pub resolved: Arc<ResolvedScene>,
    pub settings: Arc<Settings>,
    pub target_width: u32,
    /// The rectangles to redraw. `None` renders the whole frame.
    pub regions: Option<Vec<Region>>,
}

/// Encodes a frame as binary messages, one per rectangle. The last value of
/// each header says how many are still to come for this frame.
pub fn render_frame(job: &RenderJob) -> Vec<Vec<u8>> {
    let regions: Vec<Option<Region>> = match &job.regions {
        Some(regions) if !regions.is_empty() => regions.iter().copied().map(Some).collect(),
        _ => vec![None],
    };
    let count = regions.len() as u32;
    let pixmaps = render_regions(
        &job.context,
        &job.resolved,
        &job.settings,
        job.target_width,
        &regions,
    );
    regions
        .into_iter()
        .zip(pixmaps)
        .enumerate()
        .map(|(index, (region, pixmap))| {
            let (x, y) = region.map_or((0, 0), |r| (r.x, r.y));
            let remaining = count - 1 - index as u32;
            let mut bytes = Vec::with_capacity(24 + pixmap.data().len());
            for value in [job.seq, x, y, pixmap.width(), pixmap.height(), remaining] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            bytes.extend_from_slice(pixmap.data());
            bytes
        })
        .collect()
}

/// Starts the worker. Each job's encoded frame is passed to `deliver`.
pub fn spawn(deliver: impl Fn(Vec<u8>) + Send + 'static) -> mpsc::Sender<RenderJob> {
    let (sender, receiver) = mpsc::channel::<RenderJob>();
    std::thread::spawn(move || {
        while let Ok(job) = receiver.recv() {
            debug_assert!(frame_size(&job.settings, job.target_width).0 == job.target_width);
            for message in render_frame(&job) {
                deliver(message);
            }
        }
    });
    sender
}
