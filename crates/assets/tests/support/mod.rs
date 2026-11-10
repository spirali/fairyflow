//! Runs a real Krita without a window, for tests that need one.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(120);

/// A folder under `target/` for files Krita reads and writes. The Krita snap
/// cannot reach `/tmp`.
pub fn krita_dir(test: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/krita-tests")
        .join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn find_krita() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join("krita"))
        .find(|candidate| candidate.is_file())
}

/// Whether this user already has Krita open.
fn author_krita_running() -> bool {
    let user = std::env::var("USER").unwrap_or_default();
    Command::new("pgrep")
        .args(["-x", "-u", &user, "krita"])
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Runs `krita --nosplash <args>` offscreen. Returns `None` when Krita is not
/// installed or already running, so the calling test can skip itself, and
/// otherwise whether it exited successfully.
pub fn krita_offscreen(args: &[&Path]) -> Option<bool> {
    // Two Krita processes at once would hand work from one to the other.
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let krita = find_krita()?;
    if author_krita_running() {
        // A second Krita hands its work to the running one and waits for it.
        eprintln!("Krita is already running; real-Krita check skipped");
        return None;
    }
    let mut child = Command::new(krita)
        .env("QT_QPA_PLATFORM", "offscreen")
        .arg("--nosplash")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return Some(status.success());
        }
        if start.elapsed() > TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Some(false);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Exports `input` to `output` with Krita, choosing the format by extension.
pub fn krita_export(input: &Path, output: &Path) -> Option<bool> {
    krita_offscreen(&[
        Path::new("--export"),
        Path::new("--export-filename"),
        output,
        input,
    ])
}
