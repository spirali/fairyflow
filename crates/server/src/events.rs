//! What a running editor reports to whoever started it, such as the `fairyflow open` terminal
//! (specs/030-fairyflow-rename-cli/data-model.md).
//!
//! Events are raised on the session thread. A sink must never block it, and in particular must
//! never take the Python GIL.

use std::sync::Arc;
use std::time::SystemTime;

/// Which kind of browser window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    Editor,
    Present,
}

/// One notable thing the editor did, and when.
#[derive(Debug, Clone, PartialEq)]
pub enum EditorEvent {
    Connected {
        at: SystemTime,
        window: Window,
    },
    Disconnected {
        at: SystemTime,
        window: Window,
    },
    /// The autosave wrote `files` files, one or more.
    Saved {
        at: SystemTime,
        files: usize,
    },
    /// A warning the editor shows, or the project's code failing to load.
    Problem {
        at: SystemTime,
        text: String,
    },
}

/// Receives the events.
pub type EventSink = Arc<dyn Fn(EditorEvent) + Send + Sync>;
