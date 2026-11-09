//! The document model: pure data and the only code allowed to change it.
//! Free of file access and randomness, so it can compile to WASM.

pub mod color;
pub mod coord;
pub mod eval;
pub mod format;
pub mod history;
pub mod ids;
pub mod model;
pub mod op;
pub mod transaction;
pub mod working;

pub use color::Color;
pub use coord::Coord;
pub use eval::{Bounds, ResolvedElement, ResolvedKind, ResolvedScene, evaluate};
pub use history::History;
pub use ids::{ElementId, IdAllocator, SceneId};
pub use model::{Defaults, Document, Element, ElementKind, Rect, Scene, Settings, Stroke};
pub use op::{Op, OpError};
pub use transaction::Transaction;
pub use working::WorkingDocument;
