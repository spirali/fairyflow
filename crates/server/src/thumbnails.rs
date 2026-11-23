//! Thumbnails of each segment's closing state, rendered in the background.

use crate::protocol::ServerMessage;
use crate::session::Session;
use ff2_core::{Calls, Place, ResolvedScene, Scene, SceneId, SegmentId, Settings};
use ff2_raster::{RenderContext, thumbnail::thumbnail_png};
use std::collections::HashMap;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// Edits are this far apart before thumbnails are brought up to date.
const QUIET: Duration = Duration::from_millis(250);
/// Device pixels across: the design's 72 pixels, at twice the density.
const WIDTH: u32 = 144;

/// What the worker needs to bring every segment's thumbnail of one scene up to date. Evaluated
/// and compared there, so thumbnails never delay input or frames (feature 024, FR-008).
pub struct ThumbnailJob {
    context: Arc<RenderContext>,
    scene: Scene,
    settings: Arc<Settings>,
    calls: Arc<dyn Calls + Send + Sync>,
    place: Place,
    /// Forget what was sent: a new window, another scene, or new pixels in an image.
    reset: bool,
}

#[derive(Default)]
pub(crate) struct Thumbnails {
    due: Option<Instant>,
    reset: bool,
}

/// The worker's side: what each segment's thumbnail last showed.
#[derive(Default)]
pub struct ThumbnailWorker {
    shown: HashMap<(SceneId, SegmentId), ResolvedScene>,
}

impl ThumbnailWorker {
    /// Evaluates each segment's closing state and returns those that differ from what was sent.
    pub fn changed(&mut self, job: &ThumbnailJob) -> Vec<(SegmentId, ResolvedScene)> {
        if job.reset {
            self.shown.clear();
        }
        let scene = &job.scene;
        let durations = scene.durations();
        let mut changed = Vec::new();
        for (index, segment) in scene.segments().iter().enumerate() {
            let resolved = ff2_core::evaluate_with(
                scene,
                &job.settings,
                index,
                f64::from(durations[index]),
                &*job.context,
                &*job.calls,
                &job.place,
            );
            let key = (scene.id().clone(), segment.id().clone());
            if self.shown.get(&key) == Some(&resolved) {
                continue;
            }
            self.shown.insert(key, resolved.clone());
            changed.push((segment.id().clone(), resolved));
        }
        changed
    }
}

impl Session {
    /// Asks for thumbnails to be checked once editing pauses.
    pub(crate) fn thumbnails_changed(&mut self) {
        self.thumbnails.due = Some(Instant::now() + QUIET);
    }

    /// Forgets what was sent, for a new window or another scene.
    pub(crate) fn thumbnails_reset(&mut self) {
        self.thumbnails.reset = true;
        self.thumbnails_changed();
    }

    pub(crate) fn thumbnail_deadline(&self) -> Option<Instant> {
        self.thumbnails.due.filter(|_| !self.timeline.is_playing())
    }

    /// The work of bringing thumbnails up to date, once it is due: at most one job.
    pub fn take_thumbnail_jobs(&mut self, now: Instant) -> Vec<ThumbnailJob> {
        if self.timeline.is_playing() || self.thumbnails.due.is_none_or(|due| now < due) {
            return Vec::new();
        }
        self.thumbnails.due = None;
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        vec![ThumbnailJob {
            context: self.context.clone(),
            scene: scene.clone(),
            settings: self.document.shared_settings(),
            calls: self.calls.clone(),
            place: self.document.place_for(scene),
            reset: std::mem::take(&mut self.thumbnails.reset),
        }]
    }
}

/// Starts the worker. A separate thread, so thumbnails never delay the canvas.
pub fn spawn(deliver: impl Fn(ServerMessage) + Send + 'static) -> mpsc::Sender<ThumbnailJob> {
    let (sender, receiver) = mpsc::channel::<ThumbnailJob>();
    std::thread::spawn(move || {
        let mut worker = ThumbnailWorker::default();
        while let Ok(job) = receiver.recv() {
            for (segment, resolved) in worker.changed(&job) {
                let png = thumbnail_png(&job.context, &resolved, &job.settings, WIDTH);
                deliver(ServerMessage::Thumbnail {
                    scene: job.scene.id().to_string(),
                    segment: segment.to_string(),
                    png,
                });
            }
        }
    });
    sender
}
