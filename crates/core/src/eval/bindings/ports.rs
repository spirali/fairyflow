//! Where a component's port is when it is anchored to one of its children.

use super::{Context, EvalValue, Measurer, Problem, Resolver};
use crate::model::Anchor;

/// The member that reads a point of a box for a port's anchor.
fn anchor_member(anchor: Anchor) -> &'static str {
    match anchor {
        Anchor::Center | Anchor::Baseline => "center",
        Anchor::Left => "left_center",
        Anchor::Right => "right_center",
        Anchor::Top => "top_center",
        Anchor::Bottom => "bottom_center",
        Anchor::TopLeft => "top_left",
        Anchor::TopRight => "top_right",
        Anchor::BottomLeft => "bottom_left",
        Anchor::BottomRight => "bottom_right",
        Anchor::Start => "start",
        Anchor::End => "end",
        Anchor::Fraction(..) => "center",
    }
}

impl<M: Measurer> Resolver<'_, M> {
    /// The point of `anchor` on the element `base`. A formula's baseline anchor is on its
    /// baseline, below the middle (feature 031, FR-026).
    pub(super) fn anchored(
        &mut self,
        context: Context,
        base: &EvalValue,
        anchor: Anchor,
    ) -> Result<EvalValue, Problem> {
        let fraction = match anchor {
            Anchor::Fraction(fx, fy) => Some((fx.to_f64(), fy.to_f64())),
            Anchor::Baseline => {
                let region = self.region(base)?;
                region
                    .baseline
                    .filter(|_| region.rect.h > 0.0)
                    .map(|y| (0.5, (y - region.rect.y) / region.rect.h))
            }
            _ => None,
        };
        match fraction {
            Some((fx, fy)) => {
                let at = [EvalValue::Number(fx), EvalValue::Number(fy)];
                self.box_member(context, base, "point", &at)
            }
            None => self.box_member(context, base, anchor_member(anchor), &[]),
        }
    }
}
