//! The persistent document. Fields are private to this crate, so the op layer
//! is the only way to change a document.

mod settings;
pub use settings::*;
mod shapes;
pub use shapes::*;
mod content;
pub use content::*;
mod group;
pub use group::*;
mod placement;
pub use placement::*;
mod timing;
pub use timing::*;
mod path;
pub use path::*;
mod kind;
pub use kind::*;
mod component;
pub use component::*;
mod element;
pub use element::*;
mod variable;
pub use variable::*;
mod scene;
pub use scene::*;
mod document;
pub use document::*;

use crate::color::{Color, ColorRef};
use crate::component::ComponentBake;
use crate::coord::{Coord, Ratio};
use crate::eval;
use crate::expr::Expr;
use crate::gradient::Gradient;
use crate::ids::{
    ElementId, SceneId, SegmentId, is_valid_element_name, is_valid_member_name, is_valid_scene_name,
};
use crate::markup;
use crate::op::OpError;
use crate::path_end::{Head, PathEnd};
use crate::shape::Shape;
use crate::style::StyleProps;
use crate::track::{self, Ease, Key, PropKey, Property, Track, Value, ValueType};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Generates read-only accessors for fields that are `Copy`.
macro_rules! getters {
    ($type:ident { $($field:ident : $value:ty),* $(,)? }) => {
        impl $type {
            $(pub fn $field(&self) -> $value { self.$field })*
        }
    };
}

pub(crate) use getters;
