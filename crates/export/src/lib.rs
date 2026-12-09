//! Export (feature 014): the whole talk as one package, or as a PDF with one page per stop.
//!
//! Both take a snapshot of the document, change nothing in it, run no generator and write
//! nothing unless everything the talk needs is there.

mod bake;
mod collect;

use collect::{Missing, evaluate_scene, load_images, sample_times};
use fairyflow_core::bake::{BakedCalls, BakedScene, has_calls};
use fairyflow_core::format::{SCHEMA_VERSION, write_scene};
use fairyflow_core::timeline::FRAMES_PER_SECOND;
use fairyflow_core::{Calls, Document, ElementId, NoCalls, Scene, SceneId, evaluate_with, stops};
use fairyflow_package::{
    FORMAT_VERSION, FallbackEntry, FontEntry, PackageManifest, PackageSettings, SceneEntry,
    baked_name, content_name,
};
use fairyflow_raster::{RenderContext, display_scene};
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

/// The extension of a package.
pub const PACKAGE_EXTENSION: &str = "ffpkg";
/// The extension of a PDF.
pub const PDF_EXTENSION: &str = "pdf";

/// A component the editor marks as stale: its stored output is exported as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleComponent {
    pub scene: SceneId,
    pub element: ElementId,
    pub reason: String,
}

/// What an export wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportReport {
    /// The absolute path written.
    pub path: PathBuf,
    pub bytes: u64,
    pub scenes: usize,
    /// The stops of the talk, which are also the pages of its PDF.
    pub stops: usize,
    /// How many calls to Python functions the bake made.
    pub calls: usize,
    /// `(scene name, message)`.
    pub warnings: Vec<(String, String)>,
    /// How often a formula was typeset, for tests.
    #[doc(hidden)]
    pub formulas_typeset: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MissingKind {
    Image,
    /// A file an SVG links to; the item's name says which.
    Linked,
    Font,
}

/// Something the talk uses that is not there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingItem {
    pub kind: MissingKind,
    /// The image path or font family as the talk writes it.
    pub name: String,
    pub reason: String,
    /// The names of the scenes using it, sorted.
    pub scenes: Vec<String>,
}

impl fmt::Display for MissingItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let scenes = self.scenes.join(", ");
        let (name, reason) = (&self.name, &self.reason);
        match self.kind {
            MissingKind::Image => write!(f, "image \"{name}\": {reason} (scenes: {scenes})"),
            MissingKind::Linked => write!(f, "image {name}: {reason} (scenes: {scenes})"),
            MissingKind::Font => write!(f, "font \"{name}\": {reason} (scenes: {scenes})"),
        }
    }
}

/// A Python function that failed while the talk was baked.
#[derive(Debug, Clone, PartialEq)]
pub enum BakeProblem {
    MissingFunction {
        scene: String,
        function: String,
        used_by: Vec<String>,
    },
    Failure {
        scene: String,
        /// From the scene's start.
        seconds: f64,
        /// The element and property, as `dot.y`.
        at: String,
        problem: String,
    },
}

impl fmt::Display for BakeProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BakeProblem::MissingFunction {
                scene,
                function,
                used_by,
            } => write!(
                f,
                "scene \"{scene}\": {function}() is not registered (used by {})",
                used_by.join(", ")
            ),
            BakeProblem::Failure {
                scene,
                seconds,
                at,
                problem,
            } => write!(f, "scene \"{scene}\" at {seconds:.3} s: {at}: {problem}"),
        }
    }
}

/// Why nothing was exported.
#[derive(Debug, Clone, PartialEq)]
pub enum ExportError {
    /// Images or fonts are missing; function failures found in the same pass are listed too.
    Missing {
        items: Vec<MissingItem>,
        bake: Vec<BakeProblem>,
    },
    /// Functions failed, and nothing is missing.
    Bake(Vec<BakeProblem>),
    EmptyProject,
    Write {
        path: PathBuf,
        message: String,
    },
    Interrupted,
    /// Formulas that do not typeset, each as `scene "…", element …: line L, column C: why`.
    Formulas(Vec<String>),
    /// The PDF could not be made.
    Pdf(String),
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let list = |f: &mut fmt::Formatter<'_>,
                    what: &str,
                    items: &[MissingItem],
                    bake: &[BakeProblem]| {
            let count = items.len() + bake.len();
            let plural = if count == 1 { "" } else { "s" };
            write!(f, "{count} {what}{plural}, nothing was written:")?;
            for item in items {
                write!(f, "\n  {item}")?;
            }
            for problem in bake {
                write!(f, "\n  {problem}")?;
            }
            Ok(())
        };
        match self {
            ExportError::Missing { items, bake } if bake.is_empty() => {
                list(f, "missing item", items, bake)
            }
            ExportError::Missing { items, bake } => list(f, "problem", items, bake),
            ExportError::Bake(bake) => list(f, "problem", &[], bake),
            ExportError::EmptyProject => {
                f.write_str("the project has no scenes, nothing was written")
            }
            ExportError::Write { path, message } => write!(
                f,
                "could not write {}: {message}; the old file was left unchanged",
                path.display()
            ),
            ExportError::Interrupted => f.write_str("interrupted, nothing was written"),
            ExportError::Formulas(problems) => {
                let plural = if problems.len() == 1 { "" } else { "s" };
                write!(
                    f,
                    "{} problem{plural}, nothing was written:",
                    problems.len()
                )?;
                problems
                    .iter()
                    .try_for_each(|problem| write!(f, "\n  {problem}"))
            }
            ExportError::Pdf(message) => write!(f, "{message}; nothing was written"),
        }
    }
}

impl std::error::Error for ExportError {}

/// What an export is asked to do, whatever it writes.
pub struct Request<'a> {
    pub document: &'a Document,
    /// The project folder.
    pub root: &'a Path,
    /// Where to write: `export/<project-folder-name>.<extension>` without one. A relative path
    /// is relative to the project folder, and a missing extension is added.
    pub target: Option<&'a Path>,
    /// The functions registered from Python.
    pub calls: &'a dyn Calls,
    pub stale: &'a [StaleComponent],
    /// Asked between steps; `true` stops the export with nothing written.
    pub interrupted: &'a dyn Fn() -> bool,
    /// Whether the system's fonts are used, as the editor uses them.
    pub system_fonts: bool,
}

/// The file to write, and whether it is in the default folder, which is made when missing.
fn target_of(root: &Path, target: Option<&Path>, extension: &str) -> (PathBuf, bool) {
    let root = std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf());
    match target {
        Some(target) => {
            let mut path = root.join(target);
            if path.extension().is_none_or(|e| e != extension) {
                let mut name = path.into_os_string();
                name.push(".");
                name.push(extension);
                path = PathBuf::from(name);
            }
            (path, false)
        }
        None => {
            // The folder's real name, also when it is given as `.` or through a link.
            let real = root.canonicalize().unwrap_or_else(|_| root.clone());
            let name = real
                .file_name()
                .map_or_else(|| "talk".to_string(), |n| n.to_string_lossy().into_owned());
            (
                root.join("export").join(format!("{name}.{extension}")),
                true,
            )
        }
    }
}

/// A talk that has passed every check, ready to be written.
struct Prepared {
    context: RenderContext,
    images: collect::Images,
    formulas: collect::Formulas,
    baked: BTreeMap<SceneId, BakedScene>,
    calls: usize,
    warnings: Vec<(String, String)>,
}

/// The 30 fps grid of a segment, with its end.
fn frame_times(scene: &Scene, segment: usize) -> Vec<f64> {
    let duration = f64::from(scene.durations()[segment]);
    let frame = 1000.0 / FRAMES_PER_SECOND;
    let mut times = sample_times(scene, segment);
    times.extend(
        (0..)
            .map(|k| f64::from(k) * frame)
            .take_while(|t| *t < duration),
    );
    times.sort_by(f64::total_cmp);
    times.dedup();
    times
}

/// The check pass and the bake: everything an export needs, or everything that is wrong.
fn prepare(request: &Request<'_>) -> Result<Prepared, ExportError> {
    let document = request.document;
    let interrupted = request.interrupted;
    let stop = || {
        if interrupted() {
            Err(ExportError::Interrupted)
        } else {
            Ok(())
        }
    };
    if document.scenes().is_empty() {
        return Err(ExportError::EmptyProject);
    }
    stop()?;
    let (context, _) = RenderContext::for_project(
        request.root,
        &document.settings().fonts,
        request.system_fonts,
    );
    context.set_typesetter(Some(fairyflow_math::shared()));
    context.record_fonts(true);
    let mut missing = Missing::default();
    let images = load_images(document, &context, &mut missing, interrupted);
    let mut errors = BTreeMap::new();
    for scene in document.scenes() {
        stop()?;
        errors.insert(
            scene.id().clone(),
            evaluate_scene(
                document,
                &context,
                scene.id(),
                &NoCalls,
                &sample_times,
                &mut missing,
                interrupted,
            ),
        );
    }
    stop()?;
    let bakes = bake::bake_all(document, &context, request.calls, interrupted);
    stop()?;
    // With the results in hand, text that depends on them is laid out as it will be shown, and
    // the errors of those scenes are the ones the talk will really have.
    if bakes.problems.is_empty() {
        for scene in document.scenes().iter().filter(|s| has_calls(s)) {
            stop()?;
            let Some(baked) = bakes.scenes.get(scene.id()) else {
                continue;
            };
            errors.insert(
                scene.id().clone(),
                evaluate_scene(
                    document,
                    &context,
                    scene.id(),
                    &BakedCalls { baked },
                    &frame_times,
                    &mut missing,
                    interrupted,
                ),
            );
        }
        stop()?;
    }
    let items = missing.into_items();
    if !items.is_empty() {
        return Err(ExportError::Missing {
            items,
            bake: bakes.problems,
        });
    }
    if !bakes.problems.is_empty() {
        return Err(ExportError::Bake(bakes.problems));
    }
    let mut warnings = Vec::new();
    for scene in document.scenes() {
        let name = scene.name().to_string();
        if let Some(found) = errors.remove(scene.id()) {
            warnings.extend(found.messages().into_iter().map(|m| (name.clone(), m)));
        }
        for stale in request.stale.iter().filter(|s| s.scene == *scene.id()) {
            let label =
                collect::label(scene, stale.element).unwrap_or_else(|| stale.element.to_string());
            warnings.push((
                name.clone(),
                format!("component {label} is stale ({})", stale.reason),
            ));
        }
    }
    let formulas = collect::collect_formulas(document, &context, interrupted);
    stop()?;
    Ok(Prepared {
        context,
        images,
        formulas,
        baked: bakes.scenes,
        calls: bakes.calls,
        warnings,
    })
}

/// Writes `bytes` to the target, which keeps its old content unless all of the new one is there.
fn write_file(path: &Path, default_folder: bool, bytes: &[u8]) -> Result<(), ExportError> {
    let failed = |error: std::io::Error| ExportError::Write {
        path: path.to_path_buf(),
        message: error.to_string(),
    };
    if default_folder && let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    fairyflow_project::atomic::write_atomic(path, bytes).map_err(|error| {
        // The unfinished copy is of no use to anyone.
        let _ = std::fs::remove_file(fairyflow_project::atomic::temp_path(path));
        failed(error)
    })
}

fn font_extension(data: &[u8]) -> &'static str {
    if data.starts_with(b"ttcf") {
        "ttc"
    } else if data.starts_with(b"OTTO") {
        "otf"
    } else {
        "ttf"
    }
}

fn package_bytes(document: &Document, prepared: &Prepared) -> Vec<u8> {
    let (generic_families, fallbacks) = prepared.context.recorded_resolution();
    let mut fonts = BTreeMap::new();
    let mut font_entries: Vec<FontEntry> = prepared
        .context
        .recorded_fonts()
        .into_iter()
        .map(|font| {
            let file = content_name("fonts", &font.data, font_extension(&font.data));
            fonts.insert(file.clone(), font.data.to_vec());
            FontEntry {
                file,
                index: font.index,
                family: font.family,
            }
        })
        .collect();
    font_entries.sort_by(|a, b| (&a.file, a.index).cmp(&(&b.file, b.index)));

    let stops = stops(document);
    let mut scene_files = Vec::new();
    let mut scene_entries = Vec::new();
    for (index, scene) in document.scenes().iter().enumerate() {
        let file = format!("scenes/{index:03}.json");
        let flat = fairyflow_core::style::flattened(document.settings(), scene.clone());
        scene_files.push((file.clone(), write_scene(&flat)));
        scene_entries.push(SceneEntry {
            file,
            id: scene.id().clone(),
            name: scene.name().to_string(),
            stops: stops.iter().filter(|s| s.scene == index).count(),
            baked: prepared
                .baked
                .contains_key(scene.id())
                .then(|| baked_name(scene.id())),
        });
    }
    let manifest = PackageManifest {
        format_version: FORMAT_VERSION,
        schema_version: SCHEMA_VERSION,
        generator: format!("fairyflow {}", env!("CARGO_PKG_VERSION")),
        resolution: document.settings().resolution,
        settings: PackageSettings::from_settings(document.settings()),
        scenes: scene_entries,
        images: prepared.images.by_path.clone(),
        fonts: font_entries,
        generic_families,
        fallbacks: fallbacks
            .into_iter()
            .map(|(script, locale, families)| FallbackEntry {
                script,
                locale,
                families,
            })
            .collect(),
        typst_version: fairyflow_math::TYPST_VERSION.to_string(),
        formulas: prepared.formulas.by_source.clone(),
    };
    let baked: Vec<(SceneId, BakedScene)> = prepared
        .baked
        .iter()
        .map(|(id, baked)| (id.clone(), baked.clone()))
        .collect();
    let images: Vec<(String, Vec<u8>)> = prepared
        .images
        .entries
        .iter()
        .map(|(name, bytes)| (name.clone(), bytes.clone()))
        .collect();
    let fonts: Vec<(String, Vec<u8>)> = fonts.into_iter().collect();
    let formulas: Vec<(String, Vec<u8>)> = prepared
        .formulas
        .entries
        .iter()
        .map(|(name, bytes)| (name.clone(), bytes.clone()))
        .collect();
    fairyflow_package::write(&manifest, &scene_files, &baked, &images, &fonts, &formulas)
}

/// Refuses the export for the failed formulas `refused` picks.
fn refuse_formulas(
    prepared: &Prepared,
    refused: impl Fn(&collect::FailedFormula) -> bool,
) -> Result<(), ExportError> {
    let problems: Vec<String> = prepared
        .formulas
        .failed
        .iter()
        .filter(|failed| refused(failed))
        .map(|failed| format!("scene \"{}\", {}", failed.scene, failed.problem))
        .collect();
    if problems.is_empty() {
        Ok(())
    } else {
        Err(ExportError::Formulas(problems))
    }
}

/// Writes the whole talk as one package (FR-001 to FR-011).
pub fn export_package(request: &Request<'_>) -> Result<ExportReport, ExportError> {
    let (path, default_folder) = target_of(request.root, request.target, PACKAGE_EXTENSION);
    let prepared = prepare(request)?;
    // A player cannot typeset, so a package never holds a placeholder for a formula.
    refuse_formulas(&prepared, |_| true)?;
    let bytes = package_bytes(request.document, &prepared);
    if (request.interrupted)() {
        return Err(ExportError::Interrupted);
    }
    write_file(&path, default_folder, &bytes)?;
    Ok(ExportReport {
        path,
        bytes: bytes.len() as u64,
        scenes: request.document.scenes().len(),
        stops: stops(request.document).len(),
        calls: prepared.calls,
        warnings: prepared.warnings,
        formulas_typeset: prepared.context.formula_typeset_count(),
    })
}

/// Writes a PDF of the talk with one page per stop (FR-028 to FR-031), with the same checks
/// and bake as a package. In the report, `stops` is the number of pages.
pub fn export_pdf(request: &Request<'_>) -> Result<ExportReport, ExportError> {
    let (path, default_folder) = target_of(request.root, request.target, PDF_EXTENSION);
    let mut prepared = prepare(request)?;
    // A formula the file has wrong is a placeholder in the pages, as on the canvas (feature
    // 031, FR-017); one that only this machine could not typeset in time stops the export.
    refuse_formulas(&prepared, |failed| !failed.deterministic)?;
    let wrong = prepared.formulas.failed.iter();
    prepared
        .warnings
        .extend(wrong.map(|failed| (failed.scene.clone(), failed.problem.clone())));
    let document = request.document;
    let all = stops(document);
    let settings = document.settings();
    let mut pages = Vec::with_capacity(all.len());
    for stop in &all {
        if (request.interrupted)() {
            return Err(ExportError::Interrupted);
        }
        let scene = &document.scenes()[stop.scene];
        let calls: Box<dyn Calls + '_> = match prepared.baked.get(scene.id()) {
            Some(baked) => Box::new(BakedCalls { baked }),
            None => Box::new(NoCalls),
        };
        // As the player shows the stop: its baked values, at its place in the talk.
        let resolved = evaluate_with(
            scene,
            settings,
            stop.segment,
            stop.ms,
            &prepared.context,
            &*calls,
            &document.place_for(scene),
            false,
        );
        pages.push(display_scene(&prepared.context, &resolved, settings));
    }
    let (width, height) = settings.resolution;
    let bytes = fairyflow_pdf::render_pdf_while(
        &pages,
        &prepared.context,
        (width as f32, height as f32),
        &|| !(request.interrupted)(),
    )
    .map_err(|error| ExportError::Pdf(error.to_string()))?
    .ok_or(ExportError::Interrupted)?;
    write_file(&path, default_folder, &bytes)?;
    Ok(ExportReport {
        path,
        bytes: bytes.len() as u64,
        scenes: document.scenes().len(),
        stops: all.len(),
        calls: prepared.calls,
        warnings: prepared.warnings,
        formulas_typeset: prepared.context.formula_typeset_count(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_with_no_scenes_is_not_exported() {
        let request = Request {
            document: &Document::default(),
            root: Path::new("/nowhere"),
            target: None,
            calls: &NoCalls,
            stale: &[],
            interrupted: &|| false,
            system_fonts: false,
        };
        assert_eq!(export_package(&request), Err(ExportError::EmptyProject));
    }

    #[test]
    fn the_target_is_in_the_export_folder_unless_a_path_is_given() {
        let root = Path::new("/talks/my_talk");
        assert_eq!(
            target_of(root, None, "ffpkg"),
            (PathBuf::from("/talks/my_talk/export/my_talk.ffpkg"), true)
        );
        for (given, wanted) in [
            ("talk.ffpkg", "/talks/my_talk/talk.ffpkg"),
            ("out/talk", "/talks/my_talk/out/talk.ffpkg"),
            ("talk.v2", "/talks/my_talk/talk.v2.ffpkg"),
            ("/tmp/elsewhere.ffpkg", "/tmp/elsewhere.ffpkg"),
        ] {
            assert_eq!(
                target_of(root, Some(Path::new(given)), "ffpkg"),
                (PathBuf::from(wanted), false),
                "{given}"
            );
        }
    }

    #[test]
    fn errors_list_every_item() {
        let item = MissingItem {
            kind: MissingKind::Image,
            name: "assets/logo.svg".to_string(),
            reason: "not found".to_string(),
            scenes: vec!["intro".to_string(), "outro".to_string()],
        };
        let font = MissingItem {
            kind: MissingKind::Font,
            name: "Fira Sans".to_string(),
            reason: "font not found".to_string(),
            scenes: vec!["results".to_string()],
        };
        let error = ExportError::Missing {
            items: vec![item, font],
            bake: Vec::new(),
        };
        assert_eq!(
            error.to_string(),
            "2 missing items, nothing was written:\n  \
             image \"assets/logo.svg\": not found (scenes: intro, outro)\n  \
             font \"Fira Sans\": font not found (scenes: results)"
        );
        let error = ExportError::Bake(vec![
            BakeProblem::Failure {
                scene: "waves".to_string(),
                seconds: 1.2333,
                at: "dot.y".to_string(),
                problem: "wave() raised ValueError: phase out of range".to_string(),
            },
            BakeProblem::MissingFunction {
                scene: "waves".to_string(),
                function: "wave".to_string(),
                used_by: vec!["dot.y".to_string(), "label.x".to_string()],
            },
        ]);
        assert_eq!(
            error.to_string(),
            "2 problems, nothing was written:\n  \
             scene \"waves\" at 1.233 s: dot.y: wave() raised ValueError: phase out of range\n  \
             scene \"waves\": wave() is not registered (used by dot.y, label.x)"
        );
    }
}
