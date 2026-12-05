//! The colors the tree shows beside each element (feature 026): read from the resolved scene, so
//! a square matches the canvas, animated and expression-driven colors included.

use crate::protocol::{Swatch, SwatchGradient, SwatchStroke};
use fairyflow_core::eval::{ResolvedKind, ResolvedStroke};
use fairyflow_core::{Color, ElementKind, Paint, ResolvedFill, ResolvedScene, Settings};
use std::collections::BTreeMap;

/// The swatch of every element that has one, by ID. Images and containers have none.
pub(crate) fn swatches(resolved: &ResolvedScene, settings: &Settings) -> BTreeMap<String, Swatch> {
    resolved
        .elements
        .iter()
        .filter_map(|element| {
            let swatch = match &element.kind {
                ResolvedKind::Rect { fill, stroke, .. }
                | ResolvedKind::Ellipse { fill, stroke }
                | ResolvedKind::Path { fill, stroke, .. } => Swatch::Shape {
                    fill: fill.as_ref().and_then(|f| hex(f.first_color())),
                    stroke: stroke.as_ref().and_then(stroke_swatch),
                    gradient: match fill {
                        Some(ResolvedFill::Linear { angle, stops, .. }) => {
                            Some(swatch_gradient(*angle, stops.iter().copied()))
                        }
                        _ => None,
                    },
                },
                ResolvedKind::Text { text } => ink(settings.resolve(text.color())),
                ResolvedKind::Code { code } => ink(settings.resolve(code.color())),
                ResolvedKind::Math { math, .. } => ink(settings.resolve(&math.style.color)),
                ResolvedKind::Image { .. } | ResolvedKind::Group => return None,
            };
            Some((element.id.to_string(), swatch))
        })
        .collect()
}

/// The swatch of an appearance that is not on a slide, such as a style's on a sample element.
pub(crate) fn of_kind(kind: &ElementKind, settings: &Settings) -> Swatch {
    if let Some(words) = kind.text_style() {
        return ink(settings.resolve(&words.color));
    }
    let fill = match kind {
        ElementKind::Rect(rect) => rect.fill(),
        ElementKind::Ellipse(ellipse) => ellipse.fill(),
        ElementKind::Path(path) if path.shape().is_closed() => path.fill(),
        _ => None,
    };
    Swatch::Shape {
        fill: fill.and_then(|paint| {
            let color = match paint {
                Paint::Color(color) => color,
                Paint::Linear(gradient) => &gradient.stops[0].color,
            };
            hex(settings.resolve(color))
        }),
        gradient: fill.and_then(Paint::gradient).map(|gradient| {
            let stops = gradient
                .stops
                .iter()
                .map(|stop| (stop.pos.to_f64(), settings.resolve(&stop.color)));
            swatch_gradient(gradient.angle.to_f64().rem_euclid(360.0), stops)
        }),
        stroke: kind.stroke().and_then(|stroke| {
            Some(SwatchStroke {
                color: hex(settings.resolve(&stroke.color))?,
                width: stroke.width.to_f64(),
                dash: stroke.dash.iter().map(|length| length.to_f64()).collect(),
            })
        }),
    }
}

/// `#rrggbb`, or `#rrggbbaa` when not opaque; `None` for a color that shows nothing.
fn hex(color: Color) -> Option<String> {
    let [r, g, b, a] = color.rgba8();
    match a {
        0 => None,
        255 => Some(format!("#{r:02x}{g:02x}{b:02x}")),
        _ => Some(format!("#{r:02x}{g:02x}{b:02x}{a:02x}")),
    }
}

fn swatch_gradient(angle: f64, stops: impl Iterator<Item = (f64, Color)>) -> SwatchGradient {
    SwatchGradient {
        angle,
        // A transparent stop is still a stop: `#rrggbb00`.
        stops: stops
            .map(|(pos, color)| {
                (
                    pos,
                    hex(color).unwrap_or_else(|| crate::panel::color_text(color)),
                )
            })
            .collect(),
    }
}

fn stroke_swatch(stroke: &ResolvedStroke) -> Option<SwatchStroke> {
    Some(SwatchStroke {
        color: hex(stroke.color)?,
        width: stroke.width.to_f64(),
        dash: stroke.dash.to_vec(),
    })
}

fn ink(color: Color) -> Swatch {
    // Text in a transparent color shows nothing, but still has a color to name.
    let color = hex(color).unwrap_or_else(|| color.to_string());
    Swatch::Ink { color }
}
