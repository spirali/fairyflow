//! `PyCalls`: the functions registered from Python, as the call host of `fairyflow_core::evaluate`
//! (feature 021). The only place where evaluation meets Python.
//!
//! Core never sees Python. `PyCalls` takes the GIL for each call (`Python::attach` is
//! re-entrant, so it works from the console thread, which holds it, and from the render and
//! session threads, which don't).

use crate::cache::{Bits, Cache, RecordedRead, bits};
use crate::view::{ElementView, ViewScope};
use fairyflow_core::expr::{EvalValue, Problem};
use fairyflow_core::{CallSite, Calls, Moment, Reader};
use pyo3::IntoPyObjectExt;
use pyo3::exceptions::PyKeyboardInterrupt;
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyCFunction, PyFloat, PyInt, PyString, PyTuple};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

#[derive(Default)]
pub struct PyCalls {
    /// The Python `Registry`, set when the console starts. Until then every call is missing.
    registry: OnceLock<Py<PyAny>>,
    /// Bumped by the registry whenever a function is added, replaced or removed.
    generation: std::sync::Arc<AtomicU64>,
    /// Results of calls (R-06). Never locked while calling Python or the reader.
    cache: std::sync::Arc<Mutex<Cache>>,
}

impl PyCalls {
    /// Connects the registry and asks it to tell us about changes.
    pub fn set_registry(&self, registry: Bound<'_, PyAny>) -> PyResult<()> {
        let generation = std::sync::Arc::clone(&self.generation);
        let cache = std::sync::Arc::clone(&self.cache);
        let notify = PyCFunction::new_closure(registry.py(), None, None, move |args, _| {
            if let Ok(name) = args.get_item(0).and_then(|n| n.extract::<String>()) {
                cache.lock().unwrap().clear(&name);
            }
            generation.fetch_add(1, Ordering::SeqCst);
        })?;
        registry.setattr("on_change", notify)?;
        let cache = std::sync::Arc::clone(&self.cache);
        let stats = PyCFunction::new_closure(registry.py(), None, None, move |args, _| {
            let py = args.py();
            let out = pyo3::types::PyDict::new(py);
            for (name, calls, hits) in cache.lock().unwrap().stats() {
                let entry = pyo3::types::PyDict::new(py);
                entry.set_item("calls", calls)?;
                entry.set_item("hits", hits)?;
                out.set_item(name, entry)?;
            }
            PyResult::Ok(out.unbind())
        })?;
        registry.setattr("stats_source", stats)?;
        let _ = self.registry.set(registry.unbind());
        Ok(())
    }

    fn lookup<'py>(&self, py: Python<'py>, name: &str) -> Option<Bound<'py, PyAny>> {
        let registry = self.registry.get()?.bind(py);
        registry
            .call_method1("get", (name,))
            .ok()
            .filter(|f| !f.is_none())
    }
}

fn to_python<'py>(
    py: Python<'py>,
    value: &EvalValue,
    scope: &std::rc::Rc<ViewScope>,
) -> Result<Bound<'py, PyAny>, Problem> {
    let converted: PyResult<Bound<'py, PyAny>> = match value {
        EvalValue::Number(n) => n.into_bound_py_any(py),
        EvalValue::Point(x, y) => (*x, *y).into_bound_py_any(py),
        EvalValue::Color(c) => c.to_string().into_bound_py_any(py),
        EvalValue::Bool(b) => b.into_bound_py_any(py),
        EvalValue::Str(s) => s.as_str().into_bound_py_any(py),
        EvalValue::Element(index) => {
            Bound::new(py, ElementView::new(*index, std::rc::Rc::clone(scope)))
                .map(|v| v.into_any())
        }
        other => {
            return Err(Problem::Type(format!(
                "a {} cannot be passed to a function",
                other.type_name()
            )));
        }
    };
    converted.map_err(|e| Problem::Function(e.to_string()))
}

fn from_python(result: &Bound<'_, PyAny>) -> Result<EvalValue, Problem> {
    let number = |value: &Bound<'_, PyAny>| -> Option<f64> {
        if value.is_instance_of::<PyBool>() {
            return None;
        }
        if value.is_instance_of::<PyFloat>() || value.is_instance_of::<PyInt>() {
            return value.extract::<f64>().ok();
        }
        None
    };
    if let Ok(flag) = result.cast::<PyBool>() {
        return Ok(EvalValue::Bool(flag.is_true()));
    }
    if let Some(n) = number(result) {
        return finite(n).map(EvalValue::Number);
    }
    if let Ok(text) = result.cast::<PyString>() {
        return Ok(EvalValue::Str(text.to_string()));
    }
    if let Ok(pair) = result.cast::<PyTuple>()
        && pair.len() == 2
        && let (Some(x), Some(y)) = (
            pair.get_item(0).ok().and_then(|v| number(&v)),
            pair.get_item(1).ok().and_then(|v| number(&v)),
        )
    {
        return Ok(EvalValue::Point(finite(x)?, finite(y)?));
    }
    let kind = result
        .get_type()
        .name()
        .map_or_else(|_| "object".to_string(), |n| n.to_string());
    Err(Problem::Type(format!(
        "a function returned a {kind}; it must return a number, a pair of numbers, a string or a bool"
    )))
}

fn finite(n: f64) -> Result<f64, Problem> {
    if n.is_finite() {
        Ok(n)
    } else {
        Err(Problem::NonFinite)
    }
}

/// The problem for a Python exception: its type and the first line of its message.
fn problem_of(py: Python<'_>, error: &PyErr) -> Problem {
    let kind = error.get_type(py);
    let name = kind
        .name()
        .map_or_else(|_| "Error".to_string(), |n| n.to_string());
    if name == "CycleError" {
        return Problem::Cycle;
    }
    if error.is_instance_of::<PyKeyboardInterrupt>(py) {
        return Problem::Function("interrupted".to_string());
    }
    let message = error
        .value(py)
        .str()
        .map(|s| s.to_string())
        .unwrap_or_default();
    let first = message.lines().next().unwrap_or("");
    let mut text = if first.is_empty() {
        name
    } else {
        format!("{name}: {first}")
    };
    // Where in the project's code it failed, as the registry found it.
    let location = error
        .value(py)
        .getattr("_fairyflow_location")
        .and_then(|found| found.extract::<(String, u32)>());
    if let Ok((file, line)) = location {
        text.push_str(&format!(" ({file}:{line})"));
    }
    Problem::Function(text)
}

impl PyCalls {
    /// Runs the Python function: its result, and what it read from element views.
    fn run(
        &self,
        name: &str,
        args: &[EvalValue],
        reader: &mut dyn Reader,
    ) -> Result<(EvalValue, Vec<RecordedRead>), Problem> {
        Python::attach(|py| {
            // Views read through `reader` until the call returns.
            let (scope, _open) = ViewScope::open(reader);
            let function = self
                .lookup(py, name)
                .ok_or_else(|| Problem::MissingFunction(name.to_string()))?;
            let converted = args
                .iter()
                .map(|a| to_python(py, a, &scope))
                .collect::<Result<Vec<_>, _>>()?;
            let tuple = PyTuple::new(py, converted).map_err(|e| problem_of(py, &e))?;
            let registry = self.registry.get().expect("found a function").bind(py);
            let result = registry
                .call_method1("invoke", (function, tuple))
                .map_err(|e| problem_of(py, &e))?;
            Ok((from_python(&result)?, scope.take_reads()))
        })
    }
}

impl Calls for PyCalls {
    fn call(
        &self,
        _site: &CallSite,
        name: &str,
        args: &[EvalValue],
        _moment: Moment,
        reader: &mut dyn Reader,
    ) -> Result<EvalValue, Problem> {
        let key: Vec<Bits> = args.iter().map(|a| bits(a, &*reader)).collect();
        // Look for a result first. The lock is released before anything is re-read.
        let candidates = self.cache.lock().unwrap().candidates(name, &key);
        if let Some((entry, result)) = candidates.verify(reader)? {
            self.cache.lock().unwrap().hit(name, &entry);
            return Ok(result);
        }
        let generation = self.generation.load(Ordering::SeqCst);
        let (result, reads) = self.run(name, args, reader)?;
        // A function registered again while this one ran has made the result stale.
        let mut cache = self.cache.lock().unwrap();
        if self.generation.load(Ordering::SeqCst) == generation {
            cache.insert(name, key, reads, result.clone());
        } else {
            cache.count_call(name);
        }
        Ok(result)
    }

    fn has(&self, name: &str) -> bool {
        Python::attach(|py| self.lookup(py, name).is_some())
    }

    fn origin(&self, name: &str) -> Option<String> {
        Python::attach(|py| {
            let registry = self.registry.get()?.bind(py);
            registry
                .call_method1("origin", (name,))
                .ok()?
                .extract::<Option<String>>()
                .ok()?
        })
    }

    fn bake_scope(&self, active: bool) {
        self.cache.lock().unwrap().set_unbounded(active);
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }
}
