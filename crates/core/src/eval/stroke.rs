//! The stroke an element draws at a moment, its dashes included (feature 027).

use super::Animated;
use crate::color::Color;
use crate::coord::Coord;
use crate::model::{LineCap, Settings, Stroke};
use std::sync::Arc;

/// A stroke with its color resolved, as the renderer draws it.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedStroke {
    pub color: Color,
    pub width: Coord,
    /// The pattern as drawn: empty for solid, otherwise an even number of lengths that add up
    /// to at least [`SHORTEST_DASH_REPEAT`] (feature 027).
    pub dash: Arc<[f64]>,
    /// How far along the pattern the outline starts, in slide pixels.
    pub dash_offset: f64,
    pub line_cap: LineCap,
}

/// A pattern that repeats more often than this, in slide pixels, is drawn solid.
const SHORTEST_DASH_REPEAT: f64 = 1.0;

/// The pattern every output draws for a stored or animated one: an odd number of lengths
/// repeats twice, so dashes and gaps alternate, and a repeat too short to see is solid.
fn drawn_dash(lengths: &[Coord]) -> Arc<[f64]> {
    let times = if lengths.len() % 2 == 1 { 2 } else { 1 };
    let drawn: Vec<f64> = std::iter::repeat_n(lengths, times)
        .flatten()
        .map(|length| length.to_f64())
        .collect();
    if drawn.iter().sum::<f64>() < SHORTEST_DASH_REPEAT {
        return Arc::from([]);
    }
    drawn.into()
}

impl Animated {
    /// The stroke drawn at this moment: the animated values over the stored ones. `dash` is
    /// the sampled pattern, when the pattern is animated.
    pub(super) fn stroke(
        &self,
        stored: Option<&Stroke>,
        dash: Option<&[Coord]>,
        settings: &Settings,
    ) -> Option<ResolvedStroke> {
        let width = self
            .stroke_width
            .and_then(|w| Coord::from_f64(w).ok())
            .filter(|w| *w > Coord::ZERO);
        let (color, width) = match stored {
            Some(stroke) => (
                self.stroke_color
                    .unwrap_or_else(|| settings.resolve(&stroke.color)),
                width.unwrap_or(stroke.width),
            ),
            None => (self.stroke_color?, width?),
        };
        let dash = dash.or_else(|| stored.map(|s| s.dash.as_slice()));
        Some(ResolvedStroke {
            color,
            width,
            dash: drawn_dash(dash.unwrap_or_default()),
            dash_offset: self
                .dash_offset
                .or_else(|| stored.map(|s| s.dash_offset.to_f64()))
                .unwrap_or(0.0),
            line_cap: stored.map_or(LineCap::Flat, |s| s.line_cap),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawn_dashes_alternate_and_are_visible() {
        let drawn = |lengths: &[f64]| {
            let lengths: Vec<Coord> = lengths
                .iter()
                .map(|l| Coord::from_f64(*l).unwrap())
                .collect();
            drawn_dash(&lengths).to_vec()
        };
        assert_eq!(drawn(&[10., 4., 2.]), [10., 4., 2., 10., 4., 2.]);
        assert_eq!(drawn(&[0., 8.]), [0., 8.]);
        assert_eq!(drawn(&[0.5, 0.5]), [0.5, 0.5]);
        assert_eq!(drawn(&[0.3, 0.3]), [0.0; 0]);
        assert_eq!(drawn(&[0., 0.]), [0.0; 0]);
        assert_eq!(drawn(&[]), [0.0; 0]);
    }
}
