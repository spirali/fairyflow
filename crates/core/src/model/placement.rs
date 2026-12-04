//! Placement.

use super::*;

/// The point of an element's box that `x` and `y` place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Origin {
    /// Fractions of the box: `(0, 0)` is the top left, `(0.5, 0.5)` the center.
    Fraction(Ratio, Ratio),
    /// An open path's start node.
    Start,
}

impl Origin {
    pub const TOP_LEFT: Origin = Origin::Fraction(Ratio::ZERO, Ratio::ZERO);
}

impl Serialize for Origin {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Origin::Fraction(x, y) => (x, y).serialize(serializer),
            Origin::Start => serializer.serialize_str("start"),
        }
    }
}

impl<'de> Deserialize<'de> for Origin {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Origin, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Wire {
            Fraction(Ratio, Ratio),
            Word(String),
        }
        match Wire::deserialize(deserializer)? {
            Wire::Fraction(x, y) => Ok(Origin::Fraction(x, y)),
            Wire::Word(word) if word == "start" => Ok(Origin::Start),
            Wire::Word(word) => Err(serde::de::Error::custom(format!(
                "origin must be [fx, fy] or \"start\", not \"{word}\""
            ))),
        }
    }
}

pub(super) fn half_pivot() -> (Ratio, Ratio) {
    center_align()
}

pub(super) fn is_half_pivot(pivot: &(Ratio, Ratio)) -> bool {
    *pivot == half_pivot()
}

/// How an element is scaled, turned and faded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transform {
    pub(crate) scale_x: Ratio,
    pub(crate) scale_y: Ratio,
    /// In degrees, to two decimals.
    pub(crate) rotation: Coord,
    pub(crate) opacity: Ratio,
    /// How much of each side is cut away, as a fraction of the element's clip reference area.
    /// A side at 0 does not clip.
    #[serde(default, skip_serializing_if = "is_zero_ratio")]
    pub(crate) clip_left: Ratio,
    #[serde(default, skip_serializing_if = "is_zero_ratio")]
    pub(crate) clip_top: Ratio,
    #[serde(default, skip_serializing_if = "is_zero_ratio")]
    pub(crate) clip_right: Ratio,
    #[serde(default, skip_serializing_if = "is_zero_ratio")]
    pub(crate) clip_bottom: Ratio,
    /// What `x` and `y` place. `None` is the default for the kind: the start node of a path
    /// with an end, the top left of anything else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) origin: Option<Origin>,
    /// The point scale and rotation turn about, as fractions of the element's box.
    #[serde(default = "half_pivot", skip_serializing_if = "is_half_pivot")]
    pub(crate) pivot: (Ratio, Ratio),
}

getters!(Transform {
    scale_x: Ratio,
    scale_y: Ratio,
    rotation: Coord,
    opacity: Ratio,
    clip_left: Ratio,
    clip_top: Ratio,
    clip_right: Ratio,
    clip_bottom: Ratio
});

impl Default for Transform {
    fn default() -> Transform {
        Transform::identity()
    }
}

impl Transform {
    pub fn new(scale_x: Ratio, scale_y: Ratio, rotation: Coord, opacity: Ratio) -> Transform {
        Transform {
            scale_x,
            scale_y,
            rotation,
            opacity,
            clip_left: Ratio::ZERO,
            clip_top: Ratio::ZERO,
            clip_right: Ratio::ZERO,
            clip_bottom: Ratio::ZERO,
            origin: None,
            pivot: half_pivot(),
        }
    }

    /// The four clip fractions: left, top, right, bottom.
    pub fn clip(&self) -> (Ratio, Ratio, Ratio, Ratio) {
        (
            self.clip_left,
            self.clip_top,
            self.clip_right,
            self.clip_bottom,
        )
    }

    pub fn with_clip(mut self, left: Ratio, top: Ratio, right: Ratio, bottom: Ratio) -> Transform {
        self.clip_left = left;
        self.clip_top = top;
        self.clip_right = right;
        self.clip_bottom = bottom;
        self
    }

    /// Whether any side is clipped.
    pub fn has_clip(&self) -> bool {
        self.clip() != (Ratio::ZERO, Ratio::ZERO, Ratio::ZERO, Ratio::ZERO)
    }

    /// The pivot as fractions of the box; `(0.5, 0.5)` unless set.
    pub fn pivot(&self) -> (Ratio, Ratio) {
        self.pivot
    }

    pub fn with_pivot(mut self, pivot: (Ratio, Ratio)) -> Transform {
        self.pivot = pivot;
        self
    }

    /// What `x` and `y` place, if the element says; otherwise it is the kind's default.
    pub fn origin(&self) -> Option<Origin> {
        self.origin
    }

    pub fn with_origin(mut self, origin: Option<Origin>) -> Transform {
        self.origin = origin;
        self
    }

    pub fn identity() -> Transform {
        Transform::new(Ratio::ONE, Ratio::ONE, Coord::ZERO, Ratio::ONE)
    }

    /// Whether it neither scales nor rotates.
    pub fn is_unscaled_and_unrotated(&self) -> bool {
        self.scale_x == Ratio::ONE && self.scale_y == Ratio::ONE && self.rotation == Coord::ZERO
    }

    pub(crate) fn validate(&self) -> Result<(), OpError> {
        for (member, value) in [
            ("clip_left", self.clip_left),
            ("clip_top", self.clip_top),
            ("clip_right", self.clip_right),
            ("clip_bottom", self.clip_bottom),
        ] {
            if !(Ratio::ZERO..=Ratio::ONE).contains(&value) {
                return Err(OpError::InvalidValue {
                    member,
                    reason: "must be from 0 to 1".into(),
                });
            }
        }
        check(
            self.scale_x > Ratio::ZERO
                && self.scale_y > Ratio::ZERO
                && (Ratio::ZERO..=Ratio::ONE).contains(&self.opacity),
        )
    }
}

/// A point on an element's bounds, or on a tag's baseline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    Center,
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Baseline,
    /// An open path's start: its own anchor when placing it, or a point of a
    /// referenced open path.
    Start,
    /// An open path's end, as for `Start`.
    End,
    /// A point at fractions of the box: `(0, 0)` is the top left, `(0.5, 0.5)` the center and
    /// `(1, 1)` the bottom right. Stored as `{"fraction": [x, y]}`.
    Fraction(Ratio, Ratio),
}

/// A narrower part of a text or code element.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Part {
    Tag(String),
    /// First and last line, 1-based.
    Lines(u32, u32),
}

/// Where an element is, in its parent's coordinates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "PlacementFile", into = "PlacementFile")]
pub enum Placement {
    Absolute {
        x: Coord,
        y: Coord,
    },
    /// No position of its own: placed by the parent's alignment, or by its own alignment in the
    /// parent's content box. At the top level the slide is the parent box.
    Auto {
        align: Option<(Ratio, Ratio)>,
    },
}

impl Placement {
    pub fn at(x: Coord, y: Coord) -> Placement {
        Placement::Absolute { x, y }
    }

    pub fn origin() -> Placement {
        Placement::at(Coord::ZERO, Coord::ZERO)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum PlacementFile {
    Absolute { x: Coord, y: Coord },
    AutoAligned { align_self: (Ratio, Ratio) },
    // Matches anything, so it must stay last: no position keys means automatic.
    Auto {},
}

impl From<PlacementFile> for Placement {
    fn from(file: PlacementFile) -> Placement {
        match file {
            PlacementFile::Absolute { x, y } => Placement::Absolute { x, y },
            PlacementFile::AutoAligned { align_self } => Placement::Auto {
                align: Some(align_self),
            },
            PlacementFile::Auto {} => Placement::Auto { align: None },
        }
    }
}

impl From<Placement> for PlacementFile {
    fn from(placement: Placement) -> PlacementFile {
        match placement {
            Placement::Absolute { x, y } => PlacementFile::Absolute { x, y },
            Placement::Auto {
                align: Some(align_self),
            } => PlacementFile::AutoAligned { align_self },
            Placement::Auto { align: None } => PlacementFile::Auto {},
        }
    }
}
