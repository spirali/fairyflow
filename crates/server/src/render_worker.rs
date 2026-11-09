//! Renders frames on a dedicated thread.

use ff2_core::{ResolvedScene, Settings};
use ff2_raster::{Region, RenderContext, frame_size, render};
use std::sync::{Arc, mpsc};

pub struct RenderJob {
    pub context: Arc<RenderContext>,
    pub seq: u32,
    pub resolved: ResolvedScene,
    pub settings: Settings,
    pub target_width: u32,
    /// `None` renders the whole frame.
    pub region: Option<Region>,
}

/// Encodes a frame as the binary message in the connection contract.
pub fn render_frame(job: &RenderJob) -> Vec<u8> {
    let pixmap = render(
        &job.context,
        &job.resolved,
        &job.settings,
        job.target_width,
        job.region,
    );
    let (x, y) = job.region.map_or((0, 0), |r| (r.x, r.y));
    let mut bytes = Vec::with_capacity(20 + pixmap.data().len());
    for value in [job.seq, x, y, pixmap.width(), pixmap.height()] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(pixmap.data());
    bytes
}

/// Starts the worker. Each job's encoded frame is passed to `deliver`.
pub fn spawn(deliver: impl Fn(Vec<u8>) + Send + 'static) -> mpsc::Sender<RenderJob> {
    let (sender, receiver) = mpsc::channel::<RenderJob>();
    std::thread::spawn(move || {
        while let Ok(job) = receiver.recv() {
            debug_assert!(frame_size(&job.settings, job.target_width).0 == job.target_width);
            deliver(render_frame(&job));
        }
    });
    sender
}
