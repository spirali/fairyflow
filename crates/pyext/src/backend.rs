//! Runs the console's Python on one dedicated thread.

use crate::calls::PyCalls;
use crate::generators::PyGenerators;
use crate::working::ConsoleDocument;
use fairyflow_core::{ElementId, IdAllocator, Op, SceneId};
use fairyflow_server::console::{
    CodeLoad, CodeLoaded, CommandRequest, CommandResult, CommandStatus, ConsoleBackend,
    ConsoleInput, ConsoleJob, ConsoleReply, Interrupter, TrustStatus,
};
use fairyflow_server::protocol::{CodeLocation, FileChange, FileChangeKind};
use pyo3::exceptions::PyKeyboardInterrupt;
use pyo3::ffi;
use pyo3::prelude::*;
use pyo3::types::PyDict;
use std::os::raw::c_long;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

#[derive(Default)]
struct Shared {
    /// The Python identifier of the console thread.
    thread: AtomicU64,
    running: AtomicBool,
    interrupt_pending: AtomicBool,
    /// How many interrupts have been asked for, which native work that runs without the
    /// interpreter lock watches, such as an export.
    interrupts: Arc<AtomicU64>,
}

pub struct PythonBackend {
    root: PathBuf,
    runtime: Option<Py<PyAny>>,
    shared: Arc<Shared>,
    /// Created now so the session can have it before the console thread starts; it answers
    /// "missing function" until `start` connects the registry.
    calls: Arc<PyCalls>,
    /// The component generators, with the same early start as `calls` (feature 023).
    generators: Arc<PyGenerators>,
}

struct PythonInterrupter(Arc<Shared>);

impl Interrupter for PythonInterrupter {
    fn interrupt(&self) {
        let shared = Arc::clone(&self.0);
        shared.interrupts.fetch_add(1, Ordering::SeqCst);
        if shared.interrupt_pending.swap(true, Ordering::SeqCst) {
            return;
        }
        // Setting the exception needs the interpreter lock, which a native call
        // may hold for a long time, so wait for it on a thread of its own.
        std::thread::spawn(move || {
            Python::attach(|_py| {
                if shared.running.load(Ordering::SeqCst) {
                    let id = shared.thread.load(Ordering::SeqCst) as c_long;
                    // SAFETY: the interpreter lock is held, and the exception
                    // type is a valid borrowed object for the process lifetime.
                    unsafe {
                        ffi::PyThreadState_SetAsyncExc(id, ffi::PyExc_KeyboardInterrupt);
                    }
                }
            });
            shared.interrupt_pending.store(false, Ordering::SeqCst);
        });
    }
}

impl PythonBackend {
    pub fn new(root: PathBuf) -> PythonBackend {
        PythonBackend {
            root,
            runtime: None,
            shared: Arc::default(),
            calls: Arc::default(),
            generators: Arc::default(),
        }
    }

    fn document<'py>(
        &self,
        py: Python<'py>,
        input: ConsoleInput,
    ) -> PyResult<Bound<'py, ConsoleDocument>> {
        let calls = Arc::clone(&self.calls);
        Bound::new(
            py,
            ConsoleDocument::new(
                input.document,
                input.allocator,
                input.current_scene,
                input.selection,
                input.context,
                input.playhead,
                input.record,
            )
            .with_clipboard(input.clipboard)
            .with_stale(input.stale)
            .with_calls(calls)
            .with_project(self.root.clone(), Arc::clone(&self.shared.interrupts)),
        )
    }

    /// Clears an interrupt that arrived after the Python code had finished.
    fn clear_interrupt(&self) {
        self.shared.running.store(false, Ordering::SeqCst);
        let id = self.shared.thread.load(Ordering::SeqCst) as c_long;
        // SAFETY: called with the interpreter lock held; a null exception
        // clears any pending asynchronous exception.
        unsafe {
            ffi::PyThreadState_SetAsyncExc(id, std::ptr::null_mut());
        }
    }

    fn run(&self, py: Python<'_>, text: &str, input: ConsoleInput) -> CommandResult {
        let runtime = self.runtime.as_ref().expect("started").bind(py);
        let fallback = input.allocator.clone();
        let document = match self.document(py, input) {
            Ok(document) => document,
            Err(error) => return failure(py, error, fallback),
        };
        self.shared.running.store(true, Ordering::SeqCst);
        let called = runtime.call_method1("run", (text, &document));
        self.clear_interrupt();
        let created_files = document.borrow_mut().take_created();
        let result = match called {
            Ok(result) => result,
            Err(error) => {
                let mut failed = failure(py, error, fallback);
                failed.created_files = created_files;
                return failed;
            }
        };
        let (ops, allocator, copy_history) = document.borrow_mut().finish();
        match decode(&result) {
            Ok(mut decoded) => {
                decoded.ops = ops;
                decoded.allocator = allocator;
                decoded.copy_history = copy_history;
                decoded.playhead = document.borrow().moved_playhead();
                decoded.open_files = document.borrow_mut().take_edits();
                decoded.created_files = created_files;
                decoded.clipboard = document.borrow_mut().take_clipboard_out();
                decoded.force = document.borrow().break_allowed();
                decoded.regenerate = document.borrow_mut().take_regenerate();
                decoded
            }
            Err(error) => {
                let mut failed = failure(py, error, fallback);
                failed.created_files = created_files;
                failed
            }
        }
    }

    fn call<'py>(
        &self,
        py: Python<'py>,
        name: &str,
        args: impl pyo3::call::PyCallArgs<'py>,
    ) -> PyResult<Bound<'py, PyAny>> {
        self.runtime
            .as_ref()
            .expect("started")
            .bind(py)
            .call_method1(name, args)
    }

    fn preview(&self, py: Python<'_>, text: &str, input: ConsoleInput) -> PyResult<Vec<ElementId>> {
        let document = self.document(py, input)?;
        let ids: Vec<String> = self.call(py, "preview", (text, document))?.extract()?;
        Ok(ids
            .iter()
            .filter_map(|id| ElementId::parse(id).ok())
            .collect())
    }

    fn complete(
        &self,
        py: Python<'_>,
        text: &str,
        cursor: usize,
        input: ConsoleInput,
    ) -> PyResult<(usize, Vec<String>)> {
        let document = self.document(py, input)?;
        self.call(py, "complete", (text, cursor, document))?
            .extract()
    }

    /// Runs a command on a copy of the document and returns its ops, deleting any file it
    /// created; nothing is committed (research R-12).
    fn dry_run(&self, py: Python<'_>, text: &str, input: ConsoleInput) -> Result<Vec<Op>, String> {
        let document = self.document(py, input).map_err(|e| e.to_string())?;
        self.shared.running.store(true, Ordering::SeqCst);
        let called = self.call(py, "dry_run", (text, &document));
        self.clear_interrupt();
        for file in document.borrow_mut().take_created() {
            let _ = std::fs::remove_file(file);
        }
        let error: Option<String> = called
            .and_then(|value| value.extract())
            .map_err(|e| e.to_string())?;
        if let Some(error) = error {
            return Err(error);
        }
        let (ops, _, _) = document.borrow_mut().finish();
        Ok(ops)
    }

    fn check_trust(&self, py: Python<'_>) -> PyResult<TrustStatus> {
        type Checked = (String, Vec<String>, Vec<(String, String)>, bool);
        let (kind, files, changes, known): Checked = self.call(py, "check_trust", ())?.extract()?;
        Ok(match kind.as_str() {
            "trusted" => TrustStatus::Trusted,
            "ask" => TrustStatus::Ask {
                files,
                changes: changes
                    .into_iter()
                    .map(|(file, change)| FileChange {
                        file,
                        change: match change.as_str() {
                            "added" => FileChangeKind::Added,
                            "removed" => FileChangeKind::Removed,
                            _ => FileChangeKind::Changed,
                        },
                    })
                    .collect(),
            },
            _ => TrustStatus::NoCode { known },
        })
    }

    fn load_code(&self, py: Python<'_>, trust: bool, input: ConsoleInput) -> CodeLoaded {
        let outcome = (|| -> PyResult<CodeLoaded> {
            let document = self.document(py, input)?;
            self.shared.running.store(true, Ordering::SeqCst);
            let result = self.call(py, "load_code", (trust, document));
            self.clear_interrupt();
            let result = result?;
            let dict = result.cast::<PyDict>()?;
            Ok(CodeLoaded {
                output: item(dict, "output")?.unwrap_or_default(),
                error: item(dict, "error")?,
                locations: locations(dict)?,
                warnings: item(dict, "warnings")?.unwrap_or_default(),
                no_code: item(dict, "no_code")?.unwrap_or_default(),
            })
        })();
        outcome.unwrap_or_else(|error| CodeLoaded {
            error: Some(error.to_string()),
            ..CodeLoaded::default()
        })
    }

    /// Runs a method that changes only the trust store; a failure is printed.
    fn trust_change(&self, py: Python<'_>, method: &str) -> ConsoleReply {
        if let Err(error) = self.call(py, method, ()) {
            error.print(py);
        }
        ConsoleReply::Done
    }
}

/// An entry of a result, unless it is missing or `None`.
fn item<'py, T>(dict: &Bound<'py, PyDict>, key: &str) -> PyResult<Option<T>>
where
    T: for<'a> FromPyObject<'a, 'py>,
{
    match dict.get_item(key)? {
        Some(value) if !value.is_none() => value.extract().map(Some).map_err(Into::into),
        _ => Ok(None),
    }
}

/// The `(file, line)` pairs of a result's `locations`.
fn locations(dict: &Bound<'_, PyDict>) -> PyResult<Vec<CodeLocation>> {
    let found: Vec<(String, u32)> = item(dict, "locations")?.unwrap_or_default();
    Ok(found
        .into_iter()
        .map(|(file, line)| CodeLocation { file, line })
        .collect())
}

fn failure(py: Python<'_>, error: PyErr, allocator: IdAllocator) -> CommandResult {
    let interrupted = error.is_instance_of::<PyKeyboardInterrupt>(py);
    CommandResult {
        status: if interrupted {
            CommandStatus::Interrupted
        } else {
            CommandStatus::Error
        },
        output: String::new(),
        error: (!interrupted).then(|| error.to_string()),
        ops: Vec::new(),
        allocator,
        request: CommandRequest::None,
        summary: None,
        side_effects: Vec::new(),
        copy_history: Vec::new(),
        selection: None,
        playhead: None,
        open_files: Vec::new(),
        created_files: Vec::new(),
        clipboard: None,
        force: false,
        regenerate: Vec::new(),
        locations: Vec::new(),
        code_load: None,
    }
}

/// The side effects a command reported: dicts with a `kind`, the `element` and the `member`.
fn side_effects(dict: &Bound<'_, PyDict>) -> PyResult<Vec<fairyflow_core::SideEffect>> {
    let Some(list) = dict.get_item("side_effects")?.filter(|v| !v.is_none()) else {
        return Ok(Vec::new());
    };
    let mut found = Vec::new();
    for item in list.try_iter()? {
        let item = item?;
        let item = item.cast::<PyDict>()?;
        let field = |name: &str| -> PyResult<String> {
            item.get_item(name)?
                .ok_or_else(|| pyo3::exceptions::PyKeyError::new_err(name.to_string()))?
                .extract()
        };
        if field("kind")? == "binding_dropped" {
            let element = fairyflow_core::ElementId::parse(&field("element")?)
                .map_err(|e| pyo3::exceptions::PyValueError::new_err(e.to_string()))?;
            found.push(fairyflow_core::SideEffect::BindingDropped {
                element,
                member: field("member")?,
            });
        }
    }
    Ok(found)
}

fn decode(result: &Bound<'_, PyAny>) -> PyResult<CommandResult> {
    let dict = result.cast::<PyDict>()?;
    let text = |key: &str| -> PyResult<Option<String>> {
        match dict.get_item(key)? {
            Some(value) if !value.is_none() => value.extract().map(Some),
            _ => Ok(None),
        }
    };
    let status = match text("status")?.as_deref() {
        Some("ok") => CommandStatus::Ok,
        Some("interrupted") => CommandStatus::Interrupted,
        _ => CommandStatus::Error,
    };
    let request = match (text("request")?.as_deref(), text("open")?) {
        (Some("undo"), _) => CommandRequest::Undo,
        (Some("redo"), _) => CommandRequest::Redo,
        (Some("edit_settings"), _) => CommandRequest::EditSettings,
        (Some("edit_prologue"), _) => CommandRequest::EditPrologue,
        (_, Some(scene)) => SceneId::parse(&scene)
            .map(CommandRequest::Open)
            .unwrap_or_default(),
        _ => CommandRequest::None,
    };
    Ok(CommandResult {
        status,
        output: text("output")?.unwrap_or_default(),
        error: text("error")?,
        ops: Vec::new(),
        allocator: IdAllocator::default(),
        request,
        summary: text("summary")?,
        side_effects: side_effects(dict)?,
        copy_history: Vec::new(),
        selection: match dict.get_item("selection")? {
            Some(value) if !value.is_none() => Some(value.extract()?),
            _ => None,
        },
        playhead: None,
        open_files: Vec::new(),
        created_files: Vec::new(),
        clipboard: None,
        force: false,
        regenerate: Vec::new(),
        locations: locations(dict)?,
        code_load: match dict.get_item("code_load")?.filter(|v| !v.is_none()) {
            Some(load) => {
                let load = load.cast::<PyDict>()?;
                Some(CodeLoad {
                    trusted: item(load, "trusted")?.unwrap_or_default(),
                    error: item(load, "error")?,
                    locations: locations(load)?,
                })
            }
            None => None,
        },
    })
}

impl ConsoleBackend for PythonBackend {
    fn start(&mut self) {
        Python::attach(|py| {
            let started = (|| -> PyResult<()> {
                let threading = py.import("threading")?;
                let id: u64 = threading.call_method0("get_ident")?.extract()?;
                self.shared.thread.store(id, Ordering::SeqCst);
                let module = py.import("fairyflow.console.runtime")?;
                let runtime = module.call_method1("Runtime", (self.root.clone(),))?;
                self.calls.set_registry(runtime.getattr("functions")?)?;
                self.generators
                    .connect(runtime.getattr("components")?, runtime.clone())?;
                self.runtime = Some(runtime.unbind());
                Ok(())
            })();
            if let Err(error) = started {
                error.print(py);
                panic!("the console could not start");
            }
        });
    }

    fn handle(&mut self, job: ConsoleJob) -> ConsoleReply {
        Python::attach(|py| match job {
            ConsoleJob::Run { text, input } => {
                ConsoleReply::Result(Box::new(self.run(py, &text, *input)))
            }
            ConsoleJob::Preview { seq, text, input } => ConsoleReply::Preview {
                seq,
                ids: self.preview(py, &text, *input).unwrap_or_default(),
            },
            ConsoleJob::Complete {
                seq,
                text,
                cursor,
                input,
            } => {
                let (from, items) = self
                    .complete(py, &text, cursor, *input)
                    .unwrap_or((cursor, Vec::new()));
                ConsoleReply::Completions { seq, from, items }
            }
            ConsoleJob::DryRun { seq, text, input } => ConsoleReply::DryRun {
                seq,
                result: self.dry_run(py, &text, *input),
            },
            ConsoleJob::CheckTrust => {
                ConsoleReply::Trust(self.check_trust(py).unwrap_or_else(|error| {
                    // Nothing runs when it cannot be told whether it may.
                    error.print(py);
                    TrustStatus::NoCode { known: false }
                }))
            }
            ConsoleJob::LoadCode { trust, input, .. } => {
                ConsoleReply::CodeLoaded(self.load_code(py, trust, *input))
            }
            ConsoleJob::WithdrawTrust => self.trust_change(py, "withdraw_trust"),
            ConsoleJob::RecordFingerprints => self.trust_change(py, "record_fingerprints"),
        })
    }

    fn calls(&self) -> Arc<dyn fairyflow_core::Calls + Send + Sync> {
        self.calls.clone()
    }

    fn generators(&self) -> Arc<dyn fairyflow_core::component::Generators + Send + Sync> {
        self.generators.clone()
    }

    fn interrupter(&self) -> Box<dyn Interrupter> {
        Box::new(PythonInterrupter(Arc::clone(&self.shared)))
    }
}
