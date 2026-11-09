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
