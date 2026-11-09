//! Atomic file replacement: a crash leaves either the old or the new content.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The points in a write at which a test can inject a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteStep {
    BeforeTemp,
    AfterTemp,
    AfterSync,
    AfterRename,
}

pub fn temp_path(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!(".{name}.tmp"))
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_atomic_with(path, bytes, &mut |_| Ok(()))
}

pub fn write_atomic_with(
    path: &Path,
    bytes: &[u8],
    hook: &mut dyn FnMut(WriteStep) -> io::Result<()>,
) -> io::Result<()> {
    let temp = temp_path(path);
    hook(WriteStep::BeforeTemp)?;
    let mut file = File::create(&temp)?;
    file.write_all(bytes)?;
    hook(WriteStep::AfterTemp)?;
    file.sync_all()?;
    drop(file);
    hook(WriteStep::AfterSync)?;
    fs::rename(&temp, path)?;
    hook(WriteStep::AfterRename)?;
    if let Some(parent) = path.parent() {
        File::open(parent)?.sync_all()?;
    }
    Ok(())
}
