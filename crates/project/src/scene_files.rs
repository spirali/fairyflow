//! Writing the document to disk. Steps are ordered so that a crash at any
//! point leaves a project that still opens.

use crate::atomic::{WriteStep, write_atomic_with};
use crate::load::{MANIFEST_FILE, scene_path};
use crate::manifest::Manifest;
use fairyflow_core::format::write_scene;
use fairyflow_core::{Document, SceneId};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The points in a sync at which a test can inject a failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncStep {
    WriteScene(String, WriteStep),
    WriteManifest(WriteStep),
    DeleteScene(String),
}

pub struct ProjectFiles {
    root: PathBuf,
    pub(crate) manifest: Manifest,
    /// Each scene's name on disk.
    pub(crate) on_disk: HashMap<SceneId, String>,
    /// Bytes last read or written per file, for recognizing self-writes.
    pub(crate) last_written: HashMap<PathBuf, Vec<u8>>,
    /// Files that are invalid on disk and must not be overwritten.
    pub(crate) blocked: HashSet<PathBuf>,
}

impl ProjectFiles {
    pub(crate) fn new(
        root: PathBuf,
        manifest: Manifest,
        document: &Document,
        last_written: HashMap<PathBuf, Vec<u8>>,
    ) -> ProjectFiles {
        let on_disk = document
            .scenes()
            .iter()
            .map(|s| (s.id().clone(), s.name().to_string()))
            .collect();
        ProjectFiles {
            root,
            manifest,
            on_disk,
            last_written,
            blocked: HashSet::new(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn manifest_path(&self) -> PathBuf {
        self.root.join(MANIFEST_FILE)
    }

    /// Writes `dirty` scenes and any structural changes.
    pub fn sync(&mut self, document: &Document, dirty: &HashSet<SceneId>) -> io::Result<usize> {
        self.sync_with(document, dirty, &mut |_| Ok(()))
    }

    /// As `sync`, calling `hook` before each step. New and changed scene files
    /// are written first, the manifest next, and removed files last, so the
    /// manifest never lists a file that does not exist.
    pub fn sync_with(
        &mut self,
        document: &Document,
        dirty: &HashSet<SceneId>,
        hook: &mut dyn FnMut(SyncStep) -> io::Result<()>,
    ) -> io::Result<usize> {
        let mut written = 0;
        let mut retired: Vec<String> = Vec::new();
        for scene in document.scenes() {
            let previous = self.on_disk.get(scene.id()).cloned();
            let moved = previous.as_deref() != Some(scene.name());
            if moved || dirty.contains(scene.id()) {
                let path = scene_path(&self.root, scene.name());
                if !self.blocked.contains(&path) {
                    let name = scene.name().to_string();
                    let bytes = write_scene(scene).into_bytes();
                    written += usize::from(self.write(&path, bytes, &mut |step| {
                        hook(SyncStep::WriteScene(name.clone(), step))
                    })?);
                }
            }
            if moved {
                retired.extend(previous);
                self.on_disk
                    .insert(scene.id().clone(), scene.name().to_string());
            }
        }

        let present: HashSet<&SceneId> = document.scenes().iter().map(|s| s.id()).collect();
        let gone: Vec<SceneId> = self
            .on_disk
            .keys()
            .filter(|id| !present.contains(id))
            .cloned()
            .collect();
        for id in gone {
            retired.extend(self.on_disk.remove(&id));
        }

        let text = self.manifest.update(document);
        let manifest_path = self.manifest_path();
        if !self.blocked.contains(&manifest_path) {
            written += usize::from(self.write(&manifest_path, text.into_bytes(), &mut |step| {
                hook(SyncStep::WriteManifest(step))
            })?);
        }

        let in_use: HashSet<&str> = document.scenes().iter().map(|s| s.name()).collect();
        for name in retired {
            if in_use.contains(name.as_str()) {
                continue;
            }
            hook(SyncStep::DeleteScene(name.clone()))?;
            let path = scene_path(&self.root, &name);
            match fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
            self.last_written.remove(&path);
        }
        Ok(written)
    }

    /// Writes `bytes` unless the file already holds them. Returns whether it wrote.
    fn write(
        &mut self,
        path: &Path,
        bytes: Vec<u8>,
        hook: &mut dyn FnMut(WriteStep) -> io::Result<()>,
    ) -> io::Result<bool> {
        if self.last_written.get(path) == Some(&bytes) {
            return Ok(false);
        }
        write_atomic_with(path, &bytes, hook)?;
        self.last_written.insert(path.to_path_buf(), bytes);
        Ok(true)
    }
}
