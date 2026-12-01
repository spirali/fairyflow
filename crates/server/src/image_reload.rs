//! Reads changed image files off the session's thread, once each, and only
//! hands back complete versions (R-04).

use fairyflow_raster::RenderContext;
use fairyflow_raster::image_cache::{CachedImage, decode_file};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime};

/// How long to wait between attempts at a file that is still being written.
pub const RETRY: Duration = Duration::from_millis(250);
/// How long a file may stay incomplete before it counts as unreadable.
pub const GIVE_UP: Duration = Duration::from_secs(3);

/// The outcome of reloading one file.
pub struct Loaded {
    pub path: PathBuf,
    /// The decoded image, or the message to show.
    pub result: Result<CachedImage, String>,
}

type Stamp = (Option<SystemTime>, u64);

fn stamp(path: &Path) -> Option<Stamp> {
    std::fs::metadata(path)
        .ok()
        .map(|m| (m.modified().ok(), m.len()))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// One attempt at a file: a complete version, or why there is none yet.
fn attempt(context: &RenderContext, path: &Path) -> Result<CachedImage, String> {
    let Some(before) = stamp(path) else {
        return Err(format!("{} cannot be found.", file_name(path)));
    };
    let decoded = decode_file(context, path);
    // A file that changed while it was read may be incomplete, whatever the decoder said.
    if stamp(path) != Some(before) {
        return Err(format!("{} is still being written.", file_name(path)));
    }
    decoded.map_err(|reason| format!("{} cannot be read: {reason}", file_name(path)))
}

/// Tries a file every `retry` until it is complete or `give_up` has passed, blocking. The
/// worker does the same without blocking, with `RETRY` and `GIVE_UP`; tests use this directly,
/// with shorter waits.
pub fn load_blocking(
    context: &RenderContext,
    path: &Path,
    retry: Duration,
    give_up: Duration,
) -> Loaded {
    let start = Instant::now();
    loop {
        let result = attempt(context, path);
        if result.is_ok() || start.elapsed() >= give_up {
            return Loaded {
                path: path.to_path_buf(),
                result,
            };
        }
        std::thread::sleep(retry);
    }
}

/// A request to reload files with the given context.
pub struct Request {
    pub paths: Vec<PathBuf>,
    pub context: Arc<RenderContext>,
}

struct Attempting {
    started: Instant,
    due: Instant,
    context: Arc<RenderContext>,
}

/// Starts the worker. Results arrive through `deliver` in batches.
pub fn spawn(deliver: impl Fn(Vec<Loaded>) + Send + 'static) -> mpsc::Sender<Request> {
    let (sender, receiver) = mpsc::channel::<Request>();
    std::thread::spawn(move || {
        let mut waiting: HashMap<PathBuf, Attempting> = HashMap::new();
        loop {
            let timeout = waiting
                .values()
                .map(|a| a.due.saturating_duration_since(Instant::now()))
                .min();
            let request = match timeout {
                Some(timeout) => match receiver.recv_timeout(timeout) {
                    Ok(request) => Some(request),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                },
                None => match receiver.recv() {
                    Ok(request) => Some(request),
                    Err(_) => return,
                },
            };
            if let Some(request) = request {
                let now = Instant::now();
                // A newer change starts the attempts at that file again.
                for path in request.paths {
                    waiting.insert(
                        path,
                        Attempting {
                            started: now,
                            due: now,
                            context: request.context.clone(),
                        },
                    );
                }
                continue;
            }
            let now = Instant::now();
            let due: Vec<PathBuf> = waiting
                .iter()
                .filter(|(_, a)| a.due <= now)
                .map(|(p, _)| p.clone())
                .collect();
            let mut done = Vec::new();
            for path in due {
                let entry = &waiting[&path];
                let result = attempt(&entry.context, &path);
                if result.is_ok() || entry.started.elapsed() >= GIVE_UP {
                    waiting.remove(&path);
                    done.push(Loaded { path, result });
                } else if let Some(entry) = waiting.get_mut(&path) {
                    entry.due = Instant::now() + RETRY;
                }
            }
            if !done.is_empty() {
                deliver(done);
            }
        }
    });
    sender
}

use crate::files::FileState;
use crate::protocol::NoticeLevel;
use crate::session::Session;

impl Session {
    /// The render context reloads should decode with.
    pub fn render_context(&self) -> Arc<RenderContext> {
        self.context.clone()
    }

    /// Changes whenever the set of image files in use does.
    pub fn watched_generation(&self) -> u64 {
        self.watched.generation()
    }

    /// The absolute paths of every image file in use.
    pub fn watched_paths(&self) -> std::collections::HashSet<PathBuf> {
        self.watched.paths()
    }

    /// Whether a reload must wait (FR-009).
    fn reload_waits(&self) -> bool {
        self.gesture.is_some() || self.timeline.is_playing() || self.console_busy()
    }

    /// Takes reloaded files. They are shown at once, or after the gesture,
    /// playback or console command in progress, keeping only the latest result
    /// for each file. A reload is not a document change, so it is not undone.
    pub fn images_loaded(&mut self, loaded: Vec<Loaded>) {
        for Loaded { path, result } in loaded {
            if let Some(file) = self.watched.get_mut(&path) {
                file.pending = Some(result);
            }
        }
        self.apply_pending_images();
    }

    /// Shows reloads that were waiting, once nothing is in progress.
    pub fn apply_pending_images(&mut self) {
        if self.reload_waits() {
            return;
        }
        let context = self.context.clone();
        let mut applied = false;
        let mut warnings = Vec::new();
        for (full, file) in self.watched.iter_mut() {
            let Some(result) = file.pending.take() else {
                continue;
            };
            applied = true;
            match result {
                Ok(image) => {
                    fairyflow_raster::image_cache::install(&context, full, image);
                    file.state = FileState::Good;
                    file.reloaded_at = Some(SystemTime::now());
                }
                Err(reason) => {
                    if file.state != FileState::Failing(reason.clone()) {
                        warnings.push(reason.clone());
                    }
                    file.state = FileState::Failing(reason);
                }
            }
        }
        if !applied {
            return;
        }
        for warning in warnings {
            self.notice(NoticeLevel::Warning, &warning, None);
        }
        self.mark_resources_changed();
    }

    /// Draws again with formulas that finished late (feature 031, FR-018).
    pub(crate) fn formulas_ready(&mut self) {
        self.mark_resources_changed();
    }

    /// Redraws everything that may show a changed image or formula: the canvas, which
    /// cannot see new pixels by comparing scenes, and every thumbnail.
    fn mark_resources_changed(&mut self) {
        // Image and formula sizes are read by layout.
        self.eval_cache.invalidate();
        self.diagnostics_dirty = true;
        // Thumbnails are compared by scene, which cannot see new pixels.
        self.thumbnails_reset();
        self.force_full_frame();
        self.present.force_full();
        self.publish_state();
    }
}
