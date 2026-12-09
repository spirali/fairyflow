//! One running editor per project, using a kernel file lock. The kernel drops
//! the lock when a process dies, so a crash leaves nothing stale.
//!
//! The editor that holds the lock writes its port, secret and process ID to a second file next
//! to it: on Windows a locked file cannot be read by another process.

use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

const PUBLISH_ATTEMPTS: u32 = 50;
const PUBLISH_WAIT: Duration = Duration::from_millis(100);

pub struct InstanceLock {
    /// Held open, and locked, while the editor runs.
    _file: File,
    published: PathBuf,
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

/// The folder for the user's runtime files. On Linux it must be the session's own, as `/tmp` is
/// shared by every user.
#[cfg(target_os = "linux")]
fn runtime_directory() -> io::Result<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("XDG_RUNTIME_DIR is not set"))
}

/// The folder for the user's runtime files. On macOS and Windows the temporary folder belongs
/// to the user.
#[cfg(not(target_os = "linux"))]
fn runtime_directory() -> io::Result<PathBuf> {
    Ok(std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir))
}

fn lock_directory() -> io::Result<PathBuf> {
    let directory = runtime_directory()?.join("fairyflow");
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&directory)?;
    Ok(directory)
}

/// Readable and writable by the user alone, where the system has such permissions.
fn private(options: &mut OpenOptions) -> &mut OpenOptions {
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(options, 0o600);
    options
}

/// The project's lock file and the file its editor publishes to.
fn lock_paths(project: &Path) -> io::Result<(PathBuf, PathBuf)> {
    let canonical = fs::canonicalize(project)?;
    let mut hasher = DefaultHasher::new();
    canonical.hash(&mut hasher);
    let stem = lock_directory()?.join(format!("{:016x}", hasher.finish()));
    Ok((stem.with_extension("lock"), stem.with_extension("editor")))
}

/// The port, secret and process ID the serving editor wrote, once it has.
fn read_published(path: &Path) -> io::Result<Option<(u16, String, Option<u32>)>> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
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
    let (path, published) = lock_paths(project)?;
    let file = private(
        OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true),
    )
    .open(&path)?;
    match file.try_lock() {
        Ok(()) => {
            // What an editor that crashed published is no longer true.
            match fs::remove_file(&published) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
            Ok(Instance::Acquired(InstanceLock {
                _file: file,
                published,
            }))
        }
        Err(TryLockError::WouldBlock) => {
            // The other editor may still be starting up.
            for _ in 0..PUBLISH_ATTEMPTS {
                if let Some((port, secret, pid)) = read_published(&published)? {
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
        // Written aside and renamed into place, so that a reader never sees part of it.
        let partial = self.published.with_extension("partial");
        let mut file =
            private(OpenOptions::new().create(true).truncate(true).write(true)).open(&partial)?;
        write!(file, "{port}\n{secret}\n{}\n", std::process::id())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&partial, &self.published)
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.published);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project folder whose lock file is removed with it.
    struct Project(tempfile::TempDir);

    impl Drop for Project {
        fn drop(&mut self) {
            if let Ok((lock, published)) = lock_paths(self.0.path()) {
                let _ = fs::remove_file(lock);
                let _ = fs::remove_file(published);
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
        let (_, published) = lock_paths(project.0.path()).unwrap();
        assert_eq!(
            fs::read_to_string(published).unwrap(),
            format!("4321\ns3cret\n{}\n", std::process::id())
        );
        let pid = Some(std::process::id());
        assert_eq!(running(&project), (4321, "s3cret".to_string(), pid));
    }

    #[test]
    fn a_lock_file_without_a_process_id_gives_none() {
        let (project, lock) = held();
        fs::write(&lock.published, "4321\ns3cret\n").unwrap();
        assert_eq!(running(&project), (4321, "s3cret".to_string(), None));
    }

    #[test]
    fn what_a_crashed_editor_published_is_removed_by_the_next() {
        let project = Project(tempfile::tempdir().unwrap());
        let (_, published) = lock_paths(project.0.path()).unwrap();
        fs::write(&published, "4321\ns3cret\n").unwrap();
        let Instance::Acquired(_lock) = acquire(project.0.path()).unwrap() else {
            panic!("a new project is not locked");
        };
        assert!(!published.exists());
    }

    #[test]
    fn stopping_removes_what_was_published() {
        let (project, mut lock) = held();
        lock.publish(4321, "s3cret").unwrap();
        drop(lock);
        let (_, published) = lock_paths(project.0.path()).unwrap();
        assert!(!published.exists());
    }
}
