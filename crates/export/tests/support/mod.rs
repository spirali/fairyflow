//! The fixture projects, copied to a temporary folder, and a host that computes the `wave` of
//! the extras fixture without Python.

#![allow(dead_code)]

use fairyflow_core::expr::{EvalValue, Problem};
use fairyflow_core::{CallSite, Calls, Document, Moment, NoCalls, Reader, Scene};
use fairyflow_export::{ExportError, ExportReport, Request, StaleComponent, export_package};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

fn copy(from: &Path, to: &Path) {
    if from.is_dir() {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            copy(&entry.path(), &to.join(entry.file_name()));
        }
    } else {
        std::fs::copy(from, to).unwrap();
    }
}

/// A copy of the fixtures a test may change.
pub struct Project {
    pub dir: tempfile::TempDir,
    pub root: PathBuf,
}

impl Project {
    pub fn new(name: &str) -> Project {
        let dir = tempfile::tempdir().unwrap();
        for folder in [name, "export_talk_shared", "fonts"] {
            copy(&fixtures().join(folder), &dir.path().join(folder));
        }
        let root = dir.path().join(name);
        Project { dir, root }
    }

    pub fn talk() -> Project {
        Project::new("export_talk")
    }

    pub fn extras() -> Project {
        Project::new("export_extras")
    }

    pub fn document(&self) -> Document {
        fairyflow_project::open_or_create(&self.root)
            .unwrap()
            .document
    }

    /// Replaces text in a project file.
    pub fn edit(&self, file: &str, old: &str, new: &str) {
        let path = self.root.join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(old), "{file} has no {old}");
        std::fs::write(path, text.replace(old, new)).unwrap();
    }

    pub fn export(&self) -> Result<ExportReport, ExportError> {
        self.export_with(&NoCalls, &[])
    }

    pub fn export_with(
        &self,
        calls: &dyn Calls,
        stale: &[StaleComponent],
    ) -> Result<ExportReport, ExportError> {
        self.export_document(&self.document(), calls, stale)
    }

    pub fn export_document(
        &self,
        document: &Document,
        calls: &dyn Calls,
        stale: &[StaleComponent],
    ) -> Result<ExportReport, ExportError> {
        export_package(&Request {
            document,
            root: &self.root,
            target: None,
            calls,
            stale,
            interrupted: &|| false,
            system_fonts: true,
        })
    }
}

/// The phase the extras fixture keys at `PHASE_END_MS` (`scenes/waves.json`), from 0 at 0 ms.
/// It is the fixture's number, close to τ but not τ, so the lint about τ does not apply.
#[allow(clippy::approx_constant)]
pub const PHASE_END: f64 = 6.283;
/// When the extras fixture's phase reaches `PHASE_END`.
pub const PHASE_END_MS: f64 = 3000.0;

/// `wave(phase, n)` is `sin(phase * n) * 100`, as the fixture's prologue defines it.
pub fn wave(phase: f64, n: f64) -> f64 {
    (phase * n).sin() * 100.0
}

/// A host for `wave`. While baking it keeps results by argument, as the editor's does.
#[derive(Default)]
pub struct Wave {
    /// How often the function ran.
    pub runs: Cell<usize>,
    /// Raise for a phase above this.
    pub limit: Option<f64>,
    /// Register nothing.
    pub missing: bool,
    pub generation: Cell<u64>,
    pub cache: RefCell<HashMap<(u64, u64), f64>>,
}

impl Calls for Wave {
    fn call(
        &self,
        _: &CallSite,
        name: &str,
        args: &[EvalValue],
        _: Moment,
        _: &mut dyn Reader,
    ) -> Result<EvalValue, Problem> {
        if self.missing || name != "wave" {
            return Err(Problem::MissingFunction(name.to_string()));
        }
        let [EvalValue::Number(phase), EvalValue::Number(n)] = args else {
            return Err(Problem::Type("wave takes two numbers".to_string()));
        };
        if self.limit.is_some_and(|limit| *phase > limit) {
            return Err(Problem::Function(
                "ValueError: phase out of range".to_string(),
            ));
        }
        let key = (phase.to_bits(), n.to_bits());
        let value = *self.cache.borrow_mut().entry(key).or_insert_with(|| {
            self.runs.set(self.runs.get() + 1);
            wave(*phase, *n)
        });
        Ok(EvalValue::Number(value))
    }

    fn has(&self, name: &str) -> bool {
        !self.missing && name == "wave"
    }

    fn generation(&self) -> u64 {
        self.generation.get()
    }
}

/// The scenes as a package of `document` holds them: no element names a style.
pub fn flattened(document: &Document) -> Vec<Scene> {
    document
        .scenes()
        .iter()
        .map(|scene| fairyflow_core::style::flattened(document.settings(), scene.clone()))
        .collect()
}

/// The exported package, read back.
pub fn read(report: &ExportReport) -> fairyflow_package::Package {
    fairyflow_package::read(&std::fs::read(&report.path).unwrap()).unwrap()
}
