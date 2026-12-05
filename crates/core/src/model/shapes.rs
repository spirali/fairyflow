//! Shapes.

use super::*;

/// How the ends of every dash, and of an open path, are drawn (feature 027).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineCap {
    /// The stroke stops at the end, as SVG's `butt`.
    #[default]
    Flat,
    Round,
    Square,
}

impl LineCap {
    pub const ALL: [LineCap; 3] = [LineCap::Flat, LineCap::Round, LineCap::Square];

    pub fn parse(name: &str) -> Option<LineCap> {
        LineCap::ALL.into_iter().find(|cap| cap.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            LineCap::Flat => "flat",
            LineCap::Round => "round",
            LineCap::Square => "square",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stroke {
    pub color: ColorRef,
    pub width: Coord,
    /// Alternating dash and gap lengths in slide pixels, as typed; empty is solid.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dash: Vec<Coord>,
    /// How far along the pattern the outline starts.
    #[serde(default, skip_serializing_if = "is_zero_coord")]
    pub dash_offset: Coord,
    #[serde(default, skip_serializing_if = "is_flat")]
    pub line_cap: LineCap,
}

impl Stroke {
    /// A solid stroke with flat ends.
    pub fn solid(color: impl Into<ColorRef>, width: Coord) -> Stroke {
        Stroke {
            color: color.into(),
            width,
            dash: Vec::new(),
            dash_offset: Coord::ZERO,
            line_cap: LineCap::Flat,
        }
    }
}

fn is_flat(cap: &LineCap) -> bool {
    *cap == LineCap::Flat
}

/// Refuses a stroke without a width or with a negative dash length.
pub(super) fn check_stroke(stroke: Option<&Stroke>) -> Result<(), OpError> {
    let Some(stroke) = stroke else {
        return Ok(());
    };
    check(stroke.width > Coord::ZERO)?;
    if stroke.dash.iter().any(|length| *length < Coord::ZERO) {
        return Err(OpError::InvalidValue {
            member: "dash",
            reason: "lengths must be 0 or more".to_string(),
        });
    }
    Ok(())
}

/// A font weight as a whole number from 1 to 1000.
pub fn check_weight(weight: f64) -> Result<u16, OpError> {
    if weight.fract() == 0.0 && (1.0..=1000.0).contains(&weight) {
        Ok(weight as u16)
    } else {
        Err(OpError::InvalidValue {
            member: "weight",
            reason: "must be a whole number from 1 to 1000".to_string(),
        })
    }
}

pub(super) fn check(valid: bool) -> Result<(), OpError> {
    if valid {
        Ok(())
    } else {
        Err(OpError::InvalidGeometry)
    }
}

pub(super) fn is_zero_coord(value: &Coord) -> bool {
    *value == Coord::ZERO
}

pub(super) fn is_zero_ratio(value: &Ratio) -> bool {
    *value == Ratio::ZERO
}

pub(super) fn size_is_valid(value: Coord) -> bool {
    value > Coord::ZERO
}

/// What a rectangle, ellipse or path is filled with (feature 033): a color, or a linear
/// gradient. No fill is `None` around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Paint {
    Color(ColorRef),
    Linear(Gradient),
}

impl Paint {
    pub fn color(&self) -> Option<&ColorRef> {
        match self {
            Paint::Color(color) => Some(color),
            Paint::Linear(_) => None,
        }
    }

    pub fn gradient(&self) -> Option<&Gradient> {
        match self {
            Paint::Linear(gradient) => Some(gradient),
            Paint::Color(_) => None,
        }
    }
}

/// Written as a fill is: the color, or `{"linear": {...}}`.
impl Serialize for Paint {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Paint::Color(color) => color.serialize(serializer),
            Paint::Linear(gradient) => gradient.serialize(serializer),
        }
    }
}

impl From<ColorRef> for Paint {
    fn from(color: ColorRef) -> Paint {
        Paint::Color(color)
    }
}

impl From<Color> for Paint {
    fn from(color: Color) -> Paint {
        Paint::Color(color.into())
    }
}

impl From<ColorRef> for Option<Paint> {
    fn from(color: ColorRef) -> Option<Paint> {
        Some(Paint::Color(color))
    }
}

impl From<Color> for Option<Paint> {
    fn from(color: Color) -> Option<Paint> {
        Some(Paint::Color(color.into()))
    }
}

impl From<Gradient> for Option<Paint> {
    fn from(gradient: Gradient) -> Option<Paint> {
        Some(Paint::Linear(gradient))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub(crate) w: Coord,
    pub(crate) h: Coord,
    /// Absent means no fill, as for ellipses (feature 012, FR-022). Like the stroke and the
    /// corner radius, derived from the element's style link, so not part of the file.
    #[serde(skip)]
    pub(crate) fill: Option<Paint>,
    #[serde(skip)]
    pub(crate) stroke: Option<Stroke>,
    #[serde(skip)]
    pub(crate) corner_radius: Coord,
}

getters!(Rect {
    w: Coord,
    h: Coord,
    corner_radius: Coord
});

impl Rect {
    /// The same rectangle with another size.
    pub fn with_size(mut self, (w, h): (Coord, Coord)) -> Rect {
        self.w = w;
        self.h = h;
        self
    }

    pub fn fill(&self) -> Option<&Paint> {
        self.fill.as_ref()
    }
    pub fn stroke(&self) -> Option<&Stroke> {
        self.stroke.as_ref()
    }
}

impl Rect {
    pub fn new(
        (w, h): (Coord, Coord),
        fill: impl Into<Option<Paint>>,
        stroke: Option<Stroke>,
        corner_radius: Coord,
    ) -> Rect {
        Rect {
            w,
            h,
            fill: fill.into(),
            stroke,
            corner_radius,
        }
    }

    pub(crate) fn validate(&self) -> Result<(), OpError> {
        check(size_is_valid(self.w) && size_is_valid(self.h) && self.corner_radius >= Coord::ZERO)?;
        check_stroke(self.stroke.as_ref())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ellipse {
    pub(crate) w: Coord,
    pub(crate) h: Coord,
    #[serde(skip)]
    pub(crate) fill: Option<Paint>,
    #[serde(skip)]
    pub(crate) stroke: Option<Stroke>,
}

getters!(Ellipse { w: Coord, h: Coord });

impl Ellipse {
    pub fn new(
        (w, h): (Coord, Coord),
        fill: impl Into<Option<Paint>>,
        stroke: Option<Stroke>,
    ) -> Ellipse {
        Ellipse {
            w,
            h,
            fill: fill.into(),
            stroke,
        }
    }

    /// The same ellipse with another size.
    pub fn with_size(mut self, (w, h): (Coord, Coord)) -> Ellipse {
        self.w = w;
        self.h = h;
        self
    }

    pub fn fill(&self) -> Option<&Paint> {
        self.fill.as_ref()
    }
    pub fn stroke(&self) -> Option<&Stroke> {
        self.stroke.as_ref()
    }

    pub(super) fn validate(&self) -> Result<(), OpError> {
        check(size_is_valid(self.w) && size_is_valid(self.h))?;
        check_stroke(self.stroke.as_ref())
    }
}
