//! Panel.

use super::*;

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
    /// The selected slide: its camera and its own variables (features 017 and 036).
    pub slide: Option<SlideView>,
    /// Whether each layout action would be accepted for the selection (feature 024, FR-012).
    pub layout_actions: Vec<LayoutActionState>,
    /// The style of the selected elements, when every one of them has one (feature 028).
    pub style: Option<SelectionStyle>,
}

/// The slide as the panel shows it when it is selected (feature 036).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct SlideView {
    pub name: String,
    pub tabs: Vec<PanelTab>,
    /// The camera's `zoom` and `focus` rows, which edit the target `scene`.
    pub rows: Vec<PropertyRow>,
    pub variables: Vec<VariableView>,
}

/// What the style actions need to know about the selection.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct SelectionStyle {
    /// The style the elements use, the built-in one of their kind included; `None` when they use
    /// different ones.
    pub name: Option<String>,
    /// An appearance property is set on at least one of them.
    pub overrides: bool,
}

/// What a panel change edits (feature 028).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum PanelTarget {
    /// The elements the change names.
    #[default]
    Selection,
    /// A style of the project, from the Styles view.
    Style { name: String },
}

/// A style as the Styles view lists it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct StyleSummary {
    pub name: String,
    pub builtin: bool,
    pub base: Option<String>,
    /// The style, its base, its base's base and so on.
    pub chain: Vec<String>,
    /// The style's look on an element of the kind it is for.
    pub swatch: Swatch,
    /// How many elements use it, and in how many scenes.
    pub users: u32,
    pub scenes: u32,
}

/// The style selected in the Styles view.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct StyleView {
    pub name: String,
    pub builtin: bool,
    pub chain: Vec<String>,
    /// The `base` picker; a built-in style has none.
    pub base: PropertyRow,
    /// Every style property, in groups (`section`).
    pub rows: Vec<PropertyRow>,
    pub users: u32,
    pub scenes: u32,
    /// While playing or while a console command runs, nothing can change.
    pub read_only: bool,
}

/// One layout action and whether the console would accept it for the selection now.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct LayoutActionState {
    /// `group`, `wrap_column`, `wrap_row` or `expand`.
    pub id: String,
    pub enabled: bool,
    /// Why not, when it is not enabled.
    pub reason: Option<String>,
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
    /// For a programmable component: its generator and whether it can change (feature 023).
    pub component: Option<ComponentView>,
    /// For a group, row or column: the header line of its folded Zoom section (feature 036).
    pub zoom_summary: Option<ZoomSummary>,
}

/// The one-line header of a group's Zoom section, such as `Zoom · 2.8× (keyed)`.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct ZoomSummary {
    pub text: String,
    /// The section starts open: the group zooms, or does not clip.
    pub open_by_default: bool,
}

/// What the panel shows of a programmable component.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct ComponentView {
    pub generator: String,
    /// The generator is registered now: the parameters and the size can change.
    pub available: bool,
    /// Why the parameters and size are locked, when they are.
    pub note: Option<String>,
    /// The editor found that the stored children differ from the current code's.
    pub stale: Option<StaleView>,
    /// The console name of the component, for the commands its notice runs.
    pub console_name: String,
    /// Where the generator is defined, for "Edit code" (feature 029).
    pub code: Option<crate::protocol::CodeLocation>,
    /// Why "Edit code" is unavailable, when it is.
    pub code_unavailable: Option<String>,
    /// One row per parameter, in declaration order (FR-021).
    pub params: Vec<ParamView>,
    /// The values the generator reported, at the playhead, read-only (feature 035).
    pub outputs: Vec<OutputView>,
}

/// One reported output value of a component, as text.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct OutputView {
    pub name: String,
    pub value: String,
}

/// One parameter row of a component.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct ParamView {
    pub name: String,
    /// `number`, `bool`, `string`, `color`, `point`, or `list:<item>`.
    #[serde(rename = "type")]
    #[ts(rename = "type")]
    pub ty: String,
    /// `const`, `keys` or `expr`.
    pub kind: String,
    /// The value at the playhead, as JSON.
    pub value: String,
    /// The expression, for `expr`.
    pub text: Option<String>,
    pub keys: u32,
    /// The range the generator declares, for numbers.
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// False when the generator is missing or the panel is read-only.
    pub editable: bool,
    /// Where the value comes from at the playhead, as for a variable (feature 019).
    pub source: RowSource,
    /// The values a choice parameter allows, in order; empty for a plain parameter.
    pub choices: Vec<String>,
    /// The carry expression, when the parameter has one (feature 035).
    pub carry: Option<String>,
    /// The component reports an output with this parameter's name, so it can be carried.
    pub carry_available: bool,
    /// A stored value is not among the current choices (the component is stale for it).
    pub invalid_choice: bool,
}

/// A stale component's notice.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct StaleView {
    /// `code_changed`, `impure` or `failed`.
    pub reason: String,
    /// The notice's text.
    pub text: String,
    /// The generator's error, for `failed`.
    pub error: Option<String>,
    /// The place in project code the error names.
    pub location: Option<crate::protocol::CodeLocation>,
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
    /// An expression can drive the row (from the member table, feature 024).
    pub bindable: bool,
    /// The row's member may be left automatic on this kind: "Make automatic" is offered.
    pub automatic: bool,
    /// How far one arrow-key press or drag step moves the value.
    pub step: f64,
    /// For the size rows: how the element's size is decided.
    pub size_mode: Option<SizeModeView>,
    /// The value comes from the element's style unless it is set on the element (feature 028).
    pub styled: bool,
    /// For an inherited value: the style that gives it, or `None` for the built-in value.
    pub inherited_from: Option<String>,
}

/// How the size of an element is decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
#[serde(rename_all = "snake_case")]
pub enum SizeModeView {
    /// Always stored: rectangle, ellipse and component.
    Fixed,
    /// Stored or automatic: image and group.
    Optional,
    /// Measured from the content: text and code.
    FromContent,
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
    /// Taken from a style (feature 028): `static` then means set on the element or style.
    Inherited,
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
    /// As on the row (feature 028).
    pub styled: bool,
    pub inherited_from: Option<String>,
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
    /// The place in project code the error names (feature 029).
    pub location: Option<crate::protocol::CodeLocation>,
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

/// A dash pattern the panel offers by name.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct DashPreset {
    pub name: String,
    /// Its lengths, as the pattern field shows them.
    pub text: String,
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
    /// A width or height: the size now, in pixels.
    Length {
        px: f64,
    },
    Pair {
        value: [f64; 2],
    },
    /// Four fractions of an element's sides: how much of each is clipped away (feature 032).
    Insets {
        left: f64,
        top: f64,
        right: f64,
        bottom: f64,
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
        /// The head styles to choose from, as the core defines them.
        options: Vec<String>,
    },
    /// A stroke's dash pattern (feature 027): the stored lengths at the playhead, the preset
    /// that gives them (or `custom`), and what each preset gives at the stroke's width.
    Dash {
        text: String,
        preset: String,
        presets: Vec<DashPreset>,
    },
    /// A style's number or dash pattern: a literal as typed, or a constant's name, with the
    /// constants it can name (feature 028).
    Ref {
        text: String,
        constants: Vec<String>,
    },
    /// A linear gradient fill (feature 033): its angle in degrees and its stops in order.
    Gradient {
        angle: f64,
        stops: Vec<GradientStopRow>,
    },
    /// An optional property that is not set.
    Off,
    /// Several elements with different values.
    Mixed,
}

/// One stop of a gradient row: its position from 0 to 1, its color as stored (a literal or a
/// constant's name), and that color resolved by the server, for the preview bar and the dots.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct GradientStopRow {
    pub position: f64,
    pub color: String,
    pub hex: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum RowState {
    Static,
    OnKey,
    Interpolated,
    Automatic,
    Mixed,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct PositionView {
    pub mode: PositionMode,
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

/// What a wipe at one end of an element's life is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum WipeKind {
    None,
    Wipe,
    /// The clip is animated in another way.
    Custom,
}

/// A wipe in or out read back from the clip keys (feature 032).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct Wipe {
    pub kind: WipeKind,
    pub direction: Option<String>,
    pub seconds: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct LifetimeView {
    pub born: Option<SegmentRef>,
    pub dies: Option<SegmentRef>,
    pub fade_in: Fade,
    pub fade_out: Fade,
    pub wipe_in: Wipe,
    pub wipe_out: Wipe,
    pub segments: Vec<SegmentRef>,
    pub playhead_segment: u32,
}

/// Which parts of a multi-selection's lifetime differ between its elements; those show as mixed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct LifetimeMixed {
    pub born: bool,
    pub dies: bool,
    pub fade_in: bool,
    pub fade_out: bool,
    pub wipe_in: bool,
    pub wipe_out: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct GroupView {
    pub direction: GroupDirection,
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

/// How a child is placed in its parent (feature 024: typed instead of free strings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum PlacementMode {
    /// Placed by its row or column.
    InRun,
    Automatic,
    Explicit,
}

/// A row or column child's alignment across the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum CrossAxis {
    Stretch,
    /// No alignment of its own: the group's.
    Group,
    Start,
    Center,
    End,
    Custom,
}

/// How an element's position is defined.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum PositionMode {
    Absolute,
    Automatic,
    /// Placed by a row or column.
    InRun,
}

/// Whether a group lays out its children.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub enum GroupDirection {
    None,
    Row,
    Column,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct ChildPlacement {
    pub parent: String,
    pub mode: PlacementMode,
    /// In a row or column.
    pub cross_axis: Option<CrossAxis>,
    /// In a row or column: which axis the cross axis is, `x` (column) or `y` (row).
    pub cross: Option<String>,
    /// For an automatic child of a sized group: its own alignment, if any.
    pub align_self: Option<[f64; 2]>,
    /// The parent has a fixed size, so the child can be aligned in it.
    pub parent_sized: bool,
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
    /// The tabs those rows are in, in order, and Lifetime, which every element has.
    pub tabs: Vec<PanelTab>,
    pub strip: StripState,
    /// The first element's lifetime; the parts in `lifetime_mixed` differ in the others.
    pub lifetime: LifetimeView,
    pub lifetime_mixed: LifetimeMixed,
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
    /// A component's parameters and its Edit code button.
    Parameters,
    Position,
    Style,
    Layout,
    Variables,
    Image,
    Lifetime,
    /// The slide's zoom and focus (feature 036).
    Camera,
}

/// Why each group of strip buttons is disabled, or `None` when enabled.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct StripState {
    pub align: Option<String>,
    pub distribute: Option<String>,
    pub center: Option<String>,
}

pub(super) fn yes() -> bool {
    true
}
