//! Live preview of programmable components while a value is dragged (feature 024, FR-013).
//!
//! A generator is Python, and it can take a long time. While the author drags a size or a
//! parameter, the session sends the latest inputs here and keeps handling pointer moves; the
//! result comes back as an event, and the preview shows the last output that succeeded. The
//! worker holds the Python lock only inside `Generators::generate`, never while it waits.
//!
//! The mailbox has one slot: a newer request replaces one that has not started yet, so a slow
//! generator is asked for the latest value, never for every value passed on the way.

use crate::components::GenerateEnv;
use fairyflow_core::ElementId;
use fairyflow_core::component::{GenerateError, Generators, Inputs, Output};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;

/// One generation to run.
pub struct GenerateJob {
    /// The drag the request belongs to, so a late result for an old drag is ignored.
    pub drag: u64,
    pub id: ElementId,
    pub generator: String,
    pub inputs: Inputs,
    pub env: GenerateEnv,
    pub generators: Arc<dyn Generators + Send + Sync>,
}

/// The outcome of a `GenerateJob`.
pub struct Generated {
    pub drag: u64,
    pub id: ElementId,
    pub result: Result<Output, GenerateError>,
}

#[derive(Default)]
struct Mailbox {
    pending: Option<GenerateJob>,
    closed: bool,
}

/// A thread that runs generations one at a time, latest request first.
pub struct GeneratorWorker {
    mailbox: Arc<(Mutex<Mailbox>, Condvar)>,
    thread: Option<JoinHandle<()>>,
}

impl GeneratorWorker {
    /// Starts the thread; `deliver` is called on it with each result.
    pub fn spawn(deliver: impl Fn(Generated) + Send + 'static) -> GeneratorWorker {
        let mailbox: Arc<(Mutex<Mailbox>, Condvar)> = Arc::default();
        let shared = mailbox.clone();
        let thread = std::thread::spawn(move || {
            loop {
                let job = {
                    let (lock, wake) = &*shared;
                    let mut slot = lock.lock().expect("the mailbox lock is not poisoned");
                    loop {
                        if let Some(job) = slot.pending.take() {
                            break job;
                        }
                        if slot.closed {
                            return;
                        }
                        slot = wake.wait(slot).expect("the mailbox lock is not poisoned");
                    }
                };
                // A panic in a generator host is a failed generation, not a dead worker.
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    job.generators
                        .generate(&job.generator, &job.inputs, &job.env)
                }))
                .unwrap_or_else(|_| {
                    Err(GenerateError {
                        generator: job.generator.clone(),
                        message: "the generator stopped unexpectedly".to_string(),
                        file: None,
                        line: None,
                    })
                });
                deliver(Generated {
                    drag: job.drag,
                    id: job.id,
                    result,
                });
            }
        });
        GeneratorWorker {
            mailbox,
            thread: Some(thread),
        }
    }

    /// Asks for a generation. A request still waiting is replaced: only the latest is run.
    pub fn submit(&self, job: GenerateJob) {
        let (lock, wake) = &*self.mailbox;
        lock.lock()
            .expect("the mailbox lock is not poisoned")
            .pending = Some(job);
        wake.notify_one();
    }
}

impl Drop for GeneratorWorker {
    fn drop(&mut self) {
        {
            let (lock, wake) = &*self.mailbox;
            let mut slot = lock.lock().expect("the mailbox lock is not poisoned");
            slot.closed = true;
            slot.pending = None;
            wake.notify_one();
        }
        // A generation in progress finishes first, so Python is not left under the thread.
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
