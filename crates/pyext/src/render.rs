//! Renders moments of a saved project, for the documentation tooling.

use fairyflow_server::moments::{RenderMomentsError, render_moments as render};
use pyo3::exceptions::{PyLookupError, PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyBytes;
use std::path::PathBuf;

/// Renders `moments` of `scene` (an ID or name) in the saved project at
/// `project`, each as PNG bytes `width` pixels wide. A moment is a 0-based
/// segment index and milliseconds from the segment's start, or `None` for the
/// segment's end. Uses the editor's renderer and never changes the project.
#[pyfunction]
#[pyo3(signature = (project, scene, moments, width, system_fonts=false))]
pub fn render_moments<'py>(
    py: Python<'py>,
    project: PathBuf,
    scene: String,
    moments: Vec<(usize, Option<f64>)>,
    width: u32,
    system_fonts: bool,
) -> PyResult<Vec<Bound<'py, PyBytes>>> {
    let pictures = py
        .detach(|| render(&project, &scene, &moments, width, system_fonts))
        .map_err(|error| match error {
            RenderMomentsError::UnknownScene(_) | RenderMomentsError::UnknownSegment { .. } => {
                PyLookupError::new_err(error.to_string())
            }
            RenderMomentsError::BadValue(_) => PyValueError::new_err(error.to_string()),
            other => PyRuntimeError::new_err(other.to_string()),
        })?;
    Ok(pictures.iter().map(|png| PyBytes::new(py, png)).collect())
}
