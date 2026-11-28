//! Dragging keyframes, a summary band or a stretch edge in the timeline: a live
//! preview while the pointer moves, committed once as one undo step (research R-03).

use crate::key_commands::parse_picks;
use crate::protocol::{KeyPickRow, ServerMessage};
use crate::session::Session;
use fairyflow_core::Scene;
use fairyflow_core::key_edit::{KeyEdit, KeyPick, apply};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyGestureKind {
    Shift,
    Stretch,
}

/// A drag in progress.
pub struct KeyGesture {
    pub kind: KeyGestureKind,
    pub picks: Vec<KeyPick>,
    /// The moment a stretch scales about.
    pub about_ms: u32,
    /// The latest edit, committed on release.
    pub edit: Option<KeyEdit>,
    /// The scene with the latest edit applied, shown instead of the document's.
    pub preview: Option<Scene>,
}

impl Session {
    pub(crate) fn key_gesture_begin(
        &mut self,
        kind: &str,
        picks: &[KeyPickRow],
        about_ms: Option<u32>,
    ) {
        let kind = match kind {
            "shift" => KeyGestureKind::Shift,
            "stretch" => KeyGestureKind::Stretch,
            _ => return self.refuse("key_gesture", "unknown keyframe gesture"),
        };
        let Some(picks) = parse_picks(picks).filter(|p| !p.is_empty()) else {
            return self.refuse("key_gesture", "unknown keyframe");
        };
        self.commit_editor();
        // Checks every pick names an existing key before anything moves.
        let colors = &self.document.settings().constants;
        if let Err(error) = apply(self.current(), colors, &picks, &KeyEdit::Shift { by_ms: 0 }) {
            return self.refuse("key_gesture", error);
        }
        let about_ms = about_ms.unwrap_or_else(|| picks.iter().map(|p| p.at).min().unwrap_or(0));
        self.key_gesture = Some(KeyGesture {
            kind,
            picks,
            about_ms,
            edit: None,
            preview: None,
        });
    }

    pub(crate) fn key_gesture_update(&mut self, by_ms: Option<f64>, factor: Option<f64>) {
        let Some(gesture) = &self.key_gesture else {
            return;
        };
        let edit = match gesture.kind {
            KeyGestureKind::Shift => KeyEdit::Shift {
                by_ms: by_ms.filter(|v| v.is_finite()).unwrap_or(0.0).round() as i64,
            },
            KeyGestureKind::Stretch => KeyEdit::Stretch {
                factor: factor.unwrap_or(1.0),
                about_ms: gesture.about_ms,
            },
        };
        let picks = gesture.picks.clone();
        let outcome = apply(
            self.current(),
            &self.document.settings().constants,
            &picks,
            &edit,
        )
        .and_then(|result| {
            self.document
                .preview_scene(&self.current_scene, &result.ops)
        });
        match outcome {
            Ok(preview) => {
                if let Some(gesture) = &mut self.key_gesture {
                    self.eval_cache.preview_changed();
                    gesture.edit = Some(edit);
                    gesture.preview = Some(preview);
                }
                self.send(ServerMessage::EditHint { text: None });
            }
            Err(error) => {
                // Keeps the last good preview, and says why this one cannot be made.
                self.send(ServerMessage::EditHint {
                    text: Some(error.to_string()),
                });
            }
        }
        let rows = self.track_rows();
        self.send(ServerMessage::Tracks { rows });
        self.request_frame();
    }

    pub(crate) fn key_gesture_end(&mut self) {
        let Some(gesture) = self.key_gesture.take() else {
            return;
        };
        self.send(ServerMessage::EditHint { text: None });
        match gesture.edit {
            Some(edit) => {
                self.run_key_edit("key_gesture", &gesture.picks, &edit, None);
            }
            None => {
                let rows = self.track_rows();
                self.send(ServerMessage::Tracks { rows });
            }
        }
        self.request_frame();
    }

    pub(crate) fn key_gesture_cancel(&mut self) {
        if self.key_gesture.take().is_some() {
            self.send(ServerMessage::EditHint { text: None });
            let rows = self.track_rows();
            self.send(ServerMessage::Tracks { rows });
            self.request_frame();
        }
    }
}
