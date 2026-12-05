//! The fill row (feature 033): a color, a gradient (blended between keys), or none.

use super::{PanelInput, animated, row};
use crate::panel::color_ref_text;
use crate::protocol::{GradientStopRow, PropertyRow, RowValue};
use fairyflow_core::timeline::value_at;
use fairyflow_core::track::{Property, Value};
use fairyflow_core::{Element, Settings};

/// The row value of a gradient: its stops as stored, with their colors resolved for the preview.
pub(crate) fn gradient_row(gradient: &fairyflow_core::Gradient, settings: &Settings) -> RowValue {
    RowValue::Gradient {
        angle: gradient.angle.to_f64(),
        stops: gradient
            .stops
            .iter()
            .map(|stop| GradientStopRow {
                position: stop.pos.to_f64(),
                color: color_ref_text(&stop.color),
                hex: crate::panel::color_text(settings.resolve(&stop.color)),
            })
            .collect(),
    }
}

pub(super) fn fill_row(
    ctx: &PanelInput<'_>,
    element: &Element,
    present: bool,
    optional: bool,
) -> PropertyRow {
    let value = match (present, fill_value(ctx, element)) {
        (true, Some(Value::Color(color))) => RowValue::Color {
            value: color_ref_text(&color),
        },
        (true, Some(Value::Linear(gradient))) => gradient_row(&gradient, ctx.settings),
        _ => RowValue::Off,
    };
    let mut result = animated(
        row("fill", "fill", "appearance", value),
        ctx.state(element, &[Property::Fill]),
    );
    result.optional = optional;
    result
}

/// The fill at the playhead: a color, or a gradient (blended between keys), as keyed or stored;
/// `None` for anything else.
fn fill_value(ctx: &PanelInput<'_>, element: &Element) -> Option<Value> {
    match value_at(
        ctx.scene,
        element,
        Property::Fill,
        ctx.playhead,
        &ctx.settings.constants,
    ) {
        value @ (Value::Color(_) | Value::Linear(_)) => Some(value),
        _ => None,
    }
}
