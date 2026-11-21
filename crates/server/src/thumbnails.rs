//! Thumbnails of each segment's closing state, rendered in the background.

use crate::protocol::ServerMessage;
use crate::session::Session;
use ff2_core::{ResolvedScene, SceneId, SegmentId, Settings};
use ff2_raster::{RenderContext, thumbnail::thumbnail_png};
use std::collections::HashMap;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// Edits are this far apart before thumbnails are brought up to date.
const QUIET: Duration = Duration::from_millis(250);
/// Device pixels across: the design's 72 pixels, at twice the density.
const WIDTH: u32 = 144;

pub struct ThumbnailJob {
    context: Arc<RenderContext>,
    scene: SceneId,
    segment: SegmentId,
    resolved: ResolvedScene,
    settings: Settings,
}

#[derive(Default)]
pub(crate) struct Thumbnails {
    due: Option<Instant>,
    /// What each segment's thumbnail last showed.
    shown: HashMap<SegmentId, ResolvedScene>,
}

impl Session {
    /// Asks for thumbnails to be checked once editing pauses.
    pub(crate) fn thumbnails_changed(&mut self) {
        self.thumbnails.due = Some(Instant::now() + QUIET);
    }

    /// Forgets what was sent, for a new window or another scene.
    pub(crate) fn thumbnails_reset(&mut self) {
        self.thumbnails.shown.clear();
        self.thumbnails_changed();
    }

    pub(crate) fn thumbnail_deadline(&self) -> Option<Instant> {
        self.thumbnails.due.filter(|_| !self.timeline.is_playing())
    }

    /// The thumbnails that differ from what the window has, once they are due.
    pub fn take_thumbnail_jobs(&mut self, now: Instant) -> Vec<ThumbnailJob> {
        if self.timeline.is_playing() || self.thumbnails.due.is_none_or(|due| now < due) {
            return Vec::new();
        }
        self.thumbnails.due = None;
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let settings = self.document.settings();
        let durations = scene.durations();
        let mut jobs = Vec::new();
        for (index, segment) in scene.segments().iter().enumerate() {
            let closing = f64::from(durations[index]);
            let resolved = ff2_core::evaluate_with(
                scene,
                settings,
                index,
                closing,
                &*self.context,
                &self.calls_for(scene.id()),
                &self.document.place_for(scene),
            );
            if self.thumbnails.shown.get(segment.id()) == Some(&resolved) {
                continue;
            }
            self.thumbnails
                .shown
                .insert(segment.id().clone(), resolved.clone());
            jobs.push(ThumbnailJob {
                context: self.context.clone(),
                scene: scene.id().clone(),
                segment: segment.id().clone(),
                resolved,
                settings: settings.clone(),
            });
        }
        jobs
    }
}

/// Starts the worker. A separate thread, so thumbnails never delay the canvas.
pub fn spawn(deliver: impl Fn(ServerMessage) + Send + 'static) -> mpsc::Sender<ThumbnailJob> {
    let (sender, receiver) = mpsc::channel::<ThumbnailJob>();
    std::thread::spawn(move || {
        while let Ok(job) = receiver.recv() {
            let png = thumbnail_png(&job.context, &job.resolved, &job.settings, WIDTH);
            deliver(ServerMessage::Thumbnail {
                scene: job.scene.to_string(),
                segment: job.segment.to_string(),
                png,
            });
        }
    });
    sender
}
