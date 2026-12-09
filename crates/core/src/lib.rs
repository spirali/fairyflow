//! The document model: pure data and the only code allowed to change it.
//! Free of file access and randomness, so it can compile to WASM.

pub mod bake;
pub mod color;
pub mod component;
pub mod coord;
pub mod copy;
#[cfg(feature = "test-counters")]
pub mod counters;
pub mod edit;
pub mod eval;
pub mod expr;

pub mod format;
pub mod gradient;
pub mod history;
pub mod ids;
pub mod key_edit;
pub mod layout;
pub mod markup;
pub mod member;
pub mod model;
pub mod moving;
pub mod number;
pub mod op;
pub mod palette;
pub mod path_end;
pub mod playback;
pub mod shape;
pub mod style;
pub mod talk;
pub mod timeline;
pub mod track;
pub mod transaction;
pub mod working;

pub use color::{Color, ColorRef};
pub use coord::{Coord, Ratio};
pub use eval::{
    Affine, Bounds, CallSite, Calls, ChildInfo, Diagnostic, MathMetrics, MathMetricsError,
    Measurer, Moment, NoCalls, NullMeasurer, PathEnds, Place, Reader, ResolvedElement,
    ResolvedFill, ResolvedKind, ResolvedScene, SiteOwner, TagMetrics, TextMetrics, evaluate,
    evaluate_with,
};
pub use expr::Expr;
pub use gradient::{Gradient, Stop as GradientStop};
pub use history::History;
pub use ids::{ElementId, IdAllocator, SceneId, SegmentId};
pub use key_edit::{KeyEdit, KeyEditResult, KeyPick};
pub use model::{
    Anchor, Code, Component, ConstValue, Direction, Document, Element, ElementKind, Ellipse,
    FontSettings, Group, Image, Lifetime, LineCap, Math, Origin, OutputValue, Paint, Param,
    ParamType, ParamValue, Part, Path, Placement, Port, PortAt, Rect, Scene, SceneCamera, Segment,
    Settings, SizeMode, Stroke, Text, TextStyle, Transform, VarType, VarValue, Variable,
    check_weight,
};
pub use op::{Op, OpError, SideEffect};
pub use path_end::{Head, HeadStyle, PathEnd};
pub use playback::{BACK_AGAIN_MS, Tick, Timeline};
pub use shape::{Node, Shape};
pub use style::{DashRef, Fill, NumberRef, Style, StyleProps, Theme};
pub use talk::{Moved, Stop, TalkPosition, stops};
pub use track::{Ease, Key, PropKey, Property, Track, Value, ValueType};
pub use transaction::Transaction;
pub use working::WorkingDocument;
