//! "Present in the native player": the talk is exported to a temporary package, which a player in
//! a process of its own plays from the playhead's segment. The export runs on a worker thread, as
//! it calls Python functions. Nothing in the project is written or changed.

use fairyflow_core::{Calls, Document};
use fairyflow_export::{Request, export_package};
use std::ffi::OsString;
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tempfile::TempDir;

/// How often a running player is asked whether it has exited.
const WATCH: Duration = Duration::from_millis(100);

/// A talk to play. Running it needs no access to the session.
pub struct PlayerJob {
    pub(crate) document: Arc<Document>,
    pub(crate) root: PathBuf,
    pub(crate) calls: Arc<dyn Calls + Send + Sync>,
    /// The scene's index in manifest order, and the segment's index in it.
    pub(crate) scene: usize,
    pub(crate) segment: usize,
}

/// What became of a `PlayerJob`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerReport {
    /// The player's process has started.
    Started,
    /// No player started, or the one that did ended with an error.
    Failed(String),
}

/// The player the editor started last. The next one replaces it.
#[derive(Clone, Default)]
pub struct Players {
    current: Arc<Mutex<Option<Running>>>,
}

struct Running {
    number: u64,
    child: Child,
    /// Holds the package, and is removed with the player's record.
    _folder: TempDir,
}

impl Players {
    /// Exports the talk, starts `command` with the package and the start, and watches it until
    /// it exits or is replaced. `number` tells the launches apart.
    pub fn play(
        &self,
        job: PlayerJob,
        command: &[OsString],
        number: u64,
        report: impl Fn(PlayerReport),
    ) {
        let (running, errors) = match start(job, command, number) {
            Ok(started) => started,
            Err(message) => return report(PlayerReport::Failed(message)),
        };
        let previous = self.lock().replace(running);
        if let Some(mut previous) = previous {
            let _ = previous.child.kill();
            let _ = previous.child.wait();
        }
        report(PlayerReport::Started);
        loop {
            std::thread::sleep(WATCH);
            let mut current = self.lock();
            let Some(running) = current.as_mut().filter(|r| r.number == number) else {
                return;
            };
            let status = match running.child.try_wait() {
                Ok(None) => continue,
                Ok(Some(status)) => status,
                Err(error) => return report(PlayerReport::Failed(error.to_string())),
            };
            current.take();
            drop(current);
            if !status.success() {
                let said = errors.join().unwrap_or_default();
                let reason = said
                    .lines()
                    .rev()
                    .find(|line| !line.trim().is_empty())
                    .map_or_else(|| status.to_string(), str::to_string);
                report(PlayerReport::Failed(reason));
            }
            return;
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Running>> {
        self.current.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Forgets the running player, which keeps playing: it has read its package.
    pub fn release(&self) {
        self.lock().take();
    }
}

/// Starts the player. Also returns the thread that collects what it writes to standard error.
fn start(
    job: PlayerJob,
    command: &[OsString],
    number: u64,
) -> Result<(Running, std::thread::JoinHandle<String>), String> {
    let (program, arguments) = command
        .split_first()
        .ok_or("no native player is available")?;
    // A folder only this user can read, which is also the player's working folder, so that
    // nothing in the project is imported by the Python that starts it.
    let folder = tempfile::Builder::new()
        .prefix("fairyflow-play-")
        .tempdir()
        .map_err(|error| error.to_string())?;
    let name = job
        .root
        .canonicalize()
        .ok()
        .and_then(|root| root.file_name().map(OsString::from))
        .unwrap_or_else(|| "talk".into());
    let target = folder.path().join(name);
    let package = export_package(&Request {
        document: &job.document,
        root: &job.root,
        target: Some(&target),
        calls: &*job.calls,
        stale: &[],
        interrupted: &|| false,
        system_fonts: true,
    })
    .map_err(|error| error.to_string())?
    .path;
    let mut child = Command::new(program)
        .args(arguments)
        .arg(&package)
        .arg(format!("--scene={}", job.scene + 1))
        .arg(format!("--segment={}", job.segment + 1))
        .current_dir(folder.path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        // Ctrl+C in the editor's terminal must not end a talk.
        .process_group(0)
        .spawn()
        .map_err(|error| format!("{}: {error}", PathBuf::from(program).display()))?;
    let stderr = child.stderr.take();
    // Read as it comes, so a talkative player never waits for room in the pipe.
    let errors = std::thread::spawn(move || {
        let mut said = Vec::new();
        if let Some(mut stderr) = stderr {
            let _ = stderr.read_to_end(&mut said);
        }
        String::from_utf8_lossy(&said).into_owned()
    });
    let running = Running {
        number,
        child,
        _folder: folder,
    };
    Ok((running, errors))
}
