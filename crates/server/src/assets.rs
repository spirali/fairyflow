//! The image files in the project's `assets` folder, for the image dialog, and files dropped
//! or imported into it (research R-06, R-07).

use crate::protocol::{AssetFile, ServerMessage};
use crate::session::Session;
use fairyflow_core::eval::Measurer;
use fairyflow_raster::RenderContext;
use fairyflow_raster::image_cache::{decode_file, image_file};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The extensions the editor can place, as `image_cache::decode_image` reads them.
pub const PLACEABLE: &[&str] = &["png", "jpg", "jpeg", "svg", "svgz", "kra", "ora"];

/// The largest file copied into the project; larger ones are linked by a typed path.
pub const MAX_IMPORT_BYTES: usize = 50 * 1024 * 1024;

/// Longest side of a preview in the image dialog.
const PREVIEW_SIDE: f64 = 256.0;

/// Work done off the session's thread; what it returns is sent to the window.
pub type BackgroundJob = Box<dyn FnOnce() -> Option<ServerMessage> + Send>;

fn extension(path: &Path) -> Option<String> {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .filter(|e| PLACEABLE.contains(&e.as_str()))
}

/// The placeable files under `assets/`, with project-relative paths, sorted.
pub fn list(root: &Path) -> Vec<AssetFile> {
    let mut files = Vec::new();
    let mut stack = vec![root.join("assets")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else if let Some(kind) = extension(&path)
                && let Ok(relative) = path.strip_prefix(root)
            {
                files.push(AssetFile {
                    path: relative.to_string_lossy().replace('\\', "/"),
                    kind: if kind == "jpeg" { "jpg".into() } else { kind },
                    bytes: entry.metadata().map_or(0.0, |m| m.len() as f64),
                });
            }
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}

/// A PNG preview of an image, made with the slide renderer so every placeable kind shows.
pub fn preview(context: &RenderContext, path: &str) -> ServerMessage {
    let failed = |error: String| ServerMessage::AssetPreview {
        path: path.to_string(),
        png: None,
        w: 0.0,
        h: 0.0,
        error: Some(error),
    };
    let (w, h) = match context.image_size(path) {
        Ok(size) => size,
        Err(error) => return failed(error),
    };
    let (Ok(scene_id), Ok(element_id)) = (
        fairyflow_core::SceneId::parse("preview"),
        fairyflow_core::ElementId::parse("img1"),
    ) else {
        return failed("internal error".into());
    };
    let element = fairyflow_core::Element::new(
        element_id,
        fairyflow_core::Placement::at(fairyflow_core::Coord::ZERO, fairyflow_core::Coord::ZERO),
        fairyflow_core::ElementKind::Image(fairyflow_core::Image::new(path, None, None)),
    );
    let scene = fairyflow_core::Scene::new(scene_id, "preview".into(), vec![element]);
    let settings = fairyflow_core::Settings {
        resolution: (w.round().max(1.0) as u32, h.round().max(1.0) as u32),
        ..Default::default()
    };
    let resolved = fairyflow_core::evaluate(&scene, &settings, 0, 0.0, context);
    let scale = (PREVIEW_SIDE / w.max(h)).min(1.0);
    let width = (w * scale).round().max(1.0) as u32;
    let png = fairyflow_raster::thumbnail::thumbnail_png(context, &resolved, &settings, width);
    ServerMessage::AssetPreview {
        path: path.to_string(),
        png: Some(png),
        w,
        h,
        error: None,
    }
}

/// Whether a typed path is an image the editor can place, with its size.
pub fn check(context: &RenderContext, path: &str) -> ServerMessage {
    let full = image_file(context, path);
    let result = if !full.exists() {
        Err(format!("{path} does not exist"))
    } else if extension(&full).is_none() {
        Err(format!(
            "{path} is not an image the editor can read (PNG, JPEG, SVG, .kra, .ora)"
        ))
    } else {
        decode_file(context, &full)
            .map(|image| (f64::from(image.width), f64::from(image.height)))
            .map_err(|error| format!("{path} cannot be read: {error}"))
    };
    match result {
        Ok((w, h)) => ServerMessage::ImageChecked {
            path: path.to_string(),
            w: Some(w),
            h: Some(h),
            error: None,
        },
        Err(error) => ServerMessage::ImageChecked {
            path: path.to_string(),
            w: None,
            h: None,
            error: Some(error),
        },
    }
}

/// Splits a file name into a safe stem and its extension, lower case.
fn split_name(name: &str) -> Option<(String, String)> {
    let base = Path::new(name).file_name()?.to_string_lossy().into_owned();
    let (stem, ext) = base.rsplit_once('.')?;
    let stem: String = stem
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_ ".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let stem = stem.trim().to_string();
    let stem = if stem.is_empty() {
        "image".to_string()
    } else {
        stem
    };
    Some((stem, ext.to_lowercase()))
}

/// `assets/<stem>.<ext>`, then `<stem>2.<ext>` and on: the lowest free number from 2 (FR-006a).
pub fn candidate(stem: &str, ext: &str, n: u32) -> String {
    if n == 1 {
        format!("assets/{stem}.{ext}")
    } else {
        format!("assets/{stem}{n}.{ext}")
    }
}

/// Gives `temporary` the first free candidate name with a hard link, which fails if the name
/// is taken even a moment before, so nothing is ever overwritten.
pub fn claim_first_free(
    context: &RenderContext,
    candidate: impl Fn(u32) -> String,
    temporary: &Path,
) -> Result<String, String> {
    let mut n = 1;
    loop {
        let path = candidate(n);
        let full = image_file(context, &path);
        if !full.exists() {
            match fs::hard_link(temporary, &full) {
                Ok(()) => return Ok(path),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => return Err(format!("could not write {path}: {e}")),
            }
        }
        n += 1;
    }
}

/// The answer to one `POST /import`.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(untagged)]
pub enum ImportResult {
    Copied { path: String, w: f64, h: f64 },
    Refused { error: String },
}

static NEXT_TEMPORARY: AtomicU64 = AtomicU64::new(1);

/// Checks that `bytes` are an image the editor reads, then copies them into `assets/` under a
/// free name (research R-07). Nothing is written when they are not.
pub fn import(context: &RenderContext, name: &str, bytes: &[u8]) -> ImportResult {
    let refuse = |error: String| ImportResult::Refused { error };
    if bytes.len() > MAX_IMPORT_BYTES {
        return refuse(too_large());
    }
    let unreadable = || format!("{name} is not an image the editor can read");
    let Some((stem, ext)) = split_name(name).filter(|(_, ext)| PLACEABLE.contains(&ext.as_str()))
    else {
        return refuse(unreadable());
    };
    let assets = image_file(context, "assets");
    if let Err(error) = fs::create_dir_all(&assets) {
        return refuse(format!("could not create {}: {error}", assets.display()));
    }
    let n = NEXT_TEMPORARY.fetch_add(1, Ordering::SeqCst);
    let temporary: PathBuf = assets.join(format!(".import-{}-{n}.{ext}", std::process::id()));
    if let Err(error) = fs::write(&temporary, bytes) {
        return refuse(format!("could not write {name}: {error}"));
    }
    let result = match decode_file(context, &temporary) {
        Err(_) => refuse(unreadable()),
        Ok(image) => match claim_first_free(context, |n| candidate(&stem, &ext, n), &temporary) {
            Ok(path) => ImportResult::Copied {
                path,
                w: f64::from(image.width),
                h: f64::from(image.height),
            },
            Err(error) => refuse(error),
        },
    };
    let _ = fs::remove_file(&temporary);
    result
}

pub fn too_large() -> String {
    "Files over 50 MB are not copied. Type its path in the image dialog to link it instead."
        .to_string()
}

/// Space between images placed side by side (research R-07).
const SIDE_BY_SIDE_GAP: f64 = 20.0;

impl Session {
    pub(crate) fn list_assets(&mut self) {
        let files = list(self.files.root());
        self.send(ServerMessage::Assets { files });
    }

    pub(crate) fn asset_preview(&mut self, path: String) {
        let context = self.context.clone();
        self.background
            .push(Box::new(move || Some(preview(&context, &path))));
    }

    pub(crate) fn check_image(&mut self, path: String) {
        let context = self.context.clone();
        self.background
            .push(Box::new(move || Some(check(&context, &path))));
    }

    /// Copies an uploaded file into `assets/` off the session's thread and answers the upload.
    pub fn import_file(
        &mut self,
        name: String,
        bytes: Vec<u8>,
        reply: impl FnOnce(ImportResult) + Send + 'static,
    ) {
        let context = self.context.clone();
        self.background.push(Box::new(move || {
            reply(import(&context, &name, &bytes));
            None
        }));
    }

    /// The work waiting to run off the session's thread.
    pub fn take_background_jobs(&mut self) -> Vec<BackgroundJob> {
        std::mem::take(&mut self.background)
    }

    /// Places the image chosen in the image dialog at once, at its own size: into the selected
    /// row or column (after a selected child of one), or else centered on the slide. It becomes
    /// the selection.
    pub(crate) fn place_image(&mut self, path: &str) {
        self.commit_editor();
        let (w, h) = match self.context.image_size(path) {
            Ok(size) => size,
            Err(error) => return self.refuse("place_image", format!("{path}: {error}")),
        };
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let (slide_w, slide_h) = self.document.settings().resolution;
        let centered = |slide: u32, side: f64| ((f64::from(slide) - side) / 2.0).round();
        let (Ok(x), Ok(y)) = (
            fairyflow_core::Coord::from_f64(centered(slide_w, w)),
            fairyflow_core::Coord::from_f64(centered(slide_h, h)),
        ) else {
            return;
        };
        let (element, call) = fairyflow_core::edit::new_image(
            |prefix| self.peek_element_id(prefix),
            path,
            (x, y),
            (None, None),
        );
        let id = *element.id();
        let (parent, index, element, text) = match self.creation_slot() {
            Some((group, index)) => (
                Some(group),
                index,
                element.with_placement(fairyflow_core::Placement::Auto { align: None }),
                crate::echo::added_in(&group, index, call),
            ),
            None => (
                None,
                scene.elements().len(),
                element,
                crate::echo::render(&call),
            ),
        };
        let ops = vec![fairyflow_core::Op::InsertElement {
            scene: self.current_scene.clone(),
            parent,
            index,
            element,
        }];
        match self.commit(ops) {
            Ok(()) => {
                self.echo(text);
                self.remember_element_id(&id);
                self.selection = vec![id];
                self.publish_state();
            }
            Err(error) => self.refuse("place_image", error),
        }
    }

    /// Places images side by side from a point, at the top level, as one undo step with one
    /// `Image(…)` echo line each (research R-07).
    pub(crate) fn place_images(&mut self, paths: &[String], x: f64, y: f64) {
        self.commit_editor();
        // Dropped on the drawn slide; placed in slide content coordinates (feature 036).
        let (x, y) = self.resolved().to_content(x, y);
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists")
            .clone();
        let mut ops = Vec::new();
        let mut lines = Vec::new();
        let mut ids = Vec::new();
        let mut left = x;
        for path in paths {
            let (w, _) = match self.context.image_size(path) {
                Ok(size) => size,
                Err(error) => {
                    return self.refuse("place_images", format!("{path}: {error}"));
                }
            };
            let (Ok(cx), Ok(cy)) = (
                fairyflow_core::Coord::from_f64(left),
                fairyflow_core::Coord::from_f64(y),
            ) else {
                return;
            };
            // Each ID must differ from the ones already given in this drop.
            let preview = self
                .document
                .preview_scene(&self.current_scene, &ops)
                .unwrap_or_else(|_| scene.clone());
            let kind = fairyflow_core::ElementKind::Image(fairyflow_core::Image::new(
                path.clone(),
                None,
                None,
            ));
            let id = self.id_allocator.peek(&preview, kind.id_prefix());
            let element =
                fairyflow_core::Element::new(id, fairyflow_core::Placement::at(cx, cy), kind);
            ops.push(fairyflow_core::Op::InsertElement {
                scene: self.current_scene.clone(),
                parent: None,
                index: scene.elements().len() + ids.len(),
                element,
            });
            lines.push(crate::echo::image(path, cx, cy, None, None));
            ids.push(id);
            left += w + SIDE_BY_SIDE_GAP;
        }
        if ops.is_empty() {
            return;
        }
        match self.commit(ops) {
            Ok(()) => {
                self.echo(lines.join("\n"));
                for id in &ids {
                    self.remember_element_id(id);
                }
                self.selection = ids;
                self.publish_state();
            }
            Err(error) => self.refuse("place_images", error),
        }
    }
}
