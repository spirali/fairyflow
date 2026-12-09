//! Messages between the editor window and the server. TypeScript types are
//! generated from these by `cargo test`.

mod overlay;
pub use overlay::*;
mod panel;
pub use panel::*;

use fairyflow_core::ElementId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum Tool {
    Select,
    /// Edits the nodes and handles of a path: a click shows them, a drag moves one (feature 012).
    Node,
    Rect,
    Ellipse,
    Line,
    Arrow,
    Pen,
    Text,
    Code,
    Math,
    Image,
}

/// How far a reorder moves an element among its siblings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum ReorderStep {
    Forward,
    Backward,
    Front,
    Back,
}

/// The answer to the question whether copied drawings get their own files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum CopyDrawingsChoice {
    Copy,
    Share,
    Cancel,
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
        /// Ctrl is held: show anchor dots and attach to the one released on.
        #[serde(default)]
        snap: bool,
        /// Alt is held: with the select tool, drag the selection from anywhere on the slide.
        #[serde(default)]
        alt: bool,
        /// Counts the times a tool was chosen in the window; sent back with `tool_finished`.
        #[serde(default)]
        tool_session: u32,
    },
    PointerMove {
        x: f64,
        y: f64,
        #[serde(default)]
        snap: bool,
        /// Shift is held: square, circle or 45° steps while drawing; no drop into a row or
        /// column while moving.
        #[serde(default)]
        constrain: bool,
        /// Alt is held: a selection box selects only what lies fully inside (feature 015).
        #[serde(default)]
        alt: bool,
    },
    PointerUp {
        x: f64,
        y: f64,
        #[serde(default)]
        snap: bool,
        #[serde(default)]
        constrain: bool,
        #[serde(default)]
        alt: bool,
    },
    CancelGesture,
    /// Shows the slide as played, or flat: zoom groups and the slide camera unzoomed (feature 036).
    SetViewMode {
        mode: ViewMode,
    },
    Select {
        #[ts(as = "Vec<String>")]
        ids: Vec<ElementId>,
    },
    /// Selects the slide itself, which shows its camera and variables (feature 036).
    SelectSlide,
    DeleteSelection,
    RenameElement {
        #[ts(as = "String")]
        id: ElementId,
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
    /// Keeps a stale component's stored output (feature 023, FR-019).
    KeepStale {
        #[ts(as = "String")]
        id: ElementId,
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
    /// Answers `TrustQuestion` (feature 029).
    TrustAnswer {
        trust: bool,
    },
    /// Trusts the project's code after all, from a notice or the palette.
    TrustProject,
    /// Stops trusting the project: its code is not reloaded, and the next open asks again.
    WithdrawTrust,
    /// Opens a place in the project's code in the program for Python files.
    OpenCode {
        file: String,
        line: u32,
    },
    /// Opens the source of a component's generator.
    EditComponentCode {
        #[ts(as = "String")]
        id: ElementId,
    },
    HitTest {
        x: f64,
        y: f64,
    },
    /// Asks for `project.toml` or `prologue.py`, to edit it in the editor (feature 012, R-14).
    OpenProjectFile {
        file: ProjectFile,
    },
    /// Saves a project file edited in the editor; `base_digest` is the digest it was opened at.
    SaveProjectFile {
        file: ProjectFile,
        text: String,
        base_digest: String,
    },
    /// Opens the markup editor on a text or code element: the Text tab's editor got focus
    /// (feature 012, FR-012).
    OpenEditor {
        #[ts(as = "String")]
        id: ElementId,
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
        #[ts(as = "String")]
        id: ElementId,
        from: Option<u32>,
        to: Option<u32>,
    },
    /// Sets how the picked keys are approached.
    KeyEase {
        picks: Vec<KeyPickRow>,
        ease: String,
    },
    KeyDelete {
        picks: Vec<KeyPickRow>,
    },
    /// Adds a key holding the value the track has at that moment.
    KeyAddHere {
        #[ts(as = "String")]
        element: ElementId,
        property: String,
        segment: String,
        ms: f64,
    },
    /// Starts dragging keys (`shift`) or a stretch edge (`stretch`, about `about_ms`).
    KeyGestureBegin {
        kind: String,
        picks: Vec<KeyPickRow>,
        about_ms: Option<u32>,
    },
    /// The drag's latest offset in ms (shift) or factor (stretch), already snapped.
    KeyGestureUpdate {
        by_ms: Option<f64>,
        factor: Option<f64>,
    },
    KeyGestureEnd,
    KeyGestureCancel,
    /// Starts presenting, or moves the open present window, from this start.
    Present {
        from: crate::present_protocol::PresentStart,
    },
    /// Plays the talk in the native player, from the playhead's segment.
    PresentNative,
    /// Adds a key repeating the previous key's value, so the property stays still until then.
    KeyHoldHere {
        #[ts(as = "String")]
        element: ElementId,
        property: String,
        segment: String,
        ms: f64,
    },
    /// Inserts this much time at the playhead (the Wait button).
    InsertTime {
        ms: f64,
    },
    /// Removes up to this much time after the playhead.
    RemoveTime {
        ms: f64,
    },
    /// Retimes the current scene's segment at this position to last `ms` milliseconds: every
    /// key in it scales in proportion (the Duration field).
    SetSegmentDuration {
        index: u32,
        ms: f64,
    },
    /// Shortens the current scene's segment at this position to its latest key, removing the
    /// idle tail where nothing changes.
    RemoveIdleTime {
        index: u32,
    },
    /// Clears a track's keys in the current segment.
    TrackClear {
        #[ts(as = "String")]
        element: ElementId,
        property: String,
    },
    BornHere {
        fade: bool,
    },
    EditorCommit,
    EditorCancel,
    /// The style a creation tool gives new elements, or the built-in style of what it makes
    /// (`None`). Editor state: nothing in the document changes.
    ToolStyle {
        tool: Tool,
        style: Option<String>,
    },
    /// The style the Styles view shows. Editor state: nothing in the document changes.
    SelectStyle {
        name: Option<String>,
    },
    /// Opens an image element's file in its program, from Properties.
    OpenInProgram {
        #[ts(as = "String")]
        id: ElementId,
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
    /// Ctrl+C: puts the selection on the editor clipboard. Changes nothing in the document.
    CopySelection,
    /// Ctrl+X: copies the selection and deletes it.
    CutSelection,
    /// Ctrl+V: pastes the editor clipboard into the current scene.
    Paste,
    /// Ctrl+D with elements selected: copies each selected element in place.
    DuplicateSelection,
    /// Moves the selected elements in painting order, each within its own parent.
    ReorderSelection {
        step: ReorderStep,
    },
    /// A drop in the element tree: moves `ids` into `parent` (the top level for `None`) at
    /// `index`, counted as the tree shows it with the moved rows still in place.
    MoveElements {
        #[ts(as = "Vec<String>")]
        ids: Vec<ElementId>,
        #[ts(as = "Option<String>")]
        parent: Option<ElementId>,
        index: u32,
    },
    /// Answers `CopyDrawingsQuestion`.
    CopyDrawingsAnswer {
        request: u32,
        choice: CopyDrawingsChoice,
    },
    /// Enters node editing for a path or arrow, or leaves it with `None`.
    NodeEdit {
        #[ts(as = "Option<String>")]
        id: Option<ElementId>,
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
    /// Asks whether expression text fits a property, while it is typed (feature 017).
    CheckExpression {
        request: u32,
        id: String,
        key: String,
        text: String,
        /// The other targets of a multi-selection, checked with the same text (feature 019).
        #[serde(default)]
        others: Vec<String>,
    },
    /// A change from the properties panel, run as a console command.
    PanelEdit {
        request: u32,
        targets: Vec<String>,
        #[serde(default)]
        target: PanelTarget,
        change: Change,
    },
    /// Starts a live preview of a property (a label drag, held arrow keys, a color picker).
    PanelGestureBegin {
        targets: Vec<String>,
        #[serde(default)]
        target: PanelTarget,
        member: String,
    },
    PanelGestureUpdate {
        value: EditValue,
    },
    /// Ends the preview by running the last value as one console command.
    PanelGestureEnd {
        request: u32,
    },
    PanelGestureCancel,
    /// The editor's heartbeat; answered with `Pong` by the session itself, so an answer means the
    /// session is alive (feature 015, R-15).
    Ping,
    /// While on, canvas clicks answer with `HitResult` (with the part) instead of selecting.
    PickMode {
        on: bool,
    },
    /// Moves the playhead to the next key of one property.
    GoPropertyKey {
        #[ts(as = "String")]
        id: ElementId,
        member: String,
        /// `false` goes to the previous key (feature 019).
        #[serde(default = "yes")]
        forward: bool,
    },
    /// A layout action from the canvas, a menu, a popover or the palette, run as a console
    /// command; answered like a panel edit.
    LayoutAction {
        request: u32,
        action: LayoutAction,
    },
    /// Runs a popover's command on a copy of the document to preview it.
    DryRun {
        seq: u32,
        action: LayoutAction,
    },
    DryRunClear,
    /// Lists the image files in the project's `assets` folder.
    ListAssets,
    AssetPreview {
        path: String,
    },
    CheckImage {
        path: String,
    },
    /// Places the image chosen in the image dialog at its own size, into the selected row or
    /// column or centered on the slide.
    PlaceImage {
        path: String,
    },
    /// Places uploaded images side by side from a point, at the top level.
    PlaceImages {
        paths: Vec<String>,
        x: f64,
        y: f64,
    },
}

/// What a layout action does. The server turns it into a console command.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum LayoutAction {
    /// Wrap in column or Wrap in row: `column` or `row`.
    Wrap {
        #[ts(as = "Vec<String>")]
        ids: Vec<ElementId>,
        direction: String,
    },
    Group {
        #[ts(as = "Vec<String>")]
        ids: Vec<ElementId>,
    },
    /// `expand()`: each element fills its parent.
    Expand {
        #[ts(as = "Vec<String>")]
        ids: Vec<ElementId>,
    },
    /// An empty column or row, centered on the slide: `column` or `row`.
    InsertRun { direction: String },
    AddItem {
        #[ts(as = "String")]
        group: ElementId,
    },
    /// Places a programmable component of `generator` (the only registered one when absent) in
    /// the middle of the slide at a default size.
    Component { generator: Option<String> },
    Grid {
        #[ts(as = "Vec<String>")]
        targets: Vec<ElementId>,
        /// `selection` or `copies`.
        source: String,
        cols: u32,
        rows: u32,
        gap: [f64; 2],
        cell: Option<[f64; 2]>,
        at: [f64; 2],
        /// `rows` or `columns`.
        order: String,
        /// `position` or `id`.
        by: String,
        group: bool,
    },
    Stagger {
        #[ts(as = "Vec<String>")]
        ids: Vec<ElementId>,
        start: u32,
        /// `top`, `left` or `id`.
        order: String,
        fade: bool,
        cues: bool,
    },
}

/// A value typed into the panel.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, TS)]
#[serde(untagged)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum EditValue {
    Bool(bool),
    Number(f64),
    Pair([f64; 2]),
    Text(String),
    /// One of the dash row's presets, whose lengths follow the stroke width (feature 027).
    Preset {
        preset: String,
    },
    /// A whole edited gradient fill (feature 033).
    Gradient {
        gradient: GradientEdit,
    },
    /// The fill row's mode picker: `none`, `solid` or `gradient` (feature 033).
    Mode {
        mode: String,
    },
    /// `None` in the console: unset, automatic, or back to the default.
    Null(Option<()>),
}

/// A gradient as the panel edits it: the angle in degrees and `(position, color)` stops, each
/// color as typed (a literal or a constant's name).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct GradientEdit {
    pub angle: f64,
    pub stops: Vec<(f64, String)>,
}

/// How the canvas draws zoom groups and the slide camera (feature 036).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum ViewMode {
    /// As played: magnified.
    #[default]
    AsPlayed,
    /// Unzoomed, with the camera drawn as a frame.
    Flat,
}

/// What a panel edit changes. The server turns it into a console command.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum Change {
    /// A component's parameter (feature 023): `set` to `value` (JSON), `key` at the playhead
    /// with its value there, `remove_key` under the playhead, or `bind` to the expression
    /// `text`.
    Param {
        action: String,
        name: String,
        value: Option<String>,
        text: Option<String>,
    },
    /// Replaces an expression by the value it gives now: `el.unbind(member)`.
    Unbind { member: String },
    /// A group's variable, or the slide's when the target is `slide`: `set` (value or
    /// `=expression` in `text`, `ty` for a new one), `remove`, `rename` (the new name in `text`),
    /// `key` (the value in `text`, at the playhead).
    Variable {
        action: String,
        name: String,
        ty: Option<String>,
        text: Option<String>,
    },
    /// `el.member = value`.
    Set { member: String, value: EditValue },
    /// An optional property on (with its default) or off (`None`).
    Switch { member: String, on: bool },
    /// Keys the property at the playhead: `el.key(member)` (feature 019).
    AddKey { member: String },
    /// Removes the key at the playhead: `el.clear_key(member, at=…, segment=…)` (feature 019).
    RemoveKey { member: String },
    /// Removes every key of one property.
    ClearTrack { member: String },
    /// Keys the property at the playhead with the previous key's value (`key(..., hold=True)`).
    HoldKey { member: String },
    /// A property bound to an expression typed in its field, such as `box1.right + 10`.
    Expression { own: String, text: String },
    /// Binds `x` or `y` to another element's edge, keeping where the element is now:
    /// `el.x = other.ref.right + 24` (feature 017). `to` is an element ID or `slide`.
    BindTo { member: String, to: String },
    /// An element's alignment in its parent (the slide at the top level): `start`, `center`,
    /// `end`, `group`, or fractions with `x`/`y`, inside `to` when it is given.
    ChildAlign {
        choice: Option<String>,
        x: Option<f64>,
        y: Option<f64>,
        /// What to align inside, as a console expression; `None` for the parent.
        #[serde(default)]
        to: Option<String>,
    },
    /// Moves a child of the selected group to a place in its list.
    MoveChild { child: String, index: u32 },
    /// Takes an appearance property, or all of them, from the style again: `el.inherit(…)`, or
    /// `del project.styles.name.member` on a style (feature 028).
    Inherit { member: Option<String> },
    /// "New style from selection": `project.styles.from_element(el, name)`.
    NewStyle { name: String },
    /// "Update style from selection": `project.styles.name.update_from(el)`.
    UpdateStyle,
    /// `project.styles.old.rename(name)`; the target is the style.
    RenameStyle { name: String },
    /// `del project.styles.name`; the target is the style.
    DeleteStyle,
    /// A button of the multi-selection strip.
    Strip { action: String, gap: Option<f64> },
    /// Makes the targets exist for the whole scene: `el.always()`.
    Always,
    /// A fade-in or fade-out in seconds, or none.
    Fade { side: String, seconds: Option<f64> },
    /// A wipe in or out: a direction and its length in seconds, or none (feature 032).
    Wipe {
        side: String,
        direction: Option<String>,
        seconds: Option<f64>,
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

/// A line of one of the project's code files.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct CodeLocation {
    /// Relative to the project folder.
    pub file: String,
    /// Counted from 1.
    pub line: u32,
}

/// Where the project's code stands, as the editor window shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum CodeStateName {
    /// There is no prologue.py.
    None,
    Untrusted,
    Loading,
    Loaded,
    /// The code on disk failed to load; the last version that loaded is still in use.
    Failed,
}

/// How a code file differs from when the editor last had the project open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum FileChangeKind {
    Added,
    Changed,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct FileChange {
    pub file: String,
    pub change: FileChangeKind,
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
    /// A row or a column: it lays out its children.
    pub run: bool,
    /// A group, row or column: it holds children an element can be dropped into.
    pub container: bool,
    pub children: Vec<TreeRow>,
    pub alive: bool,
    /// Inside a component: its elements are generated and change only through the component's
    /// parameters, so the tree neither drags, drops into, nor renames them.
    pub locked: bool,
    /// The image path, for an image element, to match `FileStatus` entries.
    pub file: Option<String>,
    /// The program that opens the image, if one is set for its file type.
    pub program: Option<String>,
}

/// The colors of one element as drawn at the playhead, for its square in the tree (feature 026).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum Swatch {
    /// A rectangle, ellipse or path.
    Shape {
        /// The fill color, or a gradient's first stop's.
        fill: Option<String>,
        stroke: Option<SwatchStroke>,
        /// A gradient fill (feature 033), drawn as the canvas draws it.
        gradient: Option<SwatchGradient>,
    },
    /// The base color of text or code.
    Ink { color: String },
}

/// A gradient fill in a swatch: its angle in degrees and its stops, each a position from 0 to 1
/// and a resolved `#rrggbb` or `#rrggbbaa`.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct SwatchGradient {
    pub angle: f64,
    pub stops: Vec<(f64, String)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct SwatchStroke {
    pub color: String,
    pub width: f64,
    /// The dash pattern as drawn (feature 027); empty when solid.
    pub dash: Vec<f64>,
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
    /// The place in project code the text names, if it names one (feature 029).
    pub location: Option<CodeLocation>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct SegmentRow {
    pub id: String,
    pub cue: Option<String>,
    pub duration_ms: u32,
    /// Where the segment's idle tail starts: from here to its end nothing changes, so Next
    /// waits with no visible effect before reaching the cue. `None` when it has none.
    pub idle_from_ms: Option<u32>,
}

/// One animated property in the current segment.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct TrackRow {
    pub element: String,
    pub label: String,
    pub property: String,
    /// The element's parent in the tree, if it is not at the top level.
    pub parent: Option<String>,
    /// How deep the element is in the tree, 0 at the top level.
    pub depth: u32,
    /// Whether the element is alive at the playhead; keys of one that is not are drawn dimmed.
    pub alive: bool,
    pub keys: Vec<KeyInfo>,
}

/// One existing keyframe, as the timeline picks it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct KeyPickRow {
    #[ts(as = "String")]
    pub element: ElementId,
    pub property: String,
    pub segment: String,
    /// Milliseconds from the segment's start.
    pub at: u32,
}

/// One keyframe of a track row.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct KeyInfo {
    /// Milliseconds from the segment's start.
    pub at: u32,
    /// How the value approaches this key: `linear`, `ease-in`, `ease-out`, `ease-in-out` or `step`.
    pub ease: String,
    /// The value, shortened for a tooltip.
    pub value: String,
}

/// An image file in the project's `assets` folder.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct AssetFile {
    /// Relative to the project folder, such as `assets/logo.png`.
    pub path: String,
    pub kind: String,
    pub bytes: f64,
}

/// An element's birth segment in a stagger preview.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct BirthBadge {
    pub id: String,
    /// The segment number, counted from 1.
    pub segment: u32,
    /// The element's top-right corner on the slide, where the badge goes. Elements not alive
    /// at the playhead have no outline in the frame, so the position comes with the badge.
    pub x: f64,
    pub y: f64,
}

/// A project color, for the color fields' dropdown (feature 015).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct PaletteEntry {
    pub name: String,
    pub color: String,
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
    /// Runs `ff.update_stale()` in the console (feature 023).
    UpdateStale,
    /// Trusts the project's code (feature 029).
    TrustProject,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum ServerMessage {
    /// Regenerating a component for an edit made in the interface would break references
    /// (feature 023, FR-012). Accepting runs `command`, the edit with `force=True`, in the
    /// console.
    ConfirmBreak {
        text: String,
        references: Vec<String>,
        command: String,
    },
    /// Only the selection changed (feature 024, FR-009a). Sent instead of `state`, followed by
    /// the track rows and the panel.
    Selection {
        selection: Vec<String>,
        /// The slide itself is selected (feature 036).
        slide_selected: bool,
    },
    /// A project file's text, to open in the editor (feature 012, research R-14).
    ProjectFile {
        file: ProjectFile,
        text: String,
        digest: String,
    },
    /// The file was written; `digest` is its new digest.
    ProjectFileSaved {
        file: ProjectFile,
        digest: String,
    },
    /// The text was not saved: settings that are not valid, or a file that could not be written.
    ProjectFileError {
        file: ProjectFile,
        line: Option<u32>,
        message: String,
    },
    /// The file changed on disk since it was opened; nothing was written.
    ProjectFileConflict {
        file: ProjectFile,
        digest: String,
    },
    State {
        project_name: String,
        scenes: Vec<SceneRow>,
        current_scene: String,
        tree: Vec<TreeRow>,
        selection: Vec<String>,
        /// The slide itself is selected (feature 036).
        slide_selected: bool,
        /// How the canvas shows zoom groups and the slide camera (feature 036).
        view_mode: ViewMode,
        resolution: [u32; 2],
        can_undo: bool,
        can_redo: bool,
        segments: Vec<SegmentRow>,
        current_segment: u32,
        record: bool,
        /// The path or arrow in node editing, if any.
        node_edit: Option<String>,
        /// The project colors in file order, as `#rrggbbaa` (feature 015).
        palette: Vec<PaletteEntry>,
        /// The registered component generators, for the toolbar's Component menu (feature 023).
        generators: Vec<String>,
    },
    Tracks {
        rows: Vec<TrackRow>,
    },
    /// The swatch of every element that has one, by ID (feature 026). Replaces the last map;
    /// never sent while playing.
    Swatches {
        swatches: BTreeMap<String, Swatch>,
    },
    Thumbnail {
        scene: String,
        segment: String,
        png: String,
    },
    /// A small picture of one image file as the canvas draws it, for the tree (feature 026):
    /// sent when the path first appears, when its file reloads, and to a new window.
    ImageThumbnail {
        /// As written on the element.
        path: String,
        /// Base64 PNG, 24×24 device pixels; `None` if the file is missing or cannot be read.
        png: Option<String>,
    },
    EditHint {
        text: Option<String>,
    },
    /// Where the keys picked in the timeline are after an edit, so the selection follows them.
    KeySelection {
        picks: Vec<KeyPickRow>,
    },
    Geometry {
        seq: u32,
        frame_width: u32,
        frame_height: u32,
        bounds: Vec<ElementBounds>,
        /// The part that shows of each selected element that has a clip (feature 032).
        visible: Vec<ElementBounds>,
        segment: u32,
        ms: f64,
        playing: bool,
        /// Play or Present is waiting for the functions its bindings call to be baked.
        preparing: bool,
        overlay: Option<Box<Overlay>>,
        /// The camera of the selected zoom group or slide, in the flat view (feature 036).
        camera_frame: Option<CameraFrameView>,
    },
    Notice {
        level: NoticeLevel,
        text: String,
        action: Option<NoticeAction>,
        /// The place in project code the text names, if it names one (feature 029).
        location: Option<CodeLocation>,
    },
    Refused {
        request: String,
        reason: String,
    },
    SessionReplaced,
    /// The answer to `Ping`.
    Pong,
    /// The answer to `CheckExpression`: `error` is `None` when the text is fine.
    ExpressionChecked {
        request: u32,
        error: Option<ExpressionError>,
        /// The formatted result at the playhead when the text is fine; `mixed` when the
        /// targets of a multi-selection would differ (feature 019).
        value: Option<String>,
    },
    ConsoleLine {
        kind: ConsoleLineKind,
        text: String,
        /// The places in project code the text names, the innermost last.
        #[serde(default)]
        locations: Vec<CodeLocation>,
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
    /// Asks whether to trust the project folder's code. `changes` is empty when the folder
    /// has never been trusted.
    TrustQuestion {
        folder: String,
        files: Vec<String>,
        changes: Vec<FileChange>,
    },
    /// Sent on connect and on every change. `error` and `location` come with `failed`.
    CodeStatus {
        state: CodeStateName,
        error: Option<String>,
        location: Option<CodeLocation>,
    },
    HitResult {
        id: Option<String>,
        /// When picking: the tag or code line under the pointer, as a console expression
        /// such as `code1.tag("ret")` or `code1.line(3)`.
        part: Option<String>,
    },
    /// What the properties panel shows.
    Properties {
        view: Box<PanelView>,
    },
    /// A panel change was refused; `text` is the console's message.
    PropertyError {
        request: u32,
        text: String,
    },
    /// A panel change was applied.
    PropertyApplied {
        request: u32,
    },
    EditorOpened {
        id: String,
        kind: String,
        source: String,
        language: String,
        languages: Vec<String>,
        /// A new element that is not in the document until the editor closes.
        pending: bool,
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
    /// Asks whether the copies of `count` drawings get their own files or share the originals'.
    CopyDrawingsQuestion {
        request: u32,
        count: u32,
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
    /// Every style of the project, built-in ones first.
    Styles {
        styles: Vec<StyleSummary>,
    },
    /// The style the Styles view shows, or nothing.
    StyleRows {
        view: Option<Box<StyleView>>,
    },
    /// The tools that give new elements a style other than the built-in one.
    ToolStyles {
        styles: BTreeMap<Tool, String>,
    },
    /// A tool's element was committed: the tool goes back to select unless locked.
    ToolFinished {
        id: String,
        /// The tool that made it; the browser ignores this when another tool is active by now.
        tool: Tool,
        /// The `tool_session` of the press that made it, so a late answer is ignored once the
        /// tool has been chosen again.
        session: u32,
    },
    /// A dry run finished; the frame shows its result.
    DryRunResult {
        seq: u32,
        error: Option<String>,
        births: Vec<BirthBadge>,
        cells: Vec<ElementBounds>,
        extra_rows: u32,
    },
    Assets {
        files: Vec<AssetFile>,
    },
    AssetPreview {
        path: String,
        png: Option<String>,
        w: f64,
        h: f64,
        error: Option<String>,
    },
    ImageChecked {
        path: String,
        w: Option<f64>,
        h: Option<f64>,
        error: Option<String>,
    },
}

// ---- properties panel ---------------------------------------------------
