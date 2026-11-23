//! The Python entry point. Runs the server with the GIL released, so the
//! console can run in this same process on its own thread.

mod backend;
mod cache;
mod calls;
mod generators;
mod render;
mod view;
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

/// Creates a new project in `folder` with a `theme`'s defaults: `dark` or `light`.
#[pyfunction]
fn init_project(folder: PathBuf, theme: &str) -> PyResult<()> {
    let defaults = match theme {
        "dark" => ff2_core::model::Defaults::dark(),
        "light" => ff2_core::model::Defaults::light(),
        other => {
            return Err(pyo3::exceptions::PyValueError::new_err(format!(
                "unknown theme {other:?}: use dark or light"
            )));
        }
    };
    let settings = ff2_core::Settings {
        defaults,
        ..ff2_core::Settings::default()
    };
    ff2_project::load::create_project_with(&folder, &settings)
        .map_err(|error| PyRuntimeError::new_err(error.to_string()))
}

/// Whether the document accepts `text` as a color.
#[pyfunction]
/// Whether `text` is a CSS color. Project color names are checked against the project's colors
/// by the console (feature 015).
fn is_css_color(text: &str) -> bool {
    ff2_core::Color::parse(text).is_ok()
}

#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add(
        "BUILTIN_FUNCTIONS",
        ff2_core::expr::parser::FUNCTIONS.to_vec(),
    )?;
    module.add_class::<working::ConsoleDocument>()?;
    module.add_function(wrap_pyfunction!(render::render_moments, module)?)?;
    module.add_function(wrap_pyfunction!(is_css_color, module)?)?;
    module.add_function(wrap_pyfunction!(init_project, module)?)?;
    module.add_function(wrap_pyfunction!(serve, module)?)
}
