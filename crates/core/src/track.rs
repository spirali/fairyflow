//! Keyframes: how a property changes over a scene's segments.

use crate::color::ColorRef;
use crate::coord::{Coord, Ratio};
use crate::gradient::{Gradient, Stop as GradientStop};
use crate::ids::SegmentId;
use crate::model::{ConstValue, ElementKind};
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
    /// A stroke's whole dash pattern, keyed as one value (feature 027).
    Dash,
    DashOffset,
    ClipLeft,
    ClipTop,
    ClipRight,
    ClipBottom,
    /// A zoom group's or the slide camera's zoom factor (feature 036).
    Zoom,
    /// The content point a zoom group or the slide camera shows at its box centre.
    Focus,
}

impl Property {
    /// The property with this console name, as `name()` gives it.
    pub fn from_name(name: &str) -> Option<Property> {
        Property::ALL.into_iter().find(|p| p.name() == name)
    }

    pub const ALL: [Property; 24] = [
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
        Property::Dash,
        Property::DashOffset,
        Property::ClipLeft,
        Property::ClipTop,
        Property::ClipRight,
        Property::ClipBottom,
        Property::Zoom,
        Property::Focus,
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
            (Property::Zoom, Value::Number(n)) => *n > Ratio::ZERO,
            (Property::Focus, Value::Point(..)) => true,
            (Property::Focus, _) => false,
            (Property::Shape, Value::Shape(_)) => true,
            (Property::Shape, _) | (_, Value::Shape(_)) => false,
            (Property::Dash, Value::Dash(lengths)) => lengths.iter().all(|c| *c >= Coord::ZERO),
            (Property::Dash, _) | (_, Value::Dash(_)) => false,
            // Fills only: strokes, text and backgrounds refuse gradients (feature 033, FR-013).
            (Property::Fill, Value::Linear(g)) => g.validate().is_ok(),
            (_, Value::Linear(_)) => false,
            (_, Value::Point(..) | Value::Bool(_) | Value::Str(_)) => false,
            (Property::Fill | Property::StrokeColor, Value::Color(_)) => true,
            (Property::Fill | Property::StrokeColor, Value::Number(_)) => false,
            (_, Value::Color(_)) => false,
            (Property::ScaleX | Property::ScaleY, Value::Number(n)) => *n > Ratio::ZERO,
            (Property::Opacity, Value::Number(n)) => (Ratio::ZERO..=Ratio::ONE).contains(n),
            (
                Property::ClipLeft | Property::ClipTop | Property::ClipRight | Property::ClipBottom,
                Value::Number(n),
            ) => (Ratio::ZERO..=Ratio::ONE).contains(n),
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

/// A property an expression can bind: every keyable property except `Shape` and `Dash`, plus
/// group layout settings and the point-valued pairs (feature 017).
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
    DashOffset,
    ClipLeft,
    ClipTop,
    ClipRight,
    ClipBottom,
    Zoom,
    Focus,
}

impl PropKey {
    /// The propkey with this console name, as `name()` gives it.
    pub fn from_name(name: &str) -> Option<PropKey> {
        PropKey::ALL.into_iter().find(|p| p.name() == name)
    }

    pub const ALL: [PropKey; 27] = [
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
        PropKey::DashOffset,
        PropKey::ClipLeft,
        PropKey::ClipTop,
        PropKey::ClipRight,
        PropKey::ClipBottom,
        PropKey::Zoom,
        PropKey::Focus,
    ];

    pub fn name(self) -> &'static str {
        crate::member::by_key(self).name
    }

    pub fn value_type(self) -> ValueType {
        match self {
            PropKey::Fill | PropKey::StrokeColor => ValueType::Color,
            PropKey::Pos | PropKey::End | PropKey::Pivot | PropKey::Focus => ValueType::Point,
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
            PropKey::DashOffset => Property::DashOffset,
            PropKey::ClipLeft => Property::ClipLeft,
            PropKey::ClipTop => Property::ClipTop,
            PropKey::ClipRight => Property::ClipRight,
            PropKey::ClipBottom => Property::ClipBottom,
            PropKey::Zoom => Property::Zoom,
            PropKey::Focus => Property::Focus,
            PropKey::Gap | PropKey::Padding | PropKey::Pos | PropKey::End | PropKey::Pivot => {
                return None;
            }
        })
    }
}

impl Property {
    /// The expression key for this property, or `None` for `Shape` and `Dash`, which take no
    /// expression.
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
            Property::Shape | Property::Dash => return None,
            Property::EndX => PropKey::EndX,
            Property::EndY => PropKey::EndY,
            Property::W => PropKey::W,
            Property::H => PropKey::H,
            Property::AlignX => PropKey::AlignX,
            Property::AlignY => PropKey::AlignY,
            Property::DashOffset => PropKey::DashOffset,
            Property::ClipLeft => PropKey::ClipLeft,
            Property::ClipTop => PropKey::ClipTop,
            Property::ClipRight => PropKey::ClipRight,
            Property::ClipBottom => PropKey::ClipBottom,
            Property::Zoom => PropKey::Zoom,
            Property::Focus => PropKey::Focus,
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
    /// A dash pattern, written `{"dash": [12, 6]}` so it never reads as a point.
    #[serde(with = "dash_wire")]
    Dash(Arc<[Coord]>),
    /// A linear gradient fill (feature 033), written `{"linear": {...}}` as fills are.
    #[serde(with = "linear_wire")]
    Linear(Arc<Gradient>),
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

    pub fn as_gradient(&self) -> Option<&Arc<Gradient>> {
        match self {
            Value::Linear(gradient) => Some(gradient),
            _ => None,
        }
    }

    pub fn as_dash(&self) -> Option<&[Coord]> {
        match self {
            Value::Dash(lengths) => Some(lengths),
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

/// The file form of [`Value::Dash`].
mod dash_wire {
    use crate::coord::Coord;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::sync::Arc;

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct DashWire {
        dash: Vec<Coord>,
    }

    pub fn serialize<S: Serializer>(lengths: &Arc<[Coord]>, s: S) -> Result<S::Ok, S::Error> {
        DashWire {
            dash: lengths.to_vec(),
        }
        .serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Arc<[Coord]>, D::Error> {
        DashWire::deserialize(d).map(|wire| wire.dash.into())
    }
}

/// The file form of [`Value::Linear`]: the gradient's own.
mod linear_wire {
    use crate::gradient::Gradient;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::sync::Arc;

    pub fn serialize<S: Serializer>(gradient: &Arc<Gradient>, s: S) -> Result<S::Ok, S::Error> {
        gradient.as_ref().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Arc<Gradient>, D::Error> {
        Gradient::deserialize(d).map(Arc::new)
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

fn mix_coord(a: &Coord, b: &Coord, u: f64) -> Coord {
    let value = a.to_f64() + (b.to_f64() - a.to_f64()) * u;
    Coord::from_f64(value).unwrap_or(*a)
}

/// `color` in the shape of `like`: the same positions and angle, every stop that color.
fn promoted(color: &ColorRef, like: &Gradient) -> Gradient {
    Gradient {
        angle: like.angle,
        stops: like
            .stops
            .iter()
            .map(|stop| GradientStop {
                pos: stop.pos,
                color: color.clone(),
            })
            .collect(),
    }
}

/// Two gradients with the same number of stops, blended; constants take their current values,
/// so the result has literal colors.
fn blend_gradients(
    a: &Gradient,
    b: &Gradient,
    u: f64,
    colors: &[(String, ConstValue)],
) -> Gradient {
    let resolve = |c: &ColorRef| c.resolve(colors).unwrap_or(crate::model::UNKNOWN_COLOR);
    let mix = |a: Ratio, b: Ratio| {
        Ratio::from_f64(a.to_f64() + (b.to_f64() - a.to_f64()) * u).unwrap_or(a)
    };
    Gradient {
        angle: mix(a.angle, b.angle),
        stops: a
            .stops
            .iter()
            .zip(&b.stops)
            .map(|(a, b)| GradientStop {
                pos: mix(a.pos, b.pos),
                color: ColorRef::Literal(resolve(&a.color).mix(resolve(&b.color), u)),
            })
            .collect(),
    }
}

fn blend(a: &Value, b: &Value, u: f64, colors: &[(String, ConstValue)]) -> Value {
    match (a, b) {
        (Value::Shape(a), Value::Shape(b)) => Value::Shape(Arc::new(a.blend(b, u))),
        (Value::Number(a), Value::Number(b)) => {
            let value = a.to_f64() + (b.to_f64() - a.to_f64()) * u;
            Value::Number(Ratio::from_f64(value).unwrap_or(*a))
        }
        (Value::Point(ax, ay), Value::Point(bx, by)) => {
            let mix = |a, b| mix_coord(a, b, u);
            Value::Point(mix(ax, bx), mix(ay, by))
        }
        // Patterns with different numbers of lengths hold the earlier one (feature 027).
        (Value::Dash(a), Value::Dash(b)) if a.len() == b.len() => Value::Dash(
            a.iter()
                .zip(b.iter())
                .map(|(a, b)| mix_coord(a, b, u))
                .collect(),
        ),
        // Gradients with the same number of stops blend stop by stop and in angle; a color
        // blends into a gradient as that gradient in the one color; other counts hold (R-05).
        (Value::Linear(a), Value::Linear(b)) if a.stops.len() == b.stops.len() => {
            Value::Linear(Arc::new(blend_gradients(a, b, u, colors)))
        }
        (Value::Color(a), Value::Linear(b)) => {
            Value::Linear(Arc::new(blend_gradients(&promoted(a, b), b, u, colors)))
        }
        (Value::Linear(a), Value::Color(b)) => {
            Value::Linear(Arc::new(blend_gradients(a, &promoted(b, a), u, colors)))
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

/// Where a moment falls in a track: on a held value, or between two keys of its own segment.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Span<'t> {
    Hold(&'t Value),
    /// `u` is the progress from `earlier` to `later`, already eased with `later.ease`.
    Between {
        earlier: &'t Key,
        later: &'t Key,
        u: f64,
    },
}

/// Where a moment falls in a track, or `None` if it has no keys.
///
/// Values change only between keys in the moment's own segment. Anywhere else
/// the latest earlier key holds, or the first key if none is earlier.
pub(crate) fn sample_span<'t>(
    track: &'t [Key],
    order: &SegmentOrder<'_>,
    segment: usize,
    t: f64,
) -> Option<Span<'t>> {
    let index_of = |key: &Key| order.get(&key.seg).copied().unwrap_or(0);
    let before = |key: &Key| {
        let at = index_of(key);
        at < segment || (at == segment && f64::from(key.at) <= t)
    };
    let next = track.partition_point(before);
    let Some(earlier) = next.checked_sub(1).map(|i| &track[i]) else {
        return track.first().map(|k| Span::Hold(&k.v));
    };
    match track.get(next) {
        Some(later) if index_of(earlier) == segment && index_of(later) == segment => {
            let span = f64::from(later.at) - f64::from(earlier.at);
            let u = (t - f64::from(earlier.at)) / span;
            Some(Span::Between {
                earlier,
                later,
                u: later.ease.apply(u.clamp(0.0, 1.0)),
            })
        }
        _ => Some(Span::Hold(&earlier.v)),
    }
}

/// The value of a track at a moment, or `None` if it has no keys.
pub(crate) fn sample(
    track: &[Key],
    order: &SegmentOrder<'_>,
    segment: usize,
    t: f64,
    colors: &[(String, ConstValue)],
) -> Option<Value> {
    Some(match sample_span(track, order, segment, t)? {
        Span::Hold(value) => value.clone(),
        Span::Between { earlier, later, u } => blend(&earlier.v, &later.v, u, colors),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dash_value_never_reads_as_a_point() {
        let (twelve, six) = (Coord::from_pixels(12), Coord::from_pixels(6));
        let point: Value = serde_json::from_str("[12,6]").unwrap();
        assert_eq!(point, Value::Point(twelve, six));
        let dash: Value = serde_json::from_str(r#"{"dash":[12,6]}"#).unwrap();
        assert_eq!(dash, Value::Dash(Arc::from([twelve, six])));
        assert_eq!(serde_json::to_string(&dash).unwrap(), r#"{"dash":[12,6]}"#);
    }

    #[test]
    fn a_gradient_value_reads_as_linear_and_others_keep_their_types() {
        let text = r#"{"linear":{"angle":90,"stops":[[0,"red"],[1,"white"]]}}"#;
        let linear: Value = serde_json::from_str(text).unwrap();
        assert!(linear.as_gradient().is_some(), "{linear:?}");
        let dash: Value = serde_json::from_str(r#"{"dash":[12,6]}"#).unwrap();
        assert!(dash.as_dash().is_some());
        let color: Value = serde_json::from_str(r#""red""#).unwrap();
        assert!(color.as_color().is_some());
        assert!(Property::Fill.accepts(&linear));
        assert!(!Property::StrokeColor.accepts(&linear));
    }
}
