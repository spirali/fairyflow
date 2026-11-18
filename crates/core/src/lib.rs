//! The document model: pure data and the only code allowed to change it.
//! Free of file access and randomness, so it can compile to WASM.

pub mod color;
pub mod coord;
pub mod copy;
pub mod eval;
pub mod format;
pub mod history;
pub mod ids;
pub mod key_edit;
pub mod layout;
pub mod markup;
pub mod model;
pub mod op;
pub mod palette;
pub mod path_end;
pub mod shape;
pub mod timeline;
pub mod track;
pub mod transaction;
pub mod working;

pub use color::{Color, ColorRef};
pub use coord::{Coord, Ratio};
pub use eval::{
    Affine, Bounds, Diagnostic, Measurer, NullMeasurer, PathEnds, ResolvedElement, ResolvedKind,
    ResolvedScene, TagMetrics, TextMetrics, evaluate,
};
pub use history::History;
pub use ids::{ElementId, IdAllocator, SceneId, SegmentId};
pub use key_edit::{KeyEdit, KeyEditResult, KeyPick};
pub use model::{
    Anchor, Code, Defaults, Direction, Document, Element, ElementKind, Ellipse, FontSettings,
    Group, Image, Length, Lifetime, Part, Path, Placement, Rect, Reference, Relative, Scene,
    Segment, Settings, Stroke, StyleDefaults, Text, TextStyle, Transform,
};
pub use op::{Op, OpError, bake_dependents};
pub use path_end::{Head, HeadStyle, PathEnd};
pub use shape::{Node, Shape};
pub use track::{Ease, Key, Property, Track, Value};
pub use transaction::Transaction;
pub use working::WorkingDocument;
