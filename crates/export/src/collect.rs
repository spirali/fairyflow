//! The check pass (feature 014, R-06 and R-08): which fonts and images the talk uses, what is
//! missing, and the editor's own errors, found by evaluating every scene as the editor does.

use crate::{MissingItem, MissingKind};
use fairyflow_core::eval::Diagnostic;
use fairyflow_core::expr::Problem;
use fairyflow_core::model::bake_formulas;
use fairyflow_core::{Calls, Document, ElementKind, Scene, SceneId, evaluate_with};
use fairyflow_package::{FormulaEntry, ImageEntry, ImageFormat, content_name};
use fairyflow_raster::{RenderContext, image_cache};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The images of the talk, as a package stores them.
#[derive(Default)]
pub(crate) struct Images {
    /// By image path as the scenes write it.
    pub by_path: BTreeMap<String, ImageEntry>,
    /// Entry name to content.
    pub entries: BTreeMap<String, Vec<u8>>,
}

/// What the scenes using something are called.
type Users = BTreeSet<String>;

/// Everything missing, with the scenes that use it.
#[derive(Default)]
pub(crate) struct Missing(BTreeMap<(MissingKind, String), (String, Users)>);

impl Missing {
    fn add(&mut self, kind: MissingKind, name: &str, reason: &str, scene: &str) {
        self.0
            .entry((kind, name.to_string()))
            .or_insert_with(|| (reason.to_string(), Users::new()))
            .1
            .insert(scene.to_string());
    }

    pub fn into_items(self) -> Vec<MissingItem> {
        self.0
            .into_iter()
            .map(|((kind, name), (reason, scenes))| MissingItem {
                kind,
                name,
                reason,
                scenes: scenes.into_iter().collect(),
            })
            .collect()
    }
}

/// The image paths a scene refers to, components' children included.
fn image_paths(scene: &Scene) -> BTreeSet<String> {
    let mut paths = BTreeSet::new();
    scene.walk(&mut |element| {
        if let ElementKind::Image(image) = element.kind() {
            paths.insert(image.path().to_string());
        }
    });
    paths
}

/// The formulas of the talk, as a package stores them, and those without a drawing.
#[derive(Default)]
pub(crate) struct Formulas {
    /// By source.
    pub by_source: BTreeMap<String, FormulaEntry>,
    /// Entry name to drawing; sources with the same drawing share one.
    pub entries: BTreeMap<String, Vec<u8>>,
    /// Each in the order met, once.
    pub failed: Vec<FailedFormula>,
}

/// A formula that does not typeset, at the first scene and element that has it.
pub(crate) struct FailedFormula {
    pub scene: String,
    /// `element NAME: line L, column C: why`.
    pub problem: String,
    /// Whether the source always has the problem, rather than this machine at this moment.
    pub deterministic: bool,
}

/// Typesets every formula of the talk, each source once, those in components' stored output
/// over time included.
pub(crate) fn collect_formulas(
    document: &Document,
    context: &RenderContext,
    interrupted: &dyn Fn() -> bool,
) -> Formulas {
    let mut formulas = Formulas::default();
    let mut seen = BTreeSet::new();
    for scene in document.scenes() {
        scene.walk(&mut |element| {
            let mut visit = |source: &str| {
                if source.trim().is_empty() || interrupted() || !seen.insert(source.to_string()) {
                    return;
                }
                match &*context.formula(source) {
                    Ok(formula) => {
                        let typeset = &formula.typeset;
                        let bytes = typeset.svg.as_bytes().to_vec();
                        let file = content_name("formulas", &bytes, "svg");
                        formulas.entries.insert(file.clone(), bytes);
                        let entry = FormulaEntry {
                            file,
                            width: typeset.width,
                            height: typeset.height,
                            baseline: typeset.baseline,
                        };
                        formulas.by_source.insert(source.to_string(), entry);
                    }
                    Err(error) => {
                        let again = if error.is_deterministic() {
                            ""
                        } else {
                            " (try exporting again)"
                        };
                        formulas.failed.push(FailedFormula {
                            scene: scene.name().to_string(),
                            problem: format!(
                                "element {}: line {}, column {}: {}{again}",
                                element.label(),
                                error.line,
                                error.column,
                                error.message,
                            ),
                            deterministic: error.is_deterministic(),
                        });
                    }
                }
            };
            match element.kind() {
                ElementKind::Math(math) => visit(&math.source),
                ElementKind::Component(component) => {
                    if let Some(bake) = &component.bake {
                        bake_formulas(bake, &mut visit);
                    }
                }
                _ => {}
            }
        });
    }
    formulas
}

/// The format of a linked file, from its content.
fn extension_of(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"\x89PNG") {
        "png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "jpeg"
    } else if bytes.starts_with(b"GIF8") {
        "gif"
    } else if bytes.starts_with(b"RIFF") {
        "webp"
    } else {
        "svg"
    }
}

/// How an image file is stored: its format and bytes. A Krita drawing is stored as its merged
/// image; everything else unchanged.
fn stored_form(extension: &str, bytes: Vec<u8>) -> Option<(ImageFormat, Vec<u8>)> {
    match extension {
        "png" => Some((ImageFormat::Png, bytes)),
        "jpg" | "jpeg" => Some((ImageFormat::Jpeg, bytes)),
        "svg" | "svgz" => Some((ImageFormat::Svg, bytes)),
        "ora" => Some((ImageFormat::Ora, bytes)),
        "kra" => {
            let merged = fairyflow_assets::kra::read_merged_image(&bytes).ok()?;
            let mut png = std::io::Cursor::new(Vec::new());
            merged.write_to(&mut png, image::ImageFormat::Png).ok()?;
            Some((ImageFormat::Png, png.into_inner()))
        }
        _ => None,
    }
}

/// Reads every image the document uses into `context`, so evaluation sees exactly the bytes
/// that are stored, and reports the ones that cannot be.
pub(crate) fn load_images(
    document: &Document,
    context: &RenderContext,
    missing: &mut Missing,
    interrupted: &dyn Fn() -> bool,
) -> Images {
    let mut users: BTreeMap<String, Users> = BTreeMap::new();
    for scene in document.scenes() {
        for path in image_paths(scene) {
            users
                .entry(path)
                .or_default()
                .insert(scene.name().to_string());
        }
    }
    let mut images = Images::default();
    for (path, scenes) in users {
        if interrupted() {
            break;
        }
        let mut report = |kind, name: &str, reason: &str| {
            for scene in &scenes {
                missing.add(kind, name, reason, scene);
            }
        };
        let file = image_cache::image_file(context, &path);
        let Ok(bytes) = std::fs::read(&file) else {
            report(MissingKind::Image, &path, "not found");
            continue;
        };
        let extension = Path::new(&path)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let decoded = image_cache::decode_as(context, &file, &extension, bytes.clone());
        let (Ok(decoded), Some((format, stored))) = (decoded, stored_form(&extension, bytes))
        else {
            report(MissingKind::Image, &path, "could not be decoded");
            continue;
        };
        image_cache::install(context, &file, decoded);

        let linked = context.recorded_svg_links(&path);
        let mut links = BTreeMap::new();
        for (href, data) in &linked.found {
            let name = content_name("images", data, extension_of(data));
            images.entries.insert(name.clone(), data.to_vec());
            links.insert(href.clone(), name);
        }
        for href in &linked.missing {
            let item = format!("\"{href}\" (linked from \"{path}\")");
            report(MissingKind::Linked, &item, "not found");
        }
        let name = content_name("images", &stored, format.extension());
        images.entries.insert(name.clone(), stored);
        images.by_path.insert(
            path,
            ImageEntry {
                file: name,
                format,
                links,
            },
        );
    }
    images
}

/// What the editor would report as wrong in one scene.
#[derive(Default)]
pub(crate) struct SceneErrors {
    /// `element.property` of each binding in a cycle.
    cycles: BTreeSet<String>,
    others: BTreeSet<String>,
}

impl SceneErrors {
    pub fn messages(self) -> Vec<String> {
        let mut out = Vec::new();
        if !self.cycles.is_empty() {
            let cycles: Vec<String> = self.cycles.into_iter().collect();
            let list = match cycles.split_last() {
                Some((last, rest)) if !rest.is_empty() => {
                    format!("{} and {last}", rest.join(", "))
                }
                _ => cycles.join(""),
            };
            out.push(format!("cycle between the bindings of {list}"));
        }
        out.extend(self.others);
        out
    }
}

/// The moments at which a segment is looked at: its start, middle and end, and each time a key
/// sets a value. Every element lives for at least one whole segment, and fonts are not animated.
pub(crate) fn sample_times(scene: &Scene, segment: usize) -> Vec<f64> {
    let duration = f64::from(scene.durations()[segment]);
    let id = scene.segments()[segment].id();
    let mut times = vec![0.0, duration / 2.0, duration];
    let mut add = |keys: &[fairyflow_core::Key]| {
        times.extend(
            keys.iter()
                .filter(|k| k.seg == *id)
                .map(|k| f64::from(k.at)),
        );
    };
    scene.walk(&mut |element| {
        for track in element.tracks().values() {
            add(track);
        }
        for variable in element.vars().values() {
            if let fairyflow_core::VarValue::Keys(track) = &variable.value {
                add(track);
            }
        }
    });
    for variable in scene.vars().values() {
        if let fairyflow_core::VarValue::Keys(track) = &variable.value {
            add(track);
        }
    }
    times.sort_by(f64::total_cmp);
    times.dedup();
    times
}

/// Evaluates `scene` at `times` of each segment, so its text is laid out while the recorder is
/// on, and adds the fonts it misses to `missing`. Returns the editor's errors in the scene.
#[allow(clippy::too_many_arguments)]
pub(crate) fn evaluate_scene(
    document: &Document,
    context: &RenderContext,
    id: &SceneId,
    calls: &dyn Calls,
    times: &dyn Fn(&Scene, usize) -> Vec<f64>,
    missing: &mut Missing,
    interrupted: &dyn Fn() -> bool,
) -> SceneErrors {
    let mut errors = SceneErrors::default();
    let Some(scene) = document.scene(id) else {
        return errors;
    };
    let place = document.place_for(scene);
    for segment in 0..scene.segments().len() {
        for t in times(scene, segment) {
            if interrupted() {
                return errors;
            }
            let resolved = evaluate_with(
                scene,
                document.settings(),
                segment,
                t,
                context,
                calls,
                &place,
                false,
            );
            for diagnostic in &resolved.diagnostics {
                match diagnostic {
                    Diagnostic::MissingFont { font, .. } => {
                        missing.add(MissingKind::Font, font, "font not found", scene.name());
                    }
                    Diagnostic::Expression {
                        element,
                        property,
                        problem,
                    } => {
                        let at = match element.and_then(|id| label(scene, id)) {
                            Some(label) => format!("{label}.{property}"),
                            None => property.clone(),
                        };
                        match problem {
                            // The bake reports missing functions; clamping is not an error.
                            Problem::Clamped | Problem::MissingFunction(_) => {}
                            Problem::Cycle => {
                                errors.cycles.insert(at);
                            }
                            other => {
                                errors.others.insert(format!("{at}: {other}"));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    errors
}

/// The name an element is shown by.
pub(crate) fn label(scene: &Scene, id: fairyflow_core::ElementId) -> Option<String> {
    scene.element(&id).map(|e| e.label().to_string())
}
