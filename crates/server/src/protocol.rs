//! Messages between the editor window and the server. TypeScript types are
//! generated from these by `cargo test`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, TS)]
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
        /// The image to place, with the image tool.
        #[serde(default)]
        image: Option<String>,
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
        id: String,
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
        element: String,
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
    /// Adds a key repeating the previous key's value, so the property stays still until then.
    KeyHoldHere {
        element: String,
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
    /// Clears a track's keys in the current segment.
    TrackClear {
        element: String,
        property: String,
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
        ids: Vec<String>,
        parent: Option<String>,
        index: u32,
    },
    /// Answers `CopyDrawingsQuestion`.
    CopyDrawingsAnswer {
        request: u32,
        choice: CopyDrawingsChoice,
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
        change: Change,
    },
    /// Starts a live preview of a property (a label drag, held arrow keys, a color picker).
    PanelGestureBegin {
        targets: Vec<String>,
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
    /// Asks for the hint an edit would show, without making it.
    PropertyPreview {
        targets: Vec<String>,
        member: String,
        value: EditValue,
    },
    /// While on, canvas clicks answer with `HitResult` (with the part) instead of selecting.
    PickMode {
        on: bool,
    },
    /// Moves the playhead to the next key of one property.
    GoPropertyKey {
        id: String,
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
        ids: Vec<String>,
        direction: String,
    },
    Group {
        ids: Vec<String>,
    },
    /// `expand()`: each element fills its parent.
    Expand {
        ids: Vec<String>,
    },
    /// An empty column or row, centered on the slide: `column` or `row`.
    InsertRun {
        direction: String,
    },
    AddItem {
        group: String,
    },
    /// Places a programmable component of `generator` (the only registered one when absent) in
    /// the middle of the slide at a default size.
    Component {
        generator: Option<String>,
    },
    Grid {
        targets: Vec<String>,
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
        ids: Vec<String>,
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
    /// `None` in the console: unset, automatic, or back to the default.
    Null(Option<()>),
}

/// What a panel edit changes. The server turns it into a console command.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum Change {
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
    /// A length's unit: `px`, `fill` or `relative`.
    Unit { member: String, unit: String },
    /// Keys the property at the playhead: `el.key(member)` (feature 019).
    AddKey { member: String },
    /// Removes the key at the playhead: `el.clear_key(member, at=…, segment=…)` (feature 019).
    RemoveKey { member: String },
    /// Removes every key of one property.
    ClearTrack { member: String },
    /// Keys the property at the playhead with the previous key's value (`key(..., hold=True)`).
    HoldKey { member: String },
    /// Changes a relation: its anchor on the reference, the reference, or the offset.
    /// `own` is the element's own anchor (`left`, …), or `start`/`end` for an arrow end.
    Relation {
        own: String,
        anchor: Option<String>,
        reference: Option<String>,
        offset: Option<[f64; 2]>,
    },
    /// A relation typed as a console expression, such as `box1.right + (10, 0)`.
    Expression { own: String, text: String },
    /// Binds `x` or `y` to another element's edge, keeping where the element is now:
    /// `el.x = other.ref.right + 24` (feature 017). `to` is an element ID or `slide`.
    BindTo { member: String, to: String },
    /// Replaces a relation by the absolute position it has now.
    Bake { own: String },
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
    /// A button of the multi-selection strip.
    Strip {
        action: String,
        gap: Option<f64>,
        keep: Option<bool>,
    },
    /// A fade-in or fade-out in seconds, or none.
    Fade { side: String, seconds: Option<f64> },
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
    /// Inside a component: its elements are generated and change only through the component's
    /// parameters, so the tree neither drags, drops into, nor renames them.
    pub locked: bool,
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
    pub element: String,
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

/// A relation drawn on the canvas: a dashed line from the point it refers to, to the element's
/// own anchor, so the line is the offset.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct OverlayRelation {
    /// The element placed by the relation.
    pub id: String,
    /// An arrow's end, when the relation places one; `None` for the element's own position.
    pub end: Option<ArrowSide>,
    /// The point referred to, and the element's own anchor, on the slide.
    pub from: [f64; 2],
    pub to: [f64; 2],
    /// The box referred to; `None` for the slide.
    pub target: Option<ElementBounds>,
    /// The expression, such as `box.right + (40, 0)`.
    pub label: String,
    /// It follows something selected, rather than being selected itself.
    pub follower: bool,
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
    /// A pinned path's first or last node: drawn with a ring (feature 012, design addendum).
    pub pinned: bool,
    /// That end is attached to another element: drawn with the relation badge.
    pub attached: bool,
}

/// What the node tool's pointer is over, without a press (design addendum "Node tool").
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct OverlayHover {
    /// A node: the cursor shows `move`.
    pub node: bool,
    /// A segment's cubic on the slide, drawn thicker; the cursor shows `grab`.
    pub segment: Option<[[f64; 2]; 4]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum OverlayMode {
    Selected,
    NodeEdit,
    Pen,
}

/// A child of a reserving row or column that is not alive at the playhead.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct ReservedSlot {
    pub bounds: ElementBounds,
    pub label: String,
}

/// What a row or column shows on the canvas (wireframe 10a).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct OverlayLayout {
    pub id: String,
    pub outline: ElementBounds,
    /// `column1 ↓ · gap 24`.
    pub label: String,
    /// `row` or `column`.
    pub direction: String,
    pub gap: f64,
    /// Bars between consecutive laid-out children, in order.
    pub gaps: Vec<ElementBounds>,
    pub reserved: Vec<ReservedSlot>,
    /// Where the "+ item" button sits; none for an empty row or column, which has nothing to copy.
    pub add_item: Option<[f64; 2]>,
    /// The insertion line while dropping into or reordering this row or column.
    pub insertion: Option<[[f64; 2]; 2]>,
}

/// The Arrange in grid preview's cells and origin.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct OverlayGrid {
    pub cells: Vec<ElementBounds>,
    pub origin: [f64; 2],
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
    /// The row or column in focus.
    pub layout: Option<OverlayLayout>,
    /// The caret of a new text or code element before its first character: x, y, height.
    pub text_cursor: Option<[f64; 3]>,
    /// A row or column child being dragged.
    pub ghost: Option<ElementBounds>,
    pub grid: Option<OverlayGrid>,
    /// The node tool's hover.
    pub hover: Option<OverlayHover>,
    /// The relations of the selection and of what directly follows it.
    pub relations: Vec<OverlayRelation>,
    /// A drag is moving something, so the relations are drawn as live links.
    pub moving: bool,
    /// Editor-only boxes for empty rows and columns (feature 018).
    pub placeholders: Vec<ElementBounds>,
    /// The resize handles of the one selected element (feature 022).
    pub resize: Option<OverlayResize>,
}

/// The eight resize handles of an element, in slide coordinates: top-left, top, top-right,
/// right, bottom-right, bottom, bottom-left, left.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct OverlayResize {
    pub id: String,
    pub handles: [[f64; 2]; 8],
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
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum ServerMessage {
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
    Thumbnail {
        scene: String,
        segment: String,
        png: String,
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
        segment: u32,
        ms: f64,
        playing: bool,
        /// Play or Present is waiting for the functions its bindings call to be baked.
        preparing: bool,
        overlay: Option<Box<Overlay>>,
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

/// What the properties panel shows: one element, several, or nothing.
#[derive(Debug, Clone, PartialEq, Serialize, TS, Default)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct PanelView {
    pub single: Option<SingleView>,
    pub multi: Option<MultiView>,
    /// During playback: values follow the playhead and cannot be edited.
    pub read_only: bool,
    /// The name of the component whose inside the selection is part of: its elements change only
    /// through the component's parameters, so the panel shows them read-only.
    pub locked_by: Option<String>,
    /// A console command is running, so changes are refused.
    pub busy: bool,
    /// The slide's own variables (feature 017), shown when nothing is selected.
    pub slide_variables: Vec<VariableView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct SingleView {
    pub id: String,
    pub name: Option<String>,
    /// As the tree shows it: `rect`, `row`, `column`, `group`, …
    pub kind: String,
    pub alive: bool,
    /// The panel's tabs for this element, in order (feature 012, research R-11).
    pub tabs: Vec<PanelTab>,
    /// A text or code element's source, shown in the Text tab until its editor opens.
    pub source: Option<String>,
    pub rows: Vec<PropertyRow>,
    pub position: PositionView,
    pub lifetime: LifetimeView,
    pub group: Option<GroupView>,
    pub child: Option<ChildPlacement>,
    /// A group's variables, in name order (feature 017).
    pub variables: Vec<VariableView>,
}

/// One variable of a group.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct VariableView {
    pub name: String,
    /// `number`, `color`, `bool`, `string` or `point`.
    #[serde(rename = "type")]
    #[ts(rename = "type")]
    pub ty: String,
    /// `const`, `keys` or `expr`.
    pub kind: String,
    /// The expression text, for `expr`.
    pub text: Option<String>,
    /// The value at the playhead, as the console would print it.
    pub value: String,
    pub keys: u32,
    /// Why its expression fails at the playhead, if it does.
    pub error: Option<String>,
    /// Where the value comes from at the playhead (feature 019).
    pub source: RowSource,
}

/// One property, with its value at the playhead and how it is defined.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct PropertyRow {
    /// The console member: `w`, `fill`, `start_head`, …
    pub member: String,
    pub label: String,
    /// `position`, `size`, `appearance` or `transform`; a divider separates them.
    pub section: String,
    /// The tab the row is shown in.
    pub tab: PanelTab,
    pub value: RowValue,
    pub state: RowState,
    /// Keys on this property's track in the scene.
    pub keys: u32,
    pub hint: Option<String>,
    pub editable: bool,
    /// Has an on/off switch.
    pub optional: bool,
    /// For lengths: the units the menu offers.
    pub units: Vec<String>,
    /// A problem shown at the field, such as a font that was not found (feature 015).
    pub problem: Option<String>,
    /// The expression this property is bound to, if it is (feature 017).
    pub binding: Option<BindingView>,
    /// Where the value comes from at the playhead (feature 019).
    pub source: RowSource,
    /// The values of a combined row, each with its own source; empty for single-value rows.
    pub parts: Vec<RowPart>,
    /// The member accepts key actions.
    pub keyable: bool,
    /// Multi view only: the shared formatted value of the bound targets; `None` is mixed.
    pub bound_value: Option<String>,
    /// Bound on at least one target.
    pub any_bound: bool,
    /// The distinct sources of the targets; `[source]` for one element.
    pub sources: Vec<RowSource>,
    /// A one-click change the panel suggests for this row (feature 022).
    pub offer: Option<RowOffer>,
}

/// A suggested change shown as a link under a field: setting `member` to nothing.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct RowOffer {
    pub label: String,
    pub member: String,
}

/// Where a row's value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum RowSource {
    Static,
    OnKey,
    Interpolated,
    Bound,
    BoundError,
    Mixed,
}

/// One value inside a combined row, such as a stroke's colour or width.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct RowPart {
    pub member: String,
    pub label: String,
    pub source: RowSource,
    pub keyable: bool,
    pub bindable: bool,
}

/// A property bound to an expression: the text as stored, and why it fails now, if it does.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct BindingView {
    /// The property key that holds the expression: `y`, `pos`, `w`, …
    pub key: String,
    pub text: String,
    /// What is wrong with it at the playhead; the field then shows the fallback value.
    pub error: Option<String>,
    /// The one element the expression reads, if it reads exactly one (feature 019).
    pub source: Option<String>,
    /// A remark about the binding, such as that its function exists only in the console
    /// (feature 021).
    pub note: Option<String>,
}

/// Where an expression typed in a field goes wrong, as byte offsets into the text.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct ExpressionError {
    pub start: u32,
    pub end: u32,
    pub message: String,
    pub unknown_name: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum RowValue {
    Number {
        value: f64,
    },
    Text {
        value: String,
    },
    Color {
        value: String,
    },
    /// Pixels, `rel(f, offset)` or `fill`; `px` is the size now.
    Length {
        px: f64,
        rel: Option<[f64; 2]>,
        fill: bool,
    },
    Pair {
        value: [f64; 2],
    },
    Choice {
        value: String,
        options: Vec<String>,
    },
    Bool {
        value: bool,
    },
    Stroke {
        color: String,
        width: f64,
    },
    Head {
        style: String,
        size: f64,
    },
    /// An optional property that is not set.
    Off,
    /// Several elements with different values.
    Mixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum RowState {
    Static,
    OnKey,
    Interpolated,
    Relation,
    Automatic,
    Mixed,
    ErrorCycle,
    ErrorDeadRef,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct PositionView {
    /// `absolute`, `relation`, `automatic` or `in_run` (placed by a row or column).
    pub mode: String,
    pub relation: Option<RelationView>,
    /// For arrows: the end's relation, when attached.
    pub end_relation: Option<RelationView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct RelationView {
    /// `left`, `center`, …, or `start`/`end` for an arrow end.
    pub own_anchor: String,
    /// `rect1`, `code1 › «ret»`, `code1 › line 3`, `slide`.
    pub reference: String,
    /// The reference as a console expression: `rect1`, `code1.tag("ret")`, `slide`.
    pub reference_expression: String,
    pub reference_id: Option<String>,
    pub anchor: String,
    pub allowed_anchors: Vec<String>,
    pub offset: [f64; 2],
    pub offset_state: RowState,
    /// As the console writes it: `rect1.right + (10, 0)`.
    pub expression: String,
    pub error: Option<RelationError>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum RelationError {
    Cycle { path: Vec<String> },
    DeadReference,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct SegmentRef {
    pub index: u32,
    pub cue: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum Fade {
    None,
    Seconds {
        value: f64,
    },
    /// Opacity is animated in another way.
    Custom,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct LifetimeView {
    pub born: Option<SegmentRef>,
    pub dies: Option<SegmentRef>,
    pub fade_in: Fade,
    pub fade_out: Fade,
    pub segments: Vec<SegmentRef>,
    pub playhead_segment: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct GroupView {
    /// `none`, `row` or `column`.
    pub direction: String,
    pub w: PropertyRow,
    pub h: PropertyRow,
    pub padding: PropertyRow,
    pub align: PropertyRow,
    pub gap: Option<PropertyRow>,
    pub reserve: Option<PropertyRow>,
    pub children: Vec<ChildRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct ChildRow {
    pub id: String,
    pub name: Option<String>,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct ChildPlacement {
    pub parent: String,
    /// `in_run`, `automatic` or `explicit`.
    pub mode: String,
    /// In a row or column: `start`, `center`, `end`, `group` (no own alignment), or `custom`.
    pub cross_axis: Option<String>,
    /// In a row or column: which axis the cross axis is, `x` (column) or `y` (row).
    pub cross: Option<String>,
    /// For an automatic child of a sized group: its own alignment, if any.
    pub align_self: Option<[f64; 2]>,
    /// The parent has a fixed size, so the child can be aligned in it.
    pub parent_sized: bool,
    /// What an `align_to` relation aligns the element inside, as a console expression
    /// (`slide`, `rect1`); `align_self` then holds its fractions.
    pub aligned_to: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct KindCount {
    pub kind: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct MultiView {
    pub ids: Vec<String>,
    pub count: u32,
    pub kinds: Vec<KindCount>,
    /// The properties every selected element has.
    pub rows: Vec<PropertyRow>,
    /// The tabs those rows are in, in order.
    pub tabs: Vec<PanelTab>,
    pub strip: StripState,
}

/// A project file the editor edits as text (feature 012, research R-14).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum ProjectFile {
    Settings,
    Prologue,
}

/// A tab of the Properties panel (feature 012, research R-11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum PanelTab {
    Text,
    Position,
    Style,
    Layout,
    Variables,
    Image,
    Lifetime,
}

/// Why each group of strip buttons is disabled, or `None` when enabled.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct StripState {
    pub align: Option<String>,
    pub distribute: Option<String>,
    pub center: Option<String>,
}

fn yes() -> bool {
    true
}
