//! The queue between the editor's events and the Python terminal
//! (specs/030-fairyflow-rename-cli/data-model.md).

use fairyflow_server::events::{EditorEvent, EventSink, Window};
use fairyflow_server::stop::StopHandle;
use pyo3::prelude::*;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// More than a terminal that keeps up ever holds. A stuck one loses the oldest.
const CAPACITY: usize = 1000;

/// An event as Python reads it: Unix time, kind and text.
type Queued = (f64, &'static str, String);

/// Editor events queued by the server for the terminal. The server only locks the queue, so it
/// never waits for the GIL.
#[pyclass(module = "fairyflow._native")]
#[derive(Default)]
pub struct EventFeed {
    queue: Arc<Mutex<VecDeque<Queued>>>,
    stop: StopHandle,
}

#[pymethods]
impl EventFeed {
    #[new]
    fn new() -> Self {
        Self::default()
    }

    /// Every queued event, oldest first, as `(unix_time, kind, text)`. Never blocks for longer
    /// than it takes to empty the queue.
    fn poll(&self) -> Vec<Queued> {
        self.queue
            .lock()
            .expect("no panic while held")
            .drain(..)
            .collect()
    }

    /// Asks the editor to save and stop, as Ctrl+C does. For the terminal's `q` key.
    fn request_stop(&self) {
        self.stop.request();
    }
}

impl EventFeed {
    /// What `request_stop` stops.
    pub fn stop_handle(&self) -> StopHandle {
        self.stop.clone()
    }

    /// Where the server puts its events.
    pub fn sink(&self) -> EventSink {
        let queue = self.queue.clone();
        Arc::new(move |event| push(&mut queue.lock().expect("no panic while held"), event))
    }
}

fn push(queue: &mut VecDeque<Queued>, event: EditorEvent) {
    let window = |window| match window {
        Window::Editor => "editor".to_string(),
        Window::Present => "present".to_string(),
    };
    let (at, kind, text) = match event {
        EditorEvent::Connected { at, window: w } => (at, "connected", window(w)),
        EditorEvent::Disconnected { at, window: w } => (at, "disconnected", window(w)),
        EditorEvent::Saved { at, files } => (at, "saved", files.to_string()),
        EditorEvent::Problem { at, text } => (at, "problem", text),
    };
    if queue.len() == CAPACITY {
        queue.pop_front();
    }
    queue.push_back((seconds(at), kind, text));
}

fn seconds(at: SystemTime) -> f64 {
    at.duration_since(UNIX_EPOCH)
        .map_or(0.0, |since| since.as_secs_f64())
}
