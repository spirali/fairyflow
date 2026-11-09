//! The document model: pure data and the only code allowed to change it.
//! Free of file access and randomness, so it can compile to WASM.

pub mod color;
pub mod coord;
pub mod eval;
pub mod format;
pub mod history;
pub mod ids;
pub mod markup;
pub mod model;
pub mod op;
pub mod transaction;
pub mod working;

pub use color::Color;
pub use coord::{Coord, Ratio};
pub use eval::{
    Affine, Bounds, Diagnostic, Measurer, ResolvedElement, ResolvedKind, ResolvedScene, TagMetrics,
    TextMetrics, evaluate,
};
pub use history::History;
pub use ids::{ElementId, IdAllocator, SceneId};
pub use model::{
    Anchor, Code, Defaults, Document, Element, ElementKind, Ellipse, Group, Image, Line, Part,
    Placement, Rect, Reference, Relative, Scene, Settings, Stack, StackAlign, StackDirection,
    Stroke, Text,
};
pub use op::{Op, OpError, bake_dependents};
pub use transaction::Transaction;
pub use working::WorkingDocument;
