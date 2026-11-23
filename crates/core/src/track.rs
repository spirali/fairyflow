//! Keyframes: how a property changes over a scene's segments.

use crate::color::{Color, ColorRef};
use crate::coord::{Coord, Ratio};
use crate::ids::SegmentId;
use crate::model::ElementKind;
use crate::op::OpError;
use crate::shape::Shape;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

/// A property that can change over time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Property {
    X,
    Y,
    ScaleX,
    ScaleY,
    Rotation,
    Opacity,
    Fill,
    StrokeColor,
    StrokeWidth,
    /// Every node of a path or an arrow body, keyed as one value.
    Shape,
    /// An arrow end's absolute position, or its relation's offset.
    EndX,
    EndY,
    /// A group's fixed width and height, in slide pixels.
    W,
    H,
    /// A group's alignment fractions.
    AlignX,
    AlignY,
}

impl Property {
    /// The property with this console name, as `name()` gives it.
    pub fn from_name(name: &str) -> Option<Property> {
        Property::ALL.into_iter().find(|p| p.name() == name)
    }

    pub const ALL: [Property; 16] = [
        Property::X,
        Property::Y,
        Property::ScaleX,
        Property::ScaleY,
        Property::Rotation,
        Property::Opacity,
        Property::Fill,
        Property::StrokeColor,
        Property::StrokeWidth,
        Property::Shape,
        Property::EndX,
        Property::EndY,
        Property::W,
        Property::H,
        Property::AlignX,
        Property::AlignY,
    ];

    pub fn is_color(self) -> bool {
        matches!(self, Property::Fill | Property::StrokeColor)
    }

    pub fn is_position(self) -> bool {
        matches!(self, Property::X | Property::Y)
    }

    pub fn name(self) -> &'static str {
        crate::member::by_property(self).name
    }

    /// Whether an element of this kind has the property.
    pub fn applies_to(self, kind: &ElementKind) -> bool {
        crate::member::by_property(self).applies_to(kind)
    }

    fn accepts(self, value: &Value) -> bool {
        match (self, value) {
            (Property::Shape, Value::Shape(_)) => true,
            (Property::Shape, _) | (_, Value::Shape(_)) => false,
            (_, Value::Point(..) | Value::Bool(_) | Value::Str(_)) => false,
            (Property::Fill | Property::StrokeColor, Value::Color(_)) => true,
            (Property::Fill | Property::StrokeColor, Value::Number(_)) => false,
            (_, Value::Color(_)) => false,
            (Property::ScaleX | Property::ScaleY, Value::Number(n)) => *n > Ratio::ZERO,
            (Property::Opacity, Value::Number(n)) => (Ratio::ZERO..=Ratio::ONE).contains(n),
            (Property::StrokeWidth | Property::W | Property::H, Value::Number(n)) => {
                *n > Ratio::ZERO
            }
            (_, Value::Number(_)) => true,
        }
    }
}

/// The type of value a property or variable holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ValueType {
    Number,
    Color,
    Point,
}

/// A property an expression can bind: every keyable property except `Shape`, plus group
/// layout settings and the point-valued pairs (feature 017).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropKey {
    X,
    Y,
    ScaleX,
    ScaleY,
    Rotation,
    Opacity,
    Fill,
    StrokeColor,
    StrokeWidth,
    EndX,
    EndY,
    W,
    H,
    AlignX,
    AlignY,
    Gap,
    Padding,
    /// `(x, y)` as one point.
    Pos,
    /// An open path's end point.
    End,
    /// The rotation and scale center, in the element's own coordinates.
    Pivot,
}

impl PropKey {
    /// The propkey with this console name, as `name()` gives it.
    pub fn from_name(name: &str) -> Option<PropKey> {
        PropKey::ALL.into_iter().find(|p| p.name() == name)
    }

    pub const ALL: [PropKey; 20] = [
        PropKey::X,
        PropKey::Y,
        PropKey::ScaleX,
        PropKey::ScaleY,
        PropKey::Rotation,
        PropKey::Opacity,
        PropKey::Fill,
        PropKey::StrokeColor,
        PropKey::StrokeWidth,
        PropKey::EndX,
        PropKey::EndY,
        PropKey::W,
        PropKey::H,
        PropKey::AlignX,
        PropKey::AlignY,
        PropKey::Gap,
        PropKey::Padding,
        PropKey::Pos,
        PropKey::End,
        PropKey::Pivot,
    ];

    pub fn name(self) -> &'static str {
        crate::member::by_key(self).name
    }

    pub fn value_type(self) -> ValueType {
        match self {
            PropKey::Fill | PropKey::StrokeColor => ValueType::Color,
            PropKey::Pos | PropKey::End | PropKey::Pivot => ValueType::Point,
            _ => ValueType::Number,
        }
    }

    /// Whether an element of this kind has the property.
    pub fn applies_to(self, kind: &ElementKind) -> bool {
        crate::member::by_key(self).applies_to(kind)
    }

    /// The keyable property with the same meaning, if there is one.
    pub fn as_property(self) -> Option<Property> {
        Some(match self {
            PropKey::X => Property::X,
            PropKey::Y => Property::Y,
            PropKey::ScaleX => Property::ScaleX,
            PropKey::ScaleY => Property::ScaleY,
            PropKey::Rotation => Property::Rotation,
            PropKey::Opacity => Property::Opacity,
            PropKey::Fill => Property::Fill,
            PropKey::StrokeColor => Property::StrokeColor,
            PropKey::StrokeWidth => Property::StrokeWidth,
            PropKey::EndX => Property::EndX,
            PropKey::EndY => Property::EndY,
            PropKey::W => Property::W,
            PropKey::H => Property::H,
            PropKey::AlignX => Property::AlignX,
            PropKey::AlignY => Property::AlignY,
            PropKey::Gap | PropKey::Padding | PropKey::Pos | PropKey::End | PropKey::Pivot => {
                return None;
            }
        })
    }
}

impl Property {
    /// The expression key for this property, or `None` for `Shape`, which takes no expression.
    pub fn as_prop_key(self) -> Option<PropKey> {
        Some(match self {
            Property::X => PropKey::X,
            Property::Y => PropKey::Y,
            Property::ScaleX => PropKey::ScaleX,
            Property::ScaleY => PropKey::ScaleY,
            Property::Rotation => PropKey::Rotation,
            Property::Opacity => PropKey::Opacity,
            Property::Fill => PropKey::Fill,
            Property::StrokeColor => PropKey::StrokeColor,
            Property::StrokeWidth => PropKey::StrokeWidth,
            Property::Shape => return None,
            Property::EndX => PropKey::EndX,
            Property::EndY => PropKey::EndY,
            Property::W => PropKey::W,
            Property::H => PropKey::H,
            Property::AlignX => PropKey::AlignX,
            Property::AlignY => PropKey::AlignY,
        })
    }
}

/// How a value approaches a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ease {
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    Step,
}

impl Ease {
    /// An easing by name, with `-` or `_` between words: `ease-in` or `ease_in`.
    pub fn parse(name: &str) -> Option<Ease> {
        Some(match name.replace('-', "_").as_str() {
            "linear" => Ease::Linear,
            "ease_in" => Ease::EaseIn,
            "ease_out" => Ease::EaseOut,
            "ease_in_out" => Ease::EaseInOut,
            "step" => Ease::Step,
            _ => return None,
        })
    }

    /// Maps progress from 0 to 1 onto eased progress.
    pub fn apply(self, u: f64) -> f64 {
        match self {
            Ease::Linear => u,
            Ease::EaseIn => u * u,
            Ease::EaseOut => 1.0 - (1.0 - u) * (1.0 - u),
            Ease::EaseInOut => u * u * (3.0 - 2.0 * u),
            Ease::Step => 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Number(Ratio),
    Color(ColorRef),
    /// Two coordinates, for pair properties and point variables.
    Point(Coord, Coord),
    Bool(bool),
    Shape(Arc<Shape>),
    /// Last, so a string that reads as a color stays a color. Only variables and
    /// expression fallbacks of string type carry it.
    Str(String),
}

impl Value {
    pub fn as_number(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(n.to_f64()),
            _ => None,
        }
    }

    pub fn as_color(&self) -> Option<&ColorRef> {
        match self {
            Value::Color(c) => Some(c),
            _ => None,
        }
    }

    pub fn as_shape(&self) -> Option<&Arc<Shape>> {
        match self {
            Value::Shape(shape) => Some(shape),
            _ => None,
        }
    }
}

/// A value at a moment within a segment, and how it is approached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Key {
    pub seg: SegmentId,
    /// Milliseconds from the start of the segment.
    pub at: u32,
    pub v: Value,
    pub ease: Ease,
}

/// The keys of one property, in time order.
pub type Track = Vec<Key>;

/// Where each segment comes in the scene.
pub(crate) type SegmentOrder<'a> = HashMap<&'a SegmentId, usize>;

/// Checks a track's keys against its property and the scene's segments.
pub(crate) fn validate_track(
    property: Property,
    track: &[Key],
    order: &SegmentOrder<'_>,
) -> Result<(), OpError> {
    let mut previous: Option<(usize, u32)> = None;
    for key in track {
        let Some(&index) = order.get(&key.seg) else {
            return Err(OpError::UnknownSegment(key.seg.to_string()));
        };
        if !property.accepts(&key.v) {
            return Err(OpError::InvalidKey(property.name().to_string()));
        }
        let moment = (index, key.at);
        if previous.is_some_and(|p| p >= moment) {
            return Err(OpError::KeysOutOfOrder(property.name().to_string()));
        }
        previous = Some(moment);
    }
    Ok(())
}

fn blend(a: &Value, b: &Value, u: f64, colors: &[(String, Color)]) -> Value {
    match (a, b) {
        (Value::Shape(a), Value::Shape(b)) => Value::Shape(Arc::new(a.blend(b, u))),
        (Value::Number(a), Value::Number(b)) => {
            let value = a.to_f64() + (b.to_f64() - a.to_f64()) * u;
            Value::Number(Ratio::from_f64(value).unwrap_or(*a))
        }
        (Value::Point(ax, ay), Value::Point(bx, by)) => {
            let mix = |a: &Coord, b: &Coord| {
                let value = a.to_f64() + (b.to_f64() - a.to_f64()) * u;
                Coord::from_f64(value).unwrap_or(*a)
            };
            Value::Point(mix(ax, bx), mix(ay, by))
        }
        (Value::Color(a), Value::Color(b)) if a == b => Value::Color(a.clone()),
        (Value::Color(a), Value::Color(b)) => {
            // Project colors take their current values (feature 015).
            let resolve = |c: &ColorRef| c.resolve(colors).unwrap_or(crate::model::UNKNOWN_COLOR);
            Value::Color(ColorRef::Literal(resolve(a).mix(resolve(b), u)))
        }
        _ => a.clone(),
    }
}

/// The value of a track at a moment, or `None` if it has no keys.
///
/// Values change only between keys in the moment's own segment. Anywhere else
/// the latest earlier key holds, or the first key if none is earlier.
pub(crate) fn sample(
    track: &[Key],
    order: &SegmentOrder<'_>,
    segment: usize,
    t: f64,
    colors: &[(String, Color)],
) -> Option<Value> {
    let index_of = |key: &Key| order.get(&key.seg).copied().unwrap_or(0);
    let before = |key: &Key| {
        let at = index_of(key);
        at < segment || (at == segment && f64::from(key.at) <= t)
    };
    let next = track.partition_point(before);
    let Some(earlier) = next.checked_sub(1).map(|i| &track[i]) else {
        return track.first().map(|k| k.v.clone());
    };
    match track.get(next) {
        Some(later) if index_of(earlier) == segment && index_of(later) == segment => {
            let span = f64::from(later.at) - f64::from(earlier.at);
            let u = (t - f64::from(earlier.at)) / span;
            Some(blend(
                &earlier.v,
                &later.v,
                later.ease.apply(u.clamp(0.0, 1.0)),
                colors,
            ))
        }
        _ => Some(earlier.v.clone()),
    }
}
