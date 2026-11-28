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
    Running {
        port: u16,
        secret: String,
        /// Unknown when the lock file was written without it.
        pid: Option<u32>,
    },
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

/// The port, secret and process ID the serving editor wrote, once it has.
fn read_published(file: &mut File) -> io::Result<Option<(u16, String, Option<u32>)>> {
    let mut text = String::new();
    file.seek(SeekFrom::Start(0))?;
    file.read_to_string(&mut text)?;
    let mut lines = text.lines();
    Ok(match (lines.next(), lines.next()) {
        (Some(port), Some(secret)) if !secret.is_empty() => {
            let pid = lines.next().and_then(|pid| pid.parse().ok());
            port.parse().ok().map(|p| (p, secret.to_string(), pid))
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
                if let Some((port, secret, pid)) = read_published(&mut file)? {
                    return Ok(Instance::Running { port, secret, pid });
                }
                std::thread::sleep(PUBLISH_WAIT);
            }
            Err(io::Error::other(
                "another editor holds this project but did not respond; stop it and try again",
            ))
        }
        Err(TryLockError::Error(error)) => Err(error),
    }
}

impl InstanceLock {
    pub fn publish(&mut self, port: u16, secret: &str) -> io::Result<()> {
        self.file.set_len(0)?;
        self.file.seek(SeekFrom::Start(0))?;
        // One write, so that a reader never sees part of a line.
        let text = format!("{port}\n{secret}\n{}\n", std::process::id());
        self.file.write_all(text.as_bytes())?;
        self.file.sync_all()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project folder whose lock file is removed with it.
    struct Project(tempfile::TempDir);

    impl Drop for Project {
        fn drop(&mut self) {
            if let Ok(path) = lock_path(self.0.path()) {
                let _ = fs::remove_file(path);
            }
        }
    }

    fn held() -> (Project, InstanceLock) {
        let project = Project(tempfile::tempdir().unwrap());
        let Instance::Acquired(lock) = acquire(project.0.path()).unwrap() else {
            panic!("a new project is not locked");
        };
        (project, lock)
    }

    fn running(project: &Project) -> (u16, String, Option<u32>) {
        match acquire(project.0.path()).unwrap() {
            Instance::Running { port, secret, pid } => (port, secret, pid),
            Instance::Acquired(_) => panic!("the lock is held"),
        }
    }

    #[test]
    fn a_held_lock_names_the_process_that_published() {
        let (project, mut lock) = held();
        lock.publish(4321, "s3cret").unwrap();
        let path = lock_path(project.0.path()).unwrap();
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            format!("4321\ns3cret\n{}\n", std::process::id())
        );
        let pid = Some(std::process::id());
        assert_eq!(running(&project), (4321, "s3cret".to_string(), pid));
    }

    #[test]
    fn a_lock_file_without_a_process_id_gives_none() {
        let (project, mut lock) = held();
        lock.file.write_all(b"4321\ns3cret\n").unwrap();
        assert_eq!(running(&project), (4321, "s3cret".to_string(), None));
    }
}
