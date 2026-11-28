//! Renders frames on a dedicated thread.

use fairyflow_core::{ResolvedScene, Settings};
use fairyflow_raster::{Region, RenderContext, frame_size, region_or_frame, render_regions_into};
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

/// The bytes before each message's pixels: six little-endian `u32`s.
const HEADER_BYTES: usize = 24;

/// Encodes a frame as binary messages, one per rectangle. The last value of
/// each header says how many are still to come for this frame. Each rectangle is drawn
/// straight into its message, after the header, so its pixels are never copied.
pub fn render_frame(job: &RenderJob) -> Vec<Vec<u8>> {
    let regions: Vec<Option<Region>> = match &job.regions {
        Some(regions) if !regions.is_empty() => regions.iter().copied().map(Some).collect(),
        _ => vec![None],
    };
    let count = regions.len() as u32;
    let mut messages: Vec<Vec<u8>> = regions
        .iter()
        .enumerate()
        .map(|(index, region)| {
            let area = region_or_frame(&job.settings, job.target_width, *region);
            let (width, height) = (area.width.max(1), area.height.max(1));
            let (x, y) = region.map_or((0, 0), |r| (r.x, r.y));
            let remaining = count - 1 - index as u32;
            let mut bytes = vec![0; HEADER_BYTES + width as usize * height as usize * 4];
            let header = [job.seq, x, y, width, height, remaining];
            for (slot, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(header) {
                *slot = value.to_le_bytes();
            }
            bytes
        })
        .collect();
    let mut targets: Vec<&mut [u8]> = messages
        .iter_mut()
        .map(|bytes| &mut bytes[HEADER_BYTES..])
        .collect();
    render_regions_into(
        &job.context,
        &job.resolved,
        &job.settings,
        job.target_width,
        &regions,
        &mut targets,
    );
    messages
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
