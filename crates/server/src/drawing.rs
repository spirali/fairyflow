//! Creates new drawings for the GUI and the console alike (R-09): an empty
//! Krita file named after the drawing, placed as an ordinary image.

use crate::external_editor::Origin;
use crate::protocol::NoticeLevel;
use crate::session::Session;
use fairyflow_assets::kra_write::write_drawing;
use fairyflow_core::ids::is_available_for_new_name;
use fairyflow_core::model::{Element, ElementKind, Image};
use fairyflow_core::{Coord, Op, OpError, Placement, Scene, Settings};
use fairyflow_raster::RenderContext;
use fairyflow_raster::image_cache::image_file;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

/// File pixels per slide unit (FR-015).
pub const PIXELS_PER_UNIT: f64 = 2.0;
/// A new drawing's size in slide units, unless asked otherwise (FR-015).
pub const DEFAULT_SIZE: (f64, f64) = (400.0, 300.0);
/// The reader's limits, so every drawing made can be read back.
const MAX_SIDE: u32 = 32_768;
const MAX_DECODED_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// The size of a new drawing on the slide and in its file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawingSize {
    /// In slide units.
    pub w: f64,
    pub h: f64,
    /// In file pixels.
    pub pixels: (u32, u32),
}

/// Checks a drawing's size in slide units and works out its file size.
pub fn drawing_size(w: f64, h: f64) -> Result<DrawingSize, String> {
    if !(w.is_finite() && h.is_finite()) || w <= 0.0 || h <= 0.0 {
        return Err("a drawing's width and height must be above 0".to_string());
    }
    let side = |units: f64| (units * PIXELS_PER_UNIT).ceil();
    let (pw, ph) = (side(w), side(h));
    if pw > f64::from(MAX_SIDE) || ph > f64::from(MAX_SIDE) {
        return Err(format!(
            "a drawing can be at most {} slide units each way",
            f64::from(MAX_SIDE) / PIXELS_PER_UNIT
        ));
    }
    let pixels = (pw as u32, ph as u32);
    if u64::from(pixels.0) * u64::from(pixels.1) * 4 > MAX_DECODED_BYTES {
        return Err("a drawing that large could not be read back".to_string());
    }
    Ok(DrawingSize { w, h, pixels })
}

/// Where a drawing of this size sits centered on the slide.
pub fn centered(settings: &Settings, size: &DrawingSize) -> (f64, f64) {
    let (slide_w, slide_h) = settings.resolution;
    (
        ((f64::from(slide_w) - size.w) / 2.0).round(),
        ((f64::from(slide_h) - size.h) / 2.0).round(),
    )
}

/// Whether a drawing may take this element name in `scene`, checked before
/// any file is written.
pub fn check_name(scene: &Scene, name: Option<&str>) -> Result<(), OpError> {
    let Some(name) = name else {
        return Ok(());
    };
    if !is_available_for_new_name(name) {
        return Err(OpError::InvalidName(name.to_string()));
    }
    let mut used = false;
    scene.walk(&mut |element| used |= element.name() == Some(name));
    if used {
        return Err(OpError::NameCollision(name.to_string()));
    }
    Ok(())
}

/// The project paths a drawing's file may take, in order of preference:
/// `assets/<name>.kra`, then `<name>2.kra` and on, or `drawing<N>.kra` from 1.
pub fn candidate_path(name: Option<&str>, n: u32) -> String {
    match (name, n) {
        (Some(name), 1) => format!("assets/{name}.kra"),
        (Some(name), n) => format!("assets/{name}{n}.kra"),
        (None, n) => format!("assets/drawing{n}.kra"),
    }
}

/// Writes a new, empty drawing under the first free name for `name`, never
/// replacing a file, and returns its project path.
pub fn create_file(
    context: &RenderContext,
    name: Option<&str>,
    size: &DrawingSize,
) -> Result<String, String> {
    let bytes = write_drawing(size.pixels.0, size.pixels.1).map_err(|e| e.to_string())?;
    let assets = image_file(context, "assets");
    fs::create_dir_all(&assets)
        .map_err(|e| format!("could not create {}: {e}", assets.display()))?;
    let temporary = assets.join(format!(".new-drawing-{}.kra", std::process::id()));
    fs::write(&temporary, &bytes).map_err(|e| format!("could not write the drawing: {e}"))?;
    let result = claim_name(context, name, &temporary);
    let _ = fs::remove_file(&temporary);
    result
}

/// Gives the written file the first free name. A hard link fails if the name
/// is taken, even by a file made a moment ago, so nothing is overwritten.
fn claim_name(
    context: &RenderContext,
    name: Option<&str>,
    temporary: &Path,
) -> Result<String, String> {
    let mut n = 1;
    loop {
        let path = candidate_path(name, n);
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

impl Session {
    /// Creates a drawing from the dialog, centered on the slide, as one undo
    /// step, then selects it and opens it in its program. Refusals go back to
    /// the dialog.
    pub(crate) fn new_drawing(&mut self, name: Option<String>, w: f64, h: f64) {
        let name = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        if let Err(error) = check_name(scene, name.as_deref()) {
            return self.refuse("new_drawing", error);
        }
        let size = match drawing_size(w, h) {
            Ok(size) => size,
            Err(reason) => return self.refuse("new_drawing", reason),
        };
        let slot = self.creation_slot();
        let index = slot
            .as_ref()
            .map_or_else(|| scene.elements().len(), |(_, index)| *index);
        let settings = self.document.settings().clone();
        let (x, y) = centered(&settings, &size);
        let (Ok(cw), Ok(ch), Ok(cx), Ok(cy)) = (
            Coord::from_f64(size.w),
            Coord::from_f64(size.h),
            Coord::from_f64(x),
            Coord::from_f64(y),
        ) else {
            return self.refuse("new_drawing", "the size is out of range");
        };
        let path = match create_file(&self.context, name.as_deref(), &size) {
            Ok(path) => path,
            Err(reason) => return self.notice(NoticeLevel::Warning, &reason, None),
        };
        let id = self.peek_element_id("img");
        let element = Element::new(
            id,
            if slot.is_some() {
                Placement::Auto { align: None }
            } else {
                Placement::at(cx, cy)
            },
            ElementKind::Image(Image::new(path, Some(cw), Some(ch))),
        );
        let element = match name.clone() {
            Some(name) => element.with_name(name),
            None => element,
        };
        let op = Op::InsertElement {
            scene: self.current_scene.clone(),
            parent: slot.as_ref().map(|(group, _)| *group),
            index,
            element,
        };
        if let Err(error) = self.commit(vec![op]) {
            return self.refuse("new_drawing", error);
        }
        let text = crate::echo::new_drawing(name.as_deref(), size.w, size.h);
        self.echo(match &slot {
            Some((group, index)) => format!("{group}.add({text}, {index})"),
            None => text,
        });
        self.send(crate::protocol::ServerMessage::DrawingCreated { id: id.to_string() });
        self.remember_element_id(&id);
        self.selection = vec![id];
        self.publish_state();
        self.request_frame();
        let bounds = self.element_bounds(&id);
        self.open_file(
            &id,
            Origin::Element {
                id: id.to_string(),
                bounds,
            },
        );
    }
}
