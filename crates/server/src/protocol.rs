//! Messages between the editor window and the server. TypeScript types are
//! generated from these by `cargo test`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum Tool {
    Select,
    Rect,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum ClientMessage {
    Viewport {
        width: f64,
        height: f64,
        dpr: f64,
    },
    PointerDown {
        x: f64,
        y: f64,
        tool: Tool,
        extend: bool,
        #[serde(default)]
        keep_relation: bool,
    },
    PointerMove {
        x: f64,
        y: f64,
    },
    PointerUp {
        x: f64,
        y: f64,
    },
    CancelGesture,
    Select {
        ids: Vec<String>,
    },
    DeleteSelection,
    RenameElement {
        id: String,
        name: Option<String>,
    },
    OpenScene {
        id: String,
    },
    AddScene,
    DuplicateScene {
        id: String,
        with_history: bool,
    },
    RenameScene {
        id: String,
        name: String,
    },
    MoveScene {
        id: String,
        index: u32,
    },
    DeleteScene {
        id: String,
    },
    Undo,
    Redo,
    FrameAck {
        seq: u32,
    },
    ConsoleRun {
        text: String,
    },
    ConsoleInterrupt,
    ConsolePreview {
        text: String,
    },
    ConsoleComplete {
        text: String,
        cursor: u32,
    },
    ConsoleHistory,
    PrologueAnswer {
        approve: bool,
    },
    HitTest {
        x: f64,
        y: f64,
    },
    OpenEditorAt {
        x: f64,
        y: f64,
    },
    EditorUpdate {
        source: String,
    },
    EditorSetLanguage {
        language: String,
    },
    Seek {
        segment: String,
        ms: f64,
    },
    GoSegment {
        index: u32,
    },
    StepFrames {
        count: i32,
    },
    GoKey {
        forward: bool,
    },
    GoEdge {
        end: bool,
    },
    Play,
    Next,
    Back,
    SetRecord {
        on: bool,
    },
    AddCue,
    RenameCue {
        segment: String,
        name: Option<String>,
    },
    DeleteCue {
        segment: String,
    },
    SetLifetime {
        id: String,
        from: Option<u32>,
        to: Option<u32>,
    },
    BornHere {
        fade: bool,
    },
    EditorCommit,
    EditorCancel,
}

/// A problem at a range of the editor's text, in UTF-16 code units.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct EditorProblem {
    pub from: u32,
    pub to: u32,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum ConsoleLineKind {
    Command,
    Echo,
    Result,
    Output,
    Error,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum ConsoleStateName {
    Idle,
    Running,
    Interrupted,
    Abandoned,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct SceneRow {
    pub id: String,
    pub name: String,
}

/// A display projection of one element, not a scene model.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct TreeRow {
    pub id: String,
    pub name: Option<String>,
    pub kind: String,
    pub children: Vec<TreeRow>,
    /// The segment positions it is born in and dies at the end of, if not the scene's ends.
    pub born: Option<u32>,
    pub dies: Option<u32>,
    pub alive: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct SegmentRow {
    pub id: String,
    pub cue: Option<String>,
    pub duration_ms: u32,
}

/// One animated property in the current segment.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct TrackRow {
    pub element: String,
    pub label: String,
    pub property: String,
    pub keys: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct ElementBounds {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum NoticeLevel {
    Info,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum NoticeAction {
    Undo,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum ServerMessage {
    State {
        project_name: String,
        scenes: Vec<SceneRow>,
        current_scene: String,
        tree: Vec<TreeRow>,
        selection: Vec<String>,
        resolution: [u32; 2],
        can_undo: bool,
        can_redo: bool,
        segments: Vec<SegmentRow>,
        current_segment: u32,
        record: bool,
    },
    Tracks {
        rows: Vec<TrackRow>,
    },
    Thumbnail {
        scene: String,
        segment: String,
        png: String,
    },
    EditHint {
        text: Option<String>,
    },
    Geometry {
        seq: u32,
        frame_width: u32,
        frame_height: u32,
        bounds: Vec<ElementBounds>,
        segment: u32,
        ms: f64,
        playing: bool,
    },
    Notice {
        level: NoticeLevel,
        text: String,
        action: Option<NoticeAction>,
    },
    Refused {
        request: String,
        reason: String,
    },
    SessionReplaced,
    ConsoleLine {
        kind: ConsoleLineKind,
        text: String,
    },
    ConsoleState {
        state: ConsoleStateName,
    },
    ConsoleFinished {
        ok: bool,
    },
    ConsolePreview {
        bounds: Vec<ElementBounds>,
    },
    ConsoleCompletions {
        from: u32,
        items: Vec<String>,
    },
    ConsoleHistory {
        scene: String,
        entries: Vec<String>,
    },
    PrologueQuestion {
        path: String,
    },
    HitResult {
        id: Option<String>,
    },
    EditorOpened {
        id: String,
        kind: String,
        source: String,
        language: String,
        languages: Vec<String>,
    },
    EditorError {
        problem: Option<EditorProblem>,
    },
    EditorClosed,
}
