//! One running editor per project, using a kernel file lock. The kernel drops
//! the lock when a process dies, so a crash leaves nothing stale.

use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

const PUBLISH_ATTEMPTS: u32 = 50;
const PUBLISH_WAIT: Duration = Duration::from_millis(100);

pub struct InstanceLock {
    file: File,
}

pub enum Instance {
    Acquired(InstanceLock),
    Running { port: u16, secret: String },
}

fn lock_directory() -> io::Result<PathBuf> {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("XDG_RUNTIME_DIR is not set"))?;
    let directory = base.join("fairyflow");
    let mut builder = DirBuilder::new();
    builder.recursive(true).mode(0o700);
    builder.create(&directory)?;
    Ok(directory)
}

fn lock_path(project: &Path) -> io::Result<PathBuf> {
    let canonical = fs::canonicalize(project)?;
    let mut hasher = DefaultHasher::new();
    canonical.hash(&mut hasher);
    Ok(lock_directory()?.join(format!("{:016x}.lock", hasher.finish())))
}

fn read_published(file: &mut File) -> io::Result<Option<(u16, String)>> {
    let mut text = String::new();
    file.seek(SeekFrom::Start(0))?;
    file.read_to_string(&mut text)?;
    let mut lines = text.lines();
    Ok(match (lines.next(), lines.next()) {
        (Some(port), Some(secret)) if !secret.is_empty() => {
            port.parse().ok().map(|p| (p, secret.to_string()))
        }
        _ => None,
    })
}

/// Takes the project's lock, or finds the editor that holds it.
pub fn acquire(project: &Path) -> io::Result<Instance> {
    let path = lock_path(project)?;
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .open(&path)?;
    match file.try_lock() {
        Ok(()) => {
            file.set_len(0)?;
            Ok(Instance::Acquired(InstanceLock { file }))
        }
        Err(TryLockError::WouldBlock) => {
            // The other editor may still be starting up.
            for _ in 0..PUBLISH_ATTEMPTS {
                if let Some((port, secret)) = read_published(&mut file)? {
                    return Ok(Instance::Running { port, secret });
                }
                std::thread::sleep(PUBLISH_WAIT);
            }
            Err(io::Error::other("the running editor did not respond"))
        }
        Err(TryLockError::Error(error)) => Err(error),
    }
}

impl InstanceLock {
    pub fn publish(&mut self, port: u16, secret: &str) -> io::Result<()> {
        self.file.set_len(0)?;
        self.file.seek(SeekFrom::Start(0))?;
        writeln!(self.file, "{port}\n{secret}")?;
        self.file.sync_all()
    }
}
