//! The colors the tree shows beside each element (feature 026): read from the resolved scene, so
//! a square matches the canvas, animated and expression-driven colors included.

use crate::protocol::{Swatch, SwatchStroke};
use ff2_core::eval::{ResolvedKind, ResolvedStroke};
use ff2_core::{Color, ResolvedScene, Settings};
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
                    fill: fill.and_then(hex),
                    stroke: stroke.as_ref().and_then(stroke_swatch),
                },
                ResolvedKind::Text { text } => ink(settings.resolve(text.color())),
                ResolvedKind::Code { code } => ink(settings.resolve(code.color())),
                ResolvedKind::Image { .. } | ResolvedKind::Group => return None,
            };
            Some((element.id.to_string(), swatch))
        })
        .collect()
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
