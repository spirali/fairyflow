//! The image files the scenes use, and what the session knows about each.

use crate::protocol::FileStatusRow;
use fairyflow_core::Document;
use fairyflow_core::model::ElementKind;
use fairyflow_raster::RenderContext;
use fairyflow_raster::image_cache::{CachedImage, image_file};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The result of the latest read of a file.
#[derive(Debug, Clone, PartialEq)]
pub enum FileState {
    /// Not read by the reload worker in this session.
    Unknown,
    Good,
    /// The latest read failed. The last good version, if any, stays shown.
    Failing(String),
}

/// A decoded file waiting for an interaction to end.
pub type Pending = Result<CachedImage, String>;

pub struct WatchedFile {
    /// The path as written on the element.
    pub path: String,
    pub state: FileState,
    pub reloaded_at: Option<SystemTime>,
    pub pending: Option<Pending>,
    /// Opened from the editor during this session.
    pub opened: bool,
    /// The program the editor started for it, while it runs.
    pub running: Option<String>,
}

impl WatchedFile {
    fn new(path: String) -> WatchedFile {
        WatchedFile {
            path,
            state: FileState::Unknown,
            reloaded_at: None,
            pending: None,
            opened: false,
            running: None,
        }
    }

    /// The file's name, for messages.
    pub fn name(&self) -> String {
        Path::new(&self.path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.clone())
    }

    pub fn problem(&self) -> Option<String> {
        match &self.state {
            FileState::Failing(reason) => Some(reason.clone()),
            _ => None,
        }
    }

    fn row(&self) -> FileStatusRow {
        FileStatusRow {
            path: self.path.clone(),
            program: self.running.clone(),
            opened: self.opened,
            reloaded_at_ms: self.reloaded_at.and_then(|t| {
                t.duration_since(SystemTime::UNIX_EPOCH)
                    .ok()
                    .map(|d| d.as_millis() as f64)
            }),
            problem: self.problem(),
        }
    }
}

/// Every image file used by any scene, by absolute path.
#[derive(Default)]
pub struct WatchedFiles {
    files: BTreeMap<PathBuf, WatchedFile>,
    sent: Option<Vec<FileStatusRow>>,
    generation: u64,
}

/// The image paths used by any element of any scene, as written.
pub fn image_paths(document: &Document) -> Vec<String> {
    let mut paths = Vec::new();
    for scene in document.scenes() {
        scene.walk(&mut |element| {
            if let ElementKind::Image(image) = element.kind() {
                paths.push(image.path().to_string());
            }
        });
    }
    paths
}

impl WatchedFiles {
    /// Brings the set in line with the document. Files no element uses are
    /// dropped with their status.
    pub fn sync(&mut self, document: &Document, context: &RenderContext) {
        let mut wanted: BTreeMap<PathBuf, String> = BTreeMap::new();
        for path in image_paths(document) {
            wanted.entry(image_file(context, &path)).or_insert(path);
        }
        let before = self.files.len();
        self.files.retain(|full, _| wanted.contains_key(full));
        let mut changed = self.files.len() != before;
        for (full, path) in wanted {
            if let std::collections::btree_map::Entry::Vacant(entry) = self.files.entry(full) {
                entry.insert(WatchedFile::new(path));
                changed = true;
            }
        }
        if changed {
            self.generation += 1;
        }
    }

    /// Changes whenever the set of files does.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn paths(&self) -> HashSet<PathBuf> {
        self.files.keys().cloned().collect()
    }

    pub fn get(&self, full: &Path) -> Option<&WatchedFile> {
        self.files.get(full)
    }

    pub fn get_mut(&mut self, full: &Path) -> Option<&mut WatchedFile> {
        self.files.get_mut(full)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&PathBuf, &WatchedFile)> {
        self.files.iter()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&PathBuf, &mut WatchedFile)> {
        self.files.iter_mut()
    }

    /// The status rows, if they differ from the ones last sent.
    pub fn changed_rows(&mut self) -> Option<Vec<FileStatusRow>> {
        let rows: Vec<FileStatusRow> = self
            .files
            .values()
            .filter(|f| f.opened || f.reloaded_at.is_some() || f.problem().is_some())
            .map(WatchedFile::row)
            .collect();
        if self.sent.as_ref() == Some(&rows) {
            return None;
        }
        self.sent = Some(rows.clone());
        Some(rows)
    }

    /// Forces the next `changed_rows` to report, for a new window.
    pub fn resend(&mut self) {
        self.sent = None;
    }
}
