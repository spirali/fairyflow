//! The panel rows for a stroke's dashes and line ends (feature 027).

use super::*;

/// The rows of a saved stroke's dashes and line ends (feature 027); none without one.
pub(super) fn dash_rows(ctx: &Ctx<'_>, element: &Element) -> Vec<PropertyRow> {
    let Some(stroke) = element.kind().stroke() else {
        return Vec::new();
    };
    // The width now, which may be animated or bound.
    let width = ctx
        .input
        .resolved
        .get(element.id())
        .and_then(|resolved| resolved.kind.stroke())
        .map_or(stroke.width, |s| s.width)
        .to_f64();
    let pattern = value_at(
        ctx.scene(),
        element,
        Property::Dash,
        ctx.at(),
        &ctx.input.settings.constants,
    );
    let dash = row(
        "dash",
        "dash",
        "appearance",
        crate::dash::row_value(
            pattern.as_dash().unwrap_or_default(),
            width,
            stroke.line_cap,
        ),
    );
    let offset = ctx
        .input
        .resolved
        .get(element.id())
        .filter(|_| element.expr(PropKey::DashOffset).is_some())
        .and_then(|resolved| resolved.kind.stroke())
        .map_or_else(
            || ctx.number(element, Property::DashOffset),
            |s| s.dash_offset,
        );
    let cap = row(
        "line_cap",
        "Ends",
        "appearance",
        RowValue::Choice {
            value: stroke.line_cap.name().to_string(),
            options: fairyflow_core::LineCap::ALL
                .iter()
                .map(|cap| cap.name().to_string())
                .collect(),
        },
    );
    vec![
        animated(dash, ctx.state(element, &[Property::Dash])),
        animated(
            number_row("dash_offset", "offset", "appearance", offset),
            ctx.state(element, &[Property::DashOffset]),
        ),
        cap,
    ]
}
