//! Exporting the working document (feature 014, R-10 and R-21).

use super::ConsoleDocument;
use ff2_export::{ExportError as Refusal, Request, export_package, export_pdf};
use pyo3::exceptions::{PyKeyboardInterrupt, PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use std::path::Path;
use std::sync::atomic::Ordering;

pyo3::create_exception!(
    ff2._native,
    ExportError,
    PyRuntimeError,
    "Why an export wrote nothing: what is missing or which functions failed."
);

/// `(path, bytes, scenes, stops, calls, warnings)`.
type Exported = (String, u64, usize, usize, usize, Vec<(String, String)>);

#[pymethods]
impl ConsoleDocument {
    /// Writes the document, as the command has it now, as a `package` or a `pdf`. The
    /// interpreter lock is released for the whole export; each function the bake calls takes
    /// it back. For a PDF, the count of stops is its number of pages.
    fn export(&self, py: Python<'_>, kind: &str, path: Option<String>) -> PyResult<Exported> {
        let write = match kind {
            "package" => export_package,
            "pdf" => export_pdf,
            other => return Err(PyValueError::new_err(format!("unknown export {other}"))),
        };
        let document = self.working.document();
        let (root, calls, interrupts) = (&self.root, &*self.calls, &*self.interrupts);
        let asked = interrupts.load(Ordering::SeqCst);
        let result = py.detach(|| {
            write(&Request {
                document,
                root,
                target: path.as_deref().map(Path::new),
                calls,
                // TODO(023-US4): the components the editor marks as stale, once 023's stale
                // check exists (feature 014, T029).
                stale: &[],
                interrupted: &|| interrupts.load(Ordering::SeqCst) != asked,
                system_fonts: true,
            })
        });
        match result {
            Ok(report) => Ok((
                report.path.display().to_string(),
                report.bytes,
                report.scenes,
                report.stops,
                report.calls,
                report.warnings,
            )),
            Err(Refusal::Interrupted) => Err(PyKeyboardInterrupt::new_err(())),
            Err(error) => Err(ExportError::new_err(format!("export_{kind}: {error}"))),
        }
    }
}
