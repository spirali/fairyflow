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
    padding: Coord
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

    /// The fraction across the run's axis, for a row or a column.
    pub fn cross_align(&self) -> Ratio {
        match self.direction {
            Some(Direction::Row) => self.align.1,
            _ => self.align.0,
        }
    }

    pub(super) fn validate(&self) -> Result<(), OpError> {
        check(
            self.gap >= Coord::ZERO
                && self.padding >= Coord::ZERO
                && self.w.is_none_or(size_is_valid)
                && self.h.is_none_or(size_is_valid),
        )
    }
}
