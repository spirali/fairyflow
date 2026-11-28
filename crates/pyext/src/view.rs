//! `ElementView`: an element passed to a Python function (feature 021, research R-05).
//!
//! A view reads lazily through the resolver that is evaluating the call, so reading what the
//! bound property depends on is found as a cycle exactly as an expression would find it. Every
//! read is recorded, and the cache uses the reads to decide whether a result still holds.
//! Views are read-only and valid only during the call.

use crate::cache::{ReadWhat, RecordedRead, Seen, bits};
use fairyflow_core::Reader;
use fairyflow_core::expr::{EvalValue, Problem};
use pyo3::IntoPyObjectExt;
use pyo3::exceptions::{PyAttributeError, PyKeyError, PyRuntimeError, PyTypeError};
use pyo3::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const EXPIRED: &str = "element view used after its call returned";

/// What the views of one call share: the reader, while the call runs, and what was read.
pub struct ViewScope {
    reader: Cell<Option<*mut (dyn Reader + 'static)>>,
    reads: RefCell<Vec<RecordedRead>>,
}

/// Clears the reader when dropped, including when the call unwinds.
pub struct Open(Rc<ViewScope>);

impl Drop for Open {
    fn drop(&mut self) {
        self.0.reader.set(None);
    }
}

impl ViewScope {
    /// Opens a scope over `reader` until the returned guard is dropped.
    pub fn open(reader: &mut dyn Reader) -> (Rc<ViewScope>, Open) {
        // SAFETY: the pointer is only dereferenced in `with`, and the guard clears it before
        // `reader`'s borrow ends (`PyCalls::run` keeps the guard inside the call).
        let erased: *mut (dyn Reader + 'static) =
            unsafe { std::mem::transmute::<&mut dyn Reader, *mut (dyn Reader + 'static)>(reader) };
        let scope = Rc::new(ViewScope {
            reader: Cell::new(Some(erased)),
            reads: RefCell::new(Vec::new()),
        });
        let guard = Open(Rc::clone(&scope));
        (scope, guard)
    }

    pub fn take_reads(&self) -> Vec<RecordedRead> {
        std::mem::take(&mut *self.reads.borrow_mut())
    }

    fn with<R>(&self, f: impl FnOnce(&mut dyn Reader) -> R) -> PyResult<R> {
        let ptr = self
            .reader
            .get()
            .ok_or_else(|| PyRuntimeError::new_err(EXPIRED))?;
        // SAFETY: `open` set the pointer from a live `&mut dyn Reader` and its guard clears it
        // before that borrow ends, so it is valid here. Calls nested inside `f` take their own
        // reborrows of the same reader, in stack order.
        Ok(f(unsafe { &mut *ptr }))
    }
}

/// A read-only element, valid during one call.
#[pyclass(unsendable, module = "fairyflow._native")]
pub struct ElementView {
    element: usize,
    scope: Rc<ViewScope>,
}

impl ElementView {
    pub fn new(element: usize, scope: Rc<ViewScope>) -> ElementView {
        ElementView { element, scope }
    }

    fn id(&self) -> PyResult<Option<fairyflow_core::ElementId>> {
        self.scope.with(|r| r.id(self.element))
    }

    fn name_of(&self) -> String {
        self.scope
            .with(|r| match r.member(self.element, "name", &[]) {
                Ok(EvalValue::Str(s)) => s,
                _ => String::new(),
            })
            .unwrap_or_default()
    }

    /// Reads `member`, records it, and turns the value into a Python one.
    fn read<'py>(
        &self,
        py: Python<'py>,
        member: &str,
        args: Vec<EvalValue>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let element = self.id()?;
        let outcome = self.scope.with(|r| {
            let value = r.member(self.element, member, &args);
            let seen = match &value {
                Ok(v) => Seen::Value(bits(v, &*r)),
                Err(_) => Seen::Failed,
            };
            (value, seen)
        })?;
        let (value, seen) = outcome;
        self.scope.reads.borrow_mut().push(RecordedRead {
            element,
            what: ReadWhat::Member(member.to_string(), args),
            seen,
        });
        match value {
            Ok(value) => self.to_py(py, &value, member),
            Err(Problem::Cycle) => Err(cycle_error(py)),
            Err(problem) => Err(PyAttributeError::new_err(format!(
                "{} has no `{member}`: {problem}",
                self.name_of()
            ))),
        }
    }

    fn to_py<'py>(
        &self,
        py: Python<'py>,
        value: &EvalValue,
        member: &str,
    ) -> PyResult<Bound<'py, PyAny>> {
        match value {
            EvalValue::Number(n) => n.into_bound_py_any(py),
            EvalValue::Point(x, y) => (*x, *y).into_bound_py_any(py),
            EvalValue::Color(c) => c.to_string().into_bound_py_any(py),
            EvalValue::Bool(b) => b.into_bound_py_any(py),
            EvalValue::Str(s) => s.as_str().into_bound_py_any(py),
            EvalValue::Element(index) => {
                Bound::new(py, ElementView::new(*index, Rc::clone(&self.scope)))
                    .map(|v| v.into_any())
            }
            other => Err(PyTypeError::new_err(format!(
                "`{member}` is a {}, which a function cannot read",
                other.type_name()
            ))),
        }
    }

    fn children_info(&self) -> PyResult<Vec<fairyflow_core::ChildInfo>> {
        let element = self.id()?;
        let outcome = self.scope.with(|r| r.children(self.element))?;
        let seen = match &outcome {
            Ok(children) => Seen::Children(
                children
                    .iter()
                    .map(|c| (c.id, c.name.clone(), c.visible))
                    .collect(),
            ),
            Err(_) => Seen::Failed,
        };
        self.scope.reads.borrow_mut().push(RecordedRead {
            element,
            what: ReadWhat::Children,
            seen,
        });
        outcome.map_err(|p| PyRuntimeError::new_err(p.to_string()))
    }
}

fn cycle_error(py: Python<'_>) -> PyErr {
    match py
        .import("fairyflow.console.functions")
        .and_then(|m| m.getattr("CycleError"))
    {
        Ok(class) => {
            match class.call1(("reading this would make the bound property depend on itself",)) {
                Ok(instance) => PyErr::from_value(instance),
                Err(error) => error,
            }
        }
        Err(error) => error,
    }
}

#[pymethods]
impl ElementView {
    fn __getattr__<'py>(&self, py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        if name.starts_with('_') {
            return Err(PyAttributeError::new_err(name.to_string()));
        }
        self.read(py, name, Vec::new())
    }

    fn __setattr__(&self, name: &str, _value: Bound<'_, PyAny>) -> PyResult<()> {
        Err(PyAttributeError::new_err(format!(
            "an element view is read-only; cannot set `{name}`"
        )))
    }

    fn __delattr__(&self, name: &str) -> PyResult<()> {
        Err(PyAttributeError::new_err(format!(
            "an element view is read-only; cannot delete `{name}`"
        )))
    }

    /// The point at fractions `fx`, `fy` of the element's box.
    fn point<'py>(&self, py: Python<'py>, fx: f64, fy: f64) -> PyResult<Bound<'py, PyAny>> {
        self.read(
            py,
            "point",
            vec![EvalValue::Number(fx), EvalValue::Number(fy)],
        )
    }

    #[getter]
    fn children<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        self.children_info()?
            .into_iter()
            .map(|c| {
                Bound::new(py, ElementView::new(c.index, Rc::clone(&self.scope)))
                    .map(|v| v.into_any())
            })
            .collect()
    }

    fn child<'py>(&self, py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        let found = self.children_info()?.into_iter().find(|c| c.name == name);
        match found {
            Some(c) => Bound::new(py, ElementView::new(c.index, Rc::clone(&self.scope)))
                .map(|v| v.into_any()),
            None => Err(PyKeyError::new_err(format!(
                "{} has no child '{name}'",
                self.name_of()
            ))),
        }
    }

    fn __repr__(&self) -> String {
        match self.id() {
            Ok(Some(id)) => format!("<element view {id}>"),
            Ok(None) => "<element view slide>".to_string(),
            Err(_) => "<expired element view>".to_string(),
        }
    }
}
