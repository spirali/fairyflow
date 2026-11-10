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
}

impl ProjectFolders {
    /// The project file an event path refers to, in the caller's form.
    fn project_path(&self, path: &Path) -> Option<PathBuf> {
        let relative = path.strip_prefix(&self.real).ok()?;
        let in_folder = relative
            .parent()
            .is_some_and(|parent| parent.as_os_str().is_empty() || parent == Path::new(SCENES_DIR));
        (in_folder && is_project_file(path)).then(|| self.root.join(relative))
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
        })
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
            if !self.permanent.contains(&folder) {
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
