//! Shapes.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stroke {
    pub color: ColorRef,
    pub width: Coord,
}

pub(super) fn stroke_is_valid(stroke: Option<&Stroke>) -> bool {
    stroke.is_none_or(|s| s.width > Coord::ZERO)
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

pub(super) fn size_is_valid(value: Coord) -> bool {
    value > Coord::ZERO
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub(crate) w: Coord,
    pub(crate) h: Coord,
    /// Absent means no fill, as for ellipses (feature 012, FR-022).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) fill: Option<ColorRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) stroke: Option<Stroke>,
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

    pub fn fill(&self) -> Option<&ColorRef> {
        self.fill.as_ref()
    }
    pub fn stroke(&self) -> Option<&Stroke> {
        self.stroke.as_ref()
    }
}

impl Rect {
    pub fn new(
        (w, h): (Coord, Coord),
        fill: impl Into<Option<ColorRef>>,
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
        check(
            size_is_valid(self.w)
                && size_is_valid(self.h)
                && self.corner_radius >= Coord::ZERO
                && stroke_is_valid(self.stroke.as_ref()),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ellipse {
    pub(crate) w: Coord,
    pub(crate) h: Coord,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) fill: Option<ColorRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) stroke: Option<Stroke>,
}

getters!(Ellipse { w: Coord, h: Coord });

impl Ellipse {
    pub fn new(
        (w, h): (Coord, Coord),
        fill: impl Into<Option<ColorRef>>,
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

    pub fn fill(&self) -> Option<&ColorRef> {
        self.fill.as_ref()
    }
    pub fn stroke(&self) -> Option<&Stroke> {
        self.stroke.as_ref()
    }

    pub(super) fn validate(&self) -> Result<(), OpError> {
        check(
            size_is_valid(self.w) && size_is_valid(self.h) && stroke_is_valid(self.stroke.as_ref()),
        )
    }
}
