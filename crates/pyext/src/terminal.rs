//! The terminal of an editor that leaves without returning to Python.

use std::io::Write;
use std::mem::MaybeUninit;

/// The settings of the terminal on standard input, as they are now.
pub struct Settings(Option<libc::termios>);

impl Settings {
    pub fn current() -> Self {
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
        // A closed standard error must not turn the exit into a panic.
        let _ = writeln!(std::io::stderr(), "\n  Stopped. {outcome}");
    }
}
