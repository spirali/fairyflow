//! Overlay.

use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct ElementBounds {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// The camera frame of the flat view (feature 036): where a zoom group's box, or the slide,
/// looks onto the content.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/connection/generated/")]
pub struct CameraFrameView {
    /// Clockwise from the top left, in slide pixels.
    pub corners: [[f64; 2]; 4],
    /// The zoom handle, just inside the bottom right corner.
    pub handle: [f64; 2],
    /// `2.8×`, or `◆ f 24 · 2.8×` when the camera has a key at the playhead.
    pub label: String,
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
    /// `Row` or `Column`.
    pub direction: GroupDirection,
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
