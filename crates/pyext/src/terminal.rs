//! The terminal of an editor that leaves without returning to Python.

use std::io::Write;

/// The settings of the terminal on standard input, as they are now. Only Unix terminals have
/// settings to put back; a Windows console keeps its own.
#[cfg(unix)]
pub struct Settings(Option<libc::termios>);
#[cfg(not(unix))]
pub struct Settings;

impl Settings {
    #[cfg(not(unix))]
    pub fn current() -> Self {
        Settings
    }

    #[cfg(unix)]
    pub fn current() -> Self {
        use std::mem::MaybeUninit;
        let mut settings = MaybeUninit::uninit();
        // SAFETY: `tcgetattr` fills the whole structure when it returns 0.
        let found = unsafe {
            (libc::tcgetattr(libc::STDIN_FILENO, settings.as_mut_ptr()) == 0)
                .then(|| settings.assume_init())
        };
        Settings(found)
    }

    /// Puts the settings back and says that the editor stopped, as Python does after `serve`
    /// returns. A job in the background leaves the terminal alone.
    pub fn restore_and_say_stopped(self, saved: bool) {
        #[cfg(unix)]
        if let Some(settings) = self.0 {
            // SAFETY: the structure came from `tcgetattr` on the same descriptor.
            unsafe {
                if libc::tcgetpgrp(libc::STDIN_FILENO) == libc::getpgrp() {
                    libc::tcsetattr(libc::STDIN_FILENO, libc::TCSADRAIN, &settings);
                }
            }
        }
        let outcome = if saved {
            "All changes are saved."
        } else {
            "Some changes could not be saved."
        };
        // One write: standard error is unbuffered, and Python's thread of event lines is still
        // running, so a line written in pieces could have one of its lines in the middle.
        let line = format!("\n  Stopped. {outcome}\n");
        // A closed standard error must not turn the exit into a panic.
        let _ = std::io::stderr().write_all(line.as_bytes());
    }
}
