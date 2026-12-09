//! Group.

use super::*;

/// The axis a group lays its children out along, if it lays them out at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Row,
    Column,
}

pub(super) fn center_align() -> (Ratio, Ratio) {
    let half = Ratio::from_ten_thousandths(5_000);
    (half, half)
}

pub(super) fn is_center_align(align: &(Ratio, Ratio)) -> bool {
    *align == center_align()
}

pub(super) fn is_true(value: &bool) -> bool {
    *value
}

pub(super) fn yes() -> bool {
    true
}

fn one_ratio() -> Ratio {
    Ratio::ONE
}

fn is_one_ratio(value: &Ratio) -> bool {
    *value == Ratio::ONE
}

/// A group: the one container kind. Without a direction it places its children freely; with one
/// it lays them out in a row or a column. Its transform is on the element, as for every kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) direction: Option<Direction>,
    /// Where content goes inside the content box, as fractions: 0 is the left or top edge, 1 the
    /// right or bottom edge.
    #[serde(default = "center_align", skip_serializing_if = "is_center_align")]
    pub(crate) align: (Ratio, Ratio),
    #[serde(default, skip_serializing_if = "is_zero_coord")]
    pub(crate) gap: Coord,
    /// With a direction: keep room for children outside their lifetime.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub(crate) reserve: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) w: Option<Coord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) h: Option<Coord>,
    #[serde(default, skip_serializing_if = "is_zero_coord")]
    pub(crate) padding: Coord,
    /// How much the children are magnified inside the box (feature 036).
    #[serde(default = "one_ratio", skip_serializing_if = "is_one_ratio")]
    pub(crate) zoom: Ratio,
    /// The content point drawn at the box centre; `None` is the box centre itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) focus: Option<(Coord, Coord)>,
    /// Whether a zoom group cuts its children at its box.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub(crate) zoom_clip: bool,
}

impl Default for Group {
    fn default() -> Group {
        Group {
            direction: None,
            align: center_align(),
            gap: Coord::ZERO,
            reserve: true,
            w: None,
            h: None,
            padding: Coord::ZERO,
            zoom: Ratio::ONE,
            focus: None,
            zoom_clip: true,
        }
    }
}

getters!(Group {
    direction: Option<Direction>,
    align: (Ratio, Ratio),
    gap: Coord,
    reserve: bool,
    w: Option<Coord>,
    h: Option<Coord>,
    padding: Coord,
    zoom: Ratio,
    focus: Option<(Coord, Coord)>,
    zoom_clip: bool
});

impl Group {
    /// A row or a column, as stacks were: `align` is the cross-axis fraction.
    pub fn run(direction: Direction, cross: Ratio, gap: Coord, reserve: bool) -> Group {
        let half = Ratio::from_ten_thousandths(5_000);
        Group {
            direction: Some(direction),
            align: match direction {
                Direction::Column => (cross, half),
                Direction::Row => (half, cross),
            },
            gap,
            reserve,
            ..Group::default()
        }
    }

    pub fn with_direction(mut self, direction: Option<Direction>) -> Group {
        self.direction = direction;
        self
    }

    pub fn with_align(mut self, align: (Ratio, Ratio)) -> Group {
        self.align = align;
        self
    }

    pub fn with_size(mut self, w: Option<Coord>, h: Option<Coord>) -> Group {
        self.w = w;
        self.h = h;
        self
    }

    pub fn with_padding(mut self, padding: Coord) -> Group {
        self.padding = padding;
        self
    }

    pub fn with_zoom(mut self, zoom: Ratio) -> Group {
        self.zoom = zoom;
        self
    }

    pub fn with_focus(mut self, focus: Option<(Coord, Coord)>) -> Group {
        self.focus = focus;
        self
    }

    pub fn with_zoom_clip(mut self, zoom_clip: bool) -> Group {
        self.zoom_clip = zoom_clip;
        self
    }

    /// Whether `element`, which holds this group, zooms its children: its zoom is not 1, its
    /// focus is set, or either is keyed or bound (research R-08).
    pub fn is_zoom_group(&self, element: &Element) -> bool {
        self.zoom != Ratio::ONE
            || self.focus.is_some()
            || element.track(Property::Zoom).is_some()
            || element.track(Property::Focus).is_some()
            || element.expr(PropKey::Zoom).is_some()
            || element.expr(PropKey::Focus).is_some()
    }

    /// The fraction across the run's axis, for a row or a column.
    pub fn cross_align(&self) -> Ratio {
        match self.direction {
            Some(Direction::Row) => self.align.1,
            _ => self.align.0,
        }
    }

    pub(super) fn validate(&self) -> Result<(), OpError> {
        if self.zoom <= Ratio::ZERO {
            return Err(OpError::InvalidValue {
                member: "zoom",
                reason: "must be greater than 0".into(),
            });
        }
        check(
            self.gap >= Coord::ZERO
                && self.padding >= Coord::ZERO
                && self.w.is_none_or(size_is_valid)
                && self.h.is_none_or(size_is_valid),
        )
    }
}
