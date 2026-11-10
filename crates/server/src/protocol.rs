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
    Arrow,
    Pen,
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
        /// Ctrl is held: show anchor dots and attach to the one released on.
        #[serde(default)]
        snap: bool,
    },
    PointerMove {
        x: f64,
        y: f64,
        #[serde(default)]
        snap: bool,
    },
    PointerUp {
        x: f64,
        y: f64,
        #[serde(default)]
        snap: bool,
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
    /// Opens an image element's file in its program, from Properties.
    OpenInProgram {
        id: String,
    },
    /// Creates a drawing from the dialog, centered on the slide, and opens it.
    NewDrawing {
        name: Option<String>,
        w: f64,
        h: f64,
    },
    /// Answers `ConfirmProgram`.
    ConfirmProgramAnswer {
        request: u32,
        allow: bool,
    },
    /// Enters node editing for a path or arrow, or leaves it with `None`.
    NodeEdit {
        id: Option<String>,
    },
    /// Acts on the selected nodes: `delete` or `toggle_smooth`.
    NodeCommand {
        command: String,
    },
    /// Finishes the path the pen is drawing, closed or open.
    PenFinish {
        close: bool,
    },
    /// From the code editor: an arrow to a tag of the element being edited,
    /// committing the editor's text first, as one undo step.
    ArrowToToken {
        tag: String,
    },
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
    /// The image path, for an image element, to match `FileStatus` entries.
    pub file: Option<String>,
    /// The program that opens the image, if one is set for its file type.
    pub program: Option<String>,
}

/// What the session knows about one image file in use.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct FileStatusRow {
    /// The path as written on the element.
    pub path: String,
    /// The program the editor started for it, while it runs.
    pub program: Option<String>,
    /// Opened from the editor during this session.
    pub opened: bool,
    /// Unix time in milliseconds of the last reload in this session.
    pub reloaded_at_ms: Option<f64>,
    pub problem: Option<String>,
}

/// Where a question about a program is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum ConfirmOrigin {
    Element,
    Console,
}

/// One entry of the top bar's problem list.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct Problem {
    pub text: String,
    pub element: Option<String>,
    pub scene: Option<String>,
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

/// Which end of an arrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum ArrowSide {
    Start,
    End,
}

/// The label next to an attached end, such as `→ code1«ret».right + (10, 0)`.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct OverlayLabel {
    pub end: ArrowSide,
    pub text: String,
    pub x: f64,
    pub y: f64,
}

/// What a selected arrow shows on the canvas (accepted mock, 7c and 7d).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct OverlayArrow {
    pub start: [f64; 2],
    pub end: [f64; 2],
    /// The handle that bends a two-node body, at its middle.
    pub mid: Option<[f64; 2]>,
    pub labels: Vec<OverlayLabel>,
    /// The boxes attached ends refer to, drawn as dashed outlines.
    pub targets: Vec<ElementBounds>,
}

/// An anchor dot shown while Ctrl-dragging an arrow end.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct OverlayAnchor {
    pub x: f64,
    pub y: f64,
    /// Within reach: releasing now attaches to it.
    pub hot: bool,
}

/// A node of the shape being edited or drawn, on the slide.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct OverlayNode {
    pub x: f64,
    pub y: f64,
    pub smooth: bool,
    pub selected: bool,
    /// Handle ends on the slide, sent only for selected nodes.
    #[serde(rename = "in")]
    #[ts(rename = "in")]
    pub in_: Option<[f64; 2]>,
    pub out: Option<[f64; 2]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum OverlayMode {
    Selected,
    NodeEdit,
    Pen,
}

/// Handles and guides drawn over the slide, from the frame's own geometry.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct Overlay {
    pub mode: OverlayMode,
    pub arrow: Option<OverlayArrow>,
    pub anchors: Vec<OverlayAnchor>,
    pub nodes: Vec<OverlayNode>,
    /// The node marquee being dragged, if any.
    pub marquee: Option<ElementBounds>,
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
        /// The path or arrow in node editing, if any.
        node_edit: Option<String>,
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
        overlay: Option<Overlay>,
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
    FileStatus {
        files: Vec<FileStatusRow>,
    },
    Problems {
        items: Vec<Problem>,
    },
    /// Asks the author to allow a program the project names (FR-024a).
    ConfirmProgram {
        request: u32,
        id: Option<String>,
        extension: String,
        program: Vec<String>,
        origin: ConfirmOrigin,
        /// Where the element is on the slide, when asked from the canvas.
        bounds: Option<ElementBounds>,
    },
    /// A drawing asked for from the dialog was created, so the dialog can close.
    DrawingCreated {
        id: String,
    },
    /// A short message about an interactive action on an element.
    ElementMessage {
        id: String,
        text: String,
        /// Where the element is on the slide, when the action came from the
        /// canvas. Otherwise the message goes next to the element's row.
        bounds: Option<ElementBounds>,
    },
}
