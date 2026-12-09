//! Watches the project folder and its scenes folder for changes.

use crate::load::SCENES_DIR;
use notify::RecursiveMode;
use notify_debouncer_full::{Debouncer, RecommendedCache, new_debouncer};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

const QUIET_WINDOW: Duration = Duration::from_millis(300);

pub type ProjectWatcher = Debouncer<notify::RecommendedWatcher, RecommendedCache>;

fn is_project_file(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    !name.starts_with('.')
}

/// Calls `on_change` with each batch of changed paths, once changes have been
/// quiet for a moment. Directories are watched because editors and git replace
/// files by renaming.
pub fn watch(
    root: &Path,
    on_change: impl Fn(Vec<PathBuf>) + Send + 'static,
) -> notify::Result<ProjectWatcher> {
    let mut debouncer = new_debouncer(
        QUIET_WINDOW,
        None,
        move |result: notify_debouncer_full::DebounceEventResult| match result {
            Ok(events) => {
                let paths: BTreeSet<PathBuf> = events
                    .into_iter()
                    .flat_map(|event| event.event.paths)
                    .filter(|path| is_project_file(path))
                    .collect();
                if !paths.is_empty() {
                    on_change(paths.into_iter().collect());
                }
            }
            Err(errors) => tracing::warn!("file watching failed: {errors:?}"),
        },
    )?;
    debouncer.watch(root, RecursiveMode::NonRecursive)?;
    debouncer.watch(root.join(SCENES_DIR), RecursiveMode::NonRecursive)?;
    Ok(debouncer)
}

/// Where a file's change events point: its folder's real location plus its name.
fn normalized(path: &Path) -> PathBuf {
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => parent
            .canonicalize()
            .map(|p| p.join(name))
            .unwrap_or_else(|_| path.to_path_buf()),
        _ => path.to_path_buf(),
    }
}

type FileMap = std::sync::Arc<std::sync::Mutex<std::collections::HashMap<PathBuf, PathBuf>>>;

/// The project's own folders, for one watcher that serves both purposes.
struct ProjectFolders {
    /// As the caller gave the root, which is the form project paths are reported in.
    root: PathBuf,
    /// Its real location, which is the form events arrive in.
    real: PathBuf,
    /// The folders watched for code, as real locations.
    code: CodeSet,
}

type CodeSet = std::sync::Arc<std::sync::Mutex<BTreeSet<PathBuf>>>;

impl ProjectFolders {
    /// The project file an event path refers to, in the caller's form.
    fn project_path(&self, path: &Path) -> Option<PathBuf> {
        let relative = path.strip_prefix(&self.real).ok()?;
        let in_folder = relative
            .parent()
            .is_some_and(|parent| parent.as_os_str().is_empty() || parent == Path::new(SCENES_DIR));
        (is_project_file(path) && (in_folder || self.is_code_change(path)))
            .then(|| self.root.join(relative))
    }

    /// A Python file, or a folder, that appeared, changed or went in a watched code folder.
    fn is_code_change(&self, path: &Path) -> bool {
        let code = self.code.lock().unwrap();
        path.parent().is_some_and(|parent| code.contains(parent))
            && (path.extension().is_some_and(|e| e == "py") || path.is_dir() || code.contains(path))
    }
}

/// Watches exactly the given files, inside or outside the project. Each
/// file's folder is watched, because programs replace files by renaming, but
/// only changes to the files themselves are passed on. Backups and autosaves
/// next to them never are.
pub struct ImageWatcher {
    debouncer: ProjectWatcher,
    /// From the path change events use to the path the caller gave.
    files: FileMap,
    folders: BTreeSet<PathBuf>,
    /// The project's folders, watched for as long as the watcher lives.
    permanent: BTreeSet<PathBuf>,
    /// The folders watched for code, shared with the event handler.
    code: CodeSet,
    /// Which folder each code watch is on, to notice one replaced by another of its name.
    code_watches: std::collections::BTreeMap<PathBuf, FolderIdentity>,
}

/// What tells a folder from another one later made under its name.
#[cfg(unix)]
type FolderIdentity = (u64, u64);

/// What tells a folder from another one later made under its name.
#[cfg(not(unix))]
type FolderIdentity = Option<std::time::SystemTime>;

/// The device and inode on Unix.
#[cfg(unix)]
fn folder_identity(found: &std::fs::Metadata) -> FolderIdentity {
    use std::os::unix::fs::MetadataExt;
    (found.dev(), found.ino())
}

/// The creation time elsewhere, as Windows' file index is not available in stable Rust.
#[cfg(not(unix))]
fn folder_identity(found: &std::fs::Metadata) -> FolderIdentity {
    found.created().ok()
}

impl ImageWatcher {
    /// Calls `on_change` with the caller's paths of the files that changed,
    /// once changes have been quiet for a moment.
    pub fn new(on_change: impl Fn(Vec<PathBuf>) + Send + 'static) -> notify::Result<ImageWatcher> {
        Self::build(None, |_| {}, on_change)
    }

    /// Watches the project folder like `watch`, and image files like `new`,
    /// with one operating-system watch. Those are limited per user, and
    /// desktop programs use most of them.
    pub fn with_project(
        root: &Path,
        on_project: impl Fn(Vec<PathBuf>) + Send + 'static,
        on_images: impl Fn(Vec<PathBuf>) + Send + 'static,
    ) -> notify::Result<ImageWatcher> {
        let real = root.canonicalize()?;
        let project = ProjectFolders {
            root: root.to_path_buf(),
            real: real.clone(),
            code: Default::default(),
        };
        let mut watcher = Self::build(Some(project), on_project, on_images)?;
        for folder in [real.clone(), real.join(SCENES_DIR)] {
            watcher
                .debouncer
                .watch(&folder, RecursiveMode::NonRecursive)?;
            watcher.permanent.insert(folder);
        }
        Ok(watcher)
    }

    fn build(
        project: Option<ProjectFolders>,
        on_project: impl Fn(Vec<PathBuf>) + Send + 'static,
        on_images: impl Fn(Vec<PathBuf>) + Send + 'static,
    ) -> notify::Result<ImageWatcher> {
        let files: FileMap = Default::default();
        let lookup = files.clone();
        let code = project
            .as_ref()
            .map(|project| project.code.clone())
            .unwrap_or_default();
        let debouncer = new_debouncer(
            QUIET_WINDOW,
            None,
            move |result: notify_debouncer_full::DebounceEventResult| match result {
                Ok(events) => {
                    // Reading a file is an event too, and reloads read files.
                    let changed: BTreeSet<PathBuf> = events
                        .into_iter()
                        .filter(|event| !event.event.kind.is_access())
                        .flat_map(|event| event.event.paths)
                        .collect();
                    let files = lookup.lock().unwrap();
                    let images: Vec<PathBuf> = changed
                        .iter()
                        .filter_map(|p| files.get(p).cloned())
                        .collect();
                    drop(files);
                    if let Some(project) = &project {
                        let paths: Vec<PathBuf> = changed
                            .iter()
                            .filter_map(|p| project.project_path(p))
                            .collect();
                        if !paths.is_empty() {
                            on_project(paths);
                        }
                    }
                    if !images.is_empty() {
                        on_images(images);
                    }
                }
                Err(errors) => tracing::warn!("file watching failed: {errors:?}"),
            },
        )?;
        Ok(ImageWatcher {
            debouncer,
            files,
            folders: BTreeSet::new(),
            permanent: BTreeSet::new(),
            code,
            code_watches: Default::default(),
        })
    }

    /// Watches these folders for code, and no earlier ones, with the same operating-system
    /// watch as everything else. Returns whether any folder is newly watched.
    pub fn set_code_folders(&mut self, folders: &BTreeSet<PathBuf>) -> bool {
        let identity = |folder: &Path| {
            std::fs::metadata(folder)
                .ok()
                .map(|found| folder_identity(&found))
        };
        let gone: Vec<PathBuf> = self
            .code_watches
            .iter()
            .filter(|(folder, was)| !folders.contains(*folder) || identity(folder) != Some(**was))
            .map(|(folder, _)| folder.clone())
            .collect();
        for folder in gone {
            self.code_watches.remove(&folder);
            if !self.permanent.contains(&folder) && !self.folders.contains(&folder) {
                // A folder that was removed has lost its watch already.
                let _ = self.debouncer.unwatch(&folder);
            }
        }
        // Known before they are watched, so no early event is dropped.
        *self.code.lock().unwrap() = folders.clone();
        let mut added = false;
        for folder in folders {
            if self.code_watches.contains_key(folder) {
                continue;
            }
            let Some(found) = identity(folder) else {
                continue;
            };
            if !self.permanent.contains(folder)
                && let Err(error) = self.debouncer.watch(folder, RecursiveMode::NonRecursive)
            {
                tracing::warn!("cannot watch {}: {error}", folder.display());
                continue;
            }
            self.code_watches.insert(folder.clone(), found);
            added |= !self.permanent.contains(folder);
        }
        added
    }

    /// Watches these files from now on, and no others. A folder that does not
    /// exist yet is tried again at the next call.
    pub fn set_files(&mut self, files: &std::collections::HashSet<PathBuf>) {
        let map: std::collections::HashMap<PathBuf, PathBuf> =
            files.iter().map(|f| (normalized(f), f.clone())).collect();
        let wanted: BTreeSet<PathBuf> = map
            .keys()
            .filter_map(|f| f.parent().map(Path::to_path_buf))
            .collect();
        let gone: Vec<PathBuf> = self.folders.difference(&wanted).cloned().collect();
        for folder in gone {
            if !self.permanent.contains(&folder) && !self.code_watches.contains_key(&folder) {
                let _ = self.debouncer.unwatch(&folder);
            }
            self.folders.remove(&folder);
        }
        for folder in wanted {
            if self.folders.contains(&folder) {
                continue;
            }
            if self.permanent.contains(&folder) {
                self.folders.insert(folder);
                continue;
            }
            match self.debouncer.watch(&folder, RecursiveMode::NonRecursive) {
                Ok(()) => {
                    self.folders.insert(folder);
                }
                Err(error) => tracing::debug!("cannot watch {}: {error}", folder.display()),
            }
        }
        *self.files.lock().unwrap() = map;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code::code_folders;
    use std::sync::mpsc::{Receiver, channel};

    /// Long enough for a batch to arrive on a loaded machine; a passing test does not wait it.
    const PATIENCE: Duration = Duration::from_secs(10);

    fn watching() -> (tempfile::TempDir, ImageWatcher, Receiver<Vec<PathBuf>>) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(SCENES_DIR)).unwrap();
        let (sender, batches) = channel();
        let watcher = ImageWatcher::with_project(
            dir.path(),
            move |paths| {
                let _ = sender.send(paths);
            },
            |_| {},
        )
        .unwrap();
        (dir, watcher, batches)
    }

    /// The batch that reports `path`.
    fn batch_with(batches: &Receiver<Vec<PathBuf>>, path: &Path) -> Vec<PathBuf> {
        loop {
            let batch = batches.recv_timeout(PATIENCE).expect("a change batch");
            if batch.iter().any(|p| p == path) {
                return batch;
            }
        }
    }

    #[test]
    fn a_python_save_in_a_subfolder_arrives_as_one_batch() {
        let (dir, mut watcher, batches) = watching();
        let folder = dir.path().join("parts");
        std::fs::create_dir(&folder).unwrap();
        batch_with(&batches, &folder);
        assert!(watcher.set_code_folders(&code_folders(dir.path(), 500).0));
        // As editors save: a temporary file renamed over the target, and other files with it.
        std::fs::write(folder.join(".a.py.swp"), "x").unwrap();
        std::fs::write(folder.join("notes.txt"), "x").unwrap();
        std::fs::write(folder.join(".a.py.tmp"), "x = 1\n").unwrap();
        std::fs::rename(folder.join(".a.py.tmp"), folder.join("a.py")).unwrap();
        assert_eq!(
            batch_with(&batches, &folder.join("a.py")),
            [folder.join("a.py")]
        );
    }

    #[test]
    fn new_folders_are_reported_and_watched_once_given() {
        let (dir, mut watcher, batches) = watching();
        assert!(!watcher.set_code_folders(&code_folders(dir.path(), 500).0));
        let outer = dir.path().join("components");
        std::fs::create_dir(&outer).unwrap();
        batch_with(&batches, &outer);
        assert!(watcher.set_code_folders(&code_folders(dir.path(), 500).0));
        std::fs::write(outer.join("stack.py"), "").unwrap();
        batch_with(&batches, &outer.join("stack.py"));
        // A folder inside a watched one is reported too, and so is its removal.
        let inner = outer.join("deep");
        std::fs::create_dir(&inner).unwrap();
        batch_with(&batches, &inner);
        assert!(watcher.set_code_folders(&code_folders(dir.path(), 500).0));
        std::fs::write(inner.join("er.py"), "").unwrap();
        batch_with(&batches, &inner.join("er.py"));
        std::fs::remove_dir_all(&inner).unwrap();
        batch_with(&batches, &inner);
    }

    #[test]
    fn a_folder_replaced_by_another_of_its_name_is_watched_again() {
        let (dir, mut watcher, batches) = watching();
        let folder = dir.path().join("parts");
        std::fs::create_dir(&folder).unwrap();
        watcher.set_code_folders(&code_folders(dir.path(), 500).0);
        // Moved aside rather than removed, so the new folder cannot take its place on disk.
        std::fs::rename(&folder, dir.path().join(".old")).unwrap();
        std::fs::create_dir(&folder).unwrap();
        batch_with(&batches, &folder);
        assert!(watcher.set_code_folders(&code_folders(dir.path(), 500).0));
        std::fs::write(folder.join("a.py"), "").unwrap();
        batch_with(&batches, &folder.join("a.py"));
    }

    #[test]
    fn image_watching_leaves_code_folders_watched() {
        let (dir, mut watcher, batches) = watching();
        let folder = dir.path().join("assets");
        std::fs::create_dir(&folder).unwrap();
        batch_with(&batches, &folder);
        watcher.set_files(&[folder.join("a.png")].into_iter().collect());
        watcher.set_code_folders(&code_folders(dir.path(), 500).0);
        watcher.set_files(&Default::default());
        std::fs::write(folder.join("a.py"), "").unwrap();
        batch_with(&batches, &folder.join("a.py"));
    }
}
