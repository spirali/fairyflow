//! Dragging the camera frame of the flat view (feature 036, US4).
//!
//! The frame is the box of a zoom group, or of the slide, seen through its camera and drawn on
//! the unzoomed content. Pressing its border or label (`camera_move`) moves the focus so the
//! frame follows the pointer; pressing its handle (`camera_zoom`) scales it about its opposite
//! corner, keeping the box's proportions. Both go through the same rules as any other edit of
//! an animated property, and a drag is one undo step with one echo.

use super::{Gesture, Kind};
use crate::panel::number;
use crate::protocol::ViewMode;
use crate::session::Session;
use fairyflow_core::ElementId;
use fairyflow_core::timeline::{CameraEdit, CameraOwner, EditContext, edit_camera};
use fairyflow_core::{Op, ResolvedScene};

/// How near a press must be to the frame's border, in screen pixels.
const BORDER_REACH: f64 = 6.0;
/// How near a press must be to the handle's centre: its 10 px square and a little more.
const HANDLE_REACH: f64 = 8.0;
/// The label chip's size as the browser draws it: a character's width and the chip's height.
const LABEL_CHAR: f64 = 7.0;
const LABEL_HEIGHT: f64 = 18.0;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum CameraGrab {
    /// The border or the label: the focus follows the pointer.
    Move,
    /// The handle: the frame scales about its top left corner.
    Zoom,
}

/// A camera drag, as it was when the press began. Everything is in the owner's content frame,
/// the frame its children are placed in.
#[derive(Clone)]
pub(super) struct CameraDrag {
    pub owner: Option<ElementId>,
    pub grab: CameraGrab,
    pub focus: (f64, f64),
    /// The box's size, in the owner's own frame.
    pub size: (f64, f64),
    /// Converts a distance on the slide to the content frame.
    pub inverse: fairyflow_core::eval::Affine,
    /// The frame's top left and bottom right corners in the content frame.
    pub corners: ((f64, f64), (f64, f64)),
}

fn near_segment(p: (f64, f64), a: (f64, f64), b: (f64, f64), reach: f64) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length_squared = dx * dx + dy * dy;
    let t = if length_squared == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length_squared).clamp(0.0, 1.0)
    };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy) <= reach
}

impl Session {
    /// Starts a camera drag if the press is on the frame's handle, border or label (the hit
    /// priority of `contracts/editor.md`: handle, then border and label).
    pub(super) fn press_camera_frame(&mut self, x: f64, y: f64) -> Option<CameraDrag> {
        if self.view_mode != ViewMode::Flat {
            return None;
        }
        let owner = self.camera_owner()?;
        let resolved = self.resolved();
        let frame = resolved.camera_frame(owner.as_ref(), false, self.css_to_slide(12.0))?;
        let css = |px: f64| self.css_to_slide(px);
        let p = (x, y);
        let on_handle = (frame.handle.0 - x).hypot(frame.handle.1 - y) <= css(HANDLE_REACH);
        let c = frame.corners;
        let on_border = (0..4).any(|i| near_segment(p, c[i], c[(i + 1) % 4], css(BORDER_REACH)));
        // The chip sits above the top left corner, on the slide's axes.
        let chip_width = css(LABEL_CHAR) * frame.label.chars().count() as f64 + css(10.0);
        let on_label = x >= c[0].0
            && x <= c[0].0 + chip_width
            && y <= c[0].1
            && y >= c[0].1 - css(LABEL_HEIGHT);
        let grab = if on_handle {
            CameraGrab::Zoom
        } else if on_border || on_label {
            CameraGrab::Move
        } else {
            return None;
        };
        self.camera_drag_of(&resolved, owner, grab)
    }

    fn camera_drag_of(
        &self,
        resolved: &ResolvedScene,
        owner: Option<ElementId>,
        grab: CameraGrab,
    ) -> Option<CameraDrag> {
        let (camera, size, world) = match &owner {
            Some(id) => {
                let element = resolved.get(id)?;
                (
                    element.played_camera?,
                    (element.local_bounds.w, element.local_bounds.h),
                    element.transform,
                )
            }
            None => (
                resolved.played_slide_camera?,
                resolved.slide_size,
                fairyflow_core::eval::Affine::IDENTITY,
            ),
        };
        let inverse = world.inverse()?;
        let half = (size.0 / 2.0 / camera.zoom, size.1 / 2.0 / camera.zoom);
        let corners = (
            (camera.focus.0 - half.0, camera.focus.1 - half.1),
            (camera.focus.0 + half.0, camera.focus.1 + half.1),
        );
        Some(CameraDrag {
            owner,
            grab,
            focus: camera.focus,
            size,
            inverse,
            corners,
        })
    }

    pub(super) fn start_camera_drag(&mut self, drag: CameraDrag, x: f64, y: f64) {
        self.gesture = Some(Gesture::new(Kind::Camera(Box::new(drag)), (x, y), false));
    }

    /// The new zoom and focus for a drag by `(dx, dy)` on the slide.
    pub(super) fn camera_target(drag: &CameraDrag, (dx, dy): (f64, f64)) -> CameraEdit {
        let delta = (
            drag.inverse.a * dx + drag.inverse.c * dy,
            drag.inverse.b * dx + drag.inverse.d * dy,
        );
        let round = |v: f64, places: i32| {
            let factor = 10f64.powi(places);
            let rounded = (v * factor).round() / factor;
            if rounded == 0.0 { 0.0 } else { rounded }
        };
        match drag.grab {
            CameraGrab::Move => CameraEdit {
                zoom: None,
                focus: (
                    round(drag.focus.0 + delta.0, 2),
                    round(drag.focus.1 + delta.1, 2),
                ),
            },
            CameraGrab::Zoom => {
                let (top_left, bottom_right) = drag.corners;
                // The handle follows the pointer; the frame keeps the box's proportions, so
                // only its length along the box's diagonal counts.
                let corner = (bottom_right.0 + delta.0, bottom_right.1 + delta.1);
                let diagonal = drag.size.0.hypot(drag.size.1);
                let along = if diagonal == 0.0 {
                    0.0
                } else {
                    ((corner.0 - top_left.0) * drag.size.0 + (corner.1 - top_left.1) * drag.size.1)
                        / diagonal
                };
                let zoom = if along <= 1e-9 {
                    1000.0
                } else {
                    (diagonal / along).clamp(0.01, 1000.0)
                };
                let zoom = round(zoom, 3);
                CameraEdit {
                    zoom: Some(zoom),
                    focus: (
                        round(top_left.0 + drag.size.0 / 2.0 / zoom, 2),
                        round(top_left.1 + drag.size.1 / 2.0 / zoom, 2),
                    ),
                }
            }
        }
    }

    /// The ops of a camera drag by `(dx, dy)`, and whether they write keys.
    pub(super) fn camera_ops(
        &self,
        drag: &CameraDrag,
        delta: (f64, f64),
        preview: bool,
    ) -> Option<(Vec<Op>, CameraEdit, bool)> {
        let edit = Self::camera_target(drag, delta);
        let resolved = self.resolved_document();
        let context = EditContext {
            playhead: (self.timeline.index(), self.timeline.ms()),
            record: self.timeline.record,
            settings: self.document.settings(),
            preview,
            resolved: Some(&resolved),
        };
        let owner = match &drag.owner {
            Some(id) => CameraOwner::Group(*id),
            None => CameraOwner::Slide,
        };
        let (done, keyed) = edit_camera(self.current(), &owner, edit, context).ok()?;
        Some((done.ops, edit, keyed))
    }
}

/// The console equivalent of a finished camera drag.
pub(super) fn camera_echo(drag: &CameraDrag, edit: CameraEdit, keyed: bool) -> String {
    let who = match &drag.owner {
        Some(id) => id.to_string(),
        None => "scene".to_string(),
    };
    let focus = format!("({}, {})", number(edit.focus.0), number(edit.focus.1));
    match (edit.zoom, keyed) {
        (Some(zoom), true) => format!("{who}.key(zoom={}, focus={focus})", number(zoom)),
        (None, true) => format!("{who}.key(focus={focus})"),
        (Some(zoom), false) => format!("{who}.zoom = {}; {who}.focus = {focus}", number(zoom)),
        (None, false) => format!("{who}.focus = {focus}"),
    }
}
