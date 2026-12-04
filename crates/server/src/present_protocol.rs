//! Messages of the present window's socket (`/ws?…&role=present`). It can only move
//! through the talk and receive frames; it cannot change the document (FR-026).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum PresentClientMessage {
    /// The size the slide is drawn at, in CSS pixels, and the device pixel ratio.
    Viewport {
        width: f64,
        height: f64,
        dpr: f64,
    },
    FrameAck {
        seq: u32,
    },
    Next,
    Back,
    /// The current scene's start, without animation.
    Home,
    /// The end of the current scene's last segment, without animation.
    End,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum PresentServerMessage {
    /// Where the talk is, for the window's title.
    PresentState {
        resolution: [u32; 2],
        /// The project folder's name, empty for a root folder.
        project_name: String,
        scene: String,
        /// The current segment, from 1.
        segment: u32,
        segments: u32,
        playing: bool,
    },
    /// The size of the frames that follow, in device pixels.
    FrameSize { width: u32, height: u32 },
    /// Another present window took over; this one closes.
    SessionReplaced,
}

/// Where presenting starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum PresentStart {
    /// The playhead's segment in the editor's current scene, from the stop before it, so
    /// Next plays it.
    Segment,
    /// The start of the editor's current scene.
    Scene,
    /// The start of the first scene.
    Beginning,
}
