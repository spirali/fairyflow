//! The fill an element draws at a moment: a color, or a gradient normalized for drawing
//! (feature 033).

use super::{Animated, Resolver};
use crate::color::Color;
use crate::eval::{Measurer, ResolvedFill};
use crate::gradient::Gradient;
use crate::model::{Element, Paint, Settings};

/// A gradient as every output draws it (data-model normalization): stop constants resolved
/// (a missing one draws in the unknown color, and the scene reports it), one stop or a gradient
/// line of zero length drawn solid, the angle taken modulo 360.
pub(crate) fn normalize(
    gradient: &Gradient,
    settings: &Settings,
    bounds: (f64, f64, f64, f64),
) -> ResolvedFill {
    let stops: Vec<(f64, Color)> = gradient
        .stops
        .iter()
        .map(|stop| (stop.pos.to_f64(), settings.resolve(&stop.color)))
        .collect();
    let angle = gradient.angle.to_f64().rem_euclid(360.0);
    let (_, _, w, h) = bounds;
    let radians = angle.to_radians();
    let length = w * radians.sin().abs() + h * radians.cos().abs();
    if stops.len() == 1 || length <= 1e-9 {
        return ResolvedFill::Solid(stops[0].1);
    }
    ResolvedFill::Linear {
        angle,
        stops,
        bounds,
    }
}

/// The tight box of a curve, not of its control points.
pub(super) fn curve_box(segments: &[kurbo::CubicBez]) -> (f64, f64, f64, f64) {
    use kurbo::ParamCurveExtrema;
    let rect = segments
        .iter()
        .map(|s| s.bounding_box())
        .reduce(|a, b| a.union(b))
        .unwrap_or_default();
    (rect.x0, rect.y0, rect.width(), rect.height())
}

impl<M: Measurer> Resolver<'_, M> {
    /// The fill drawn: a bound or keyed color, else a keyed gradient, else the stored paint.
    /// `bounds` gives the gradient box, asked for only when the fill is a gradient.
    pub(super) fn fill_of(
        &mut self,
        node: usize,
        animated: &Animated,
        stored: Option<&Paint>,
        bounds: impl FnOnce() -> (f64, f64, f64, f64),
    ) -> Option<ResolvedFill> {
        if let Some(color) = animated.fill {
            return Some(ResolvedFill::Solid(color));
        }
        if let Some(gradient) = self.gradients[node].clone() {
            return Some(self.gradient_fill(node, &gradient, bounds()));
        }
        match stored? {
            Paint::Color(color) => Some(ResolvedFill::Solid(self.settings.resolve(color))),
            Paint::Linear(gradient) => Some(self.gradient_fill(node, gradient, bounds())),
        }
    }

    /// A gradient normalized, with each stop that names no color constant reported.
    fn gradient_fill(
        &mut self,
        node: usize,
        gradient: &Gradient,
        bounds: (f64, f64, f64, f64),
    ) -> ResolvedFill {
        let id = self.nodes[node].element.id();
        for color in gradient.colors() {
            self.check_color(id, color);
        }
        normalize(gradient, self.settings, bounds)
    }

    /// Whether the fill is a gradient, keyed or stored, that no bound or keyed color overrides.
    pub(super) fn gradient_fill_shown(
        &self,
        node: usize,
        animated: &Animated,
        element: &Element,
    ) -> bool {
        animated.fill.is_none()
            && (self.gradients[node].is_some()
                || element
                    .kind()
                    .fill()
                    .is_some_and(|f| f.gradient().is_some()))
    }
}
