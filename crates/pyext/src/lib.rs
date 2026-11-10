//! The Python entry point. Runs the server with the GIL released, so the
//! console can run in this same process on its own thread.

mod backend;
mod render;
mod working;

use backend::PythonBackend;
use ff2_server::{RunOptions, logging, run};
use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;
use std::path::PathBuf;

/// Serves `project` until interrupted. Calls `on_ready(url, already_running)`
/// once the editor can be opened.
#[pyfunction]
fn serve(py: Python<'_>, project: PathBuf, web_dist: PathBuf, on_ready: Py<PyAny>) -> PyResult<()> {
    logging::init();
    let backend = PythonBackend::new(project.clone());
    let options = RunOptions { project, web_dist };
    py.detach(|| {
        run(options, backend, |url, already_running| {
            Python::attach(|py| {
                if let Err(error) = on_ready.call1(py, (url, already_running)) {
                    error.print(py);
                }
            });
        })
    })
    .map_err(|error| PyRuntimeError::new_err(error.to_string()))
}

/// Whether the document accepts `text` as a color.
#[pyfunction]
fn is_color(text: &str) -> bool {
    ff2_core::Color::parse(text).is_ok()
}

#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<working::ConsoleDocument>()?;
    module.add_function(wrap_pyfunction!(render::render_moments, module)?)?;
    module.add_function(wrap_pyfunction!(is_color, module)?)?;
    module.add_function(wrap_pyfunction!(serve, module)?)
}
