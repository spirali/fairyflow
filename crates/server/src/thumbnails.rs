//! Thumbnails of each segment's closing state, and of each image file in use (feature 026),
//! rendered in the background.

use crate::files::{FileState, image_paths};
use crate::protocol::ServerMessage;
use crate::session::Session;
use fairyflow_core::{Calls, Place, ResolvedScene, Scene, SceneId, SegmentId, Settings};
use fairyflow_raster::RenderContext;
use fairyflow_raster::image_cache::image_file;
use fairyflow_raster::thumbnail::{image_thumbnail_png, thumbnail_png};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant, SystemTime};

/// Edits are this far apart before thumbnails are brought up to date.
const QUIET: Duration = Duration::from_millis(250);
/// Device pixels across: the design's 72 pixels, at twice the density.
const WIDTH: u32 = 144;
/// 12 CSS px at twice the density.
const IMAGE_SIZE: u32 = 24;

/// What decides whether an image file's thumbnail is still current.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ImageState {
    /// Unix time in milliseconds of the last reload in this session.
    reloaded_at_ms: Option<f64>,
    /// The latest read failed: no picture is shown, though the canvas keeps the last good one.
    failing: bool,
}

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
    /// Every image file any scene uses, by its path as written.
    images: BTreeMap<String, ImageState>,
    /// Forget which image thumbnails were sent: only a new window needs them all again.
    images_reset: bool,
}

#[derive(Default)]
pub(crate) struct Thumbnails {
    due: Option<Instant>,
    reset: bool,
    images_reset: bool,
}

/// The worker's side: what each segment's and image's thumbnail last showed.
#[derive(Default)]
pub struct ThumbnailWorker {
    shown: HashMap<(SceneId, SegmentId), Arc<ResolvedScene>>,
    images_shown: HashMap<String, ImageState>,
}

impl ThumbnailWorker {
    /// The thumbnails of the image files that are new or reloaded since they were sent.
    pub fn images(&mut self, job: &ThumbnailJob) -> Vec<ServerMessage> {
        if job.images_reset {
            self.images_shown.clear();
        }
        // A file no element uses is forgotten, so it is sent again if it comes back.
        self.images_shown
            .retain(|path, _| job.images.contains_key(path));
        let mut messages = Vec::new();
        for (path, state) in &job.images {
            if self.images_shown.insert(path.clone(), *state) == Some(*state) {
                continue;
            }
            let png = (!state.failing)
                .then(|| image_thumbnail_png(&job.context, path, IMAGE_SIZE))
                .flatten();
            messages.push(ServerMessage::ImageThumbnail {
                path: path.clone(),
                png,
            });
        }
        messages
    }

    /// Evaluates each segment's closing state and returns those that differ from what was sent.
    pub fn changed(&mut self, job: &ThumbnailJob) -> Vec<(SegmentId, Arc<ResolvedScene>)> {
        if job.reset {
            self.shown.clear();
        }
        let scene = &job.scene;
        let durations = scene.durations();
        let mut changed = Vec::new();
        for (index, segment) in scene.segments().iter().enumerate() {
            let resolved = Arc::new(fairyflow_core::evaluate_with(
                scene,
                &job.settings,
                index,
                f64::from(durations[index]),
                &*job.context,
                &*job.calls,
                &job.place,
                false,
            ));
            let key = (scene.id().clone(), *segment.id());
            if self.shown.get(&key) == Some(&resolved) {
                continue;
            }
            self.shown.insert(key, resolved.clone());
            changed.push((*segment.id(), resolved));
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

    /// A new window has no image thumbnails yet.
    pub(crate) fn image_thumbnails_reset(&mut self) {
        self.thumbnails.images_reset = true;
        self.thumbnails_changed();
    }

    /// Every image path in the document, with what is known about its file.
    fn image_states(&self) -> BTreeMap<String, ImageState> {
        image_paths(&self.document)
            .into_iter()
            .map(|path| {
                let file = self.watched.get(&image_file(&self.context, &path));
                let state = ImageState {
                    reloaded_at_ms: file
                        .and_then(|f| f.reloaded_at)
                        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs_f64() * 1000.0),
                    failing: file.is_some_and(|f| matches!(f.state, FileState::Failing(_))),
                };
                (path, state)
            })
            .collect()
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
        let images = self.image_states();
        let images_reset = std::mem::take(&mut self.thumbnails.images_reset);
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
            images,
            images_reset,
        }]
    }
}

/// Starts the worker. A separate thread, so thumbnails never delay the canvas.
pub fn spawn(deliver: impl Fn(ServerMessage) + Send + 'static) -> mpsc::Sender<ThumbnailJob> {
    let (sender, receiver) = mpsc::channel::<ThumbnailJob>();
    std::thread::spawn(move || {
        let mut worker = ThumbnailWorker::default();
        while let Ok(job) = receiver.recv() {
            // Images first: they are cheap, and follow a save as the canvas does.
            for message in worker.images(&job) {
                deliver(message);
            }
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
