//! The fill row's edits (feature 033), shared by elements and the Styles view: a whole edited
//! gradient, and the mode picker (none · solid · gradient).

use crate::echo;
use crate::panel::color_ref_text;
use crate::protocol::{EditValue, GradientEdit};
use crate::python::literal;
use fairyflow_core::{Color, ColorRef, Gradient, GradientStop, Ratio, Settings};

/// What a fill is now, as the mode picker sees it.
pub(crate) enum FillNow {
    None,
    Solid(ColorRef),
    Gradient(Gradient),
}

/// The gradient an edit describes, checked as the document checks it.
pub(crate) fn gradient_of(edit: &GradientEdit) -> Result<Gradient, String> {
    let ratio = |value: f64, what: &str| {
        Ratio::from_f64(value).map_err(|_| format!("fill: {what} must be a finite number"))
    };
    let mut stops = Vec::with_capacity(edit.stops.len());
    for (index, (position, color)) in edit.stops.iter().enumerate() {
        let color = ColorRef::parse(color.trim()).map_err(|_| {
            format!(
                "fill: stop {} color: not a color or constant: {}",
                index + 1,
                literal(color)
            )
        })?;
        stops.push(GradientStop {
            pos: ratio(*position, "a stop position")?,
            color,
        });
    }
    let gradient = Gradient {
        angle: ratio(edit.angle, "the angle")?,
        stops,
    };
    gradient.validate().map_err(|e| e.to_string())?;
    Ok(gradient)
}

/// The value text of a fill edit, as the console takes it, or `None` when the edit changes
/// nothing (a mode that is already the fill's). `default` is the color a fill that has none
/// starts from.
pub(crate) fn fill_value(
    value: &EditValue,
    now: FillNow,
    settings: &Settings,
    default: impl FnOnce() -> ColorRef,
) -> Result<Option<String>, String> {
    match value {
        EditValue::Gradient { gradient } => Ok(Some(echo::gradient(&gradient_of(gradient)?))),
        EditValue::Mode { mode } => match (mode.as_str(), now) {
            ("none", FillNow::None)
            | ("solid", FillNow::Solid(_))
            | ("gradient", FillNow::Gradient(_)) => Ok(None),
            ("none", _) => Ok(Some("None".to_string())),
            ("solid", FillNow::Gradient(gradient)) => {
                Ok(Some(literal(&color_ref_text(&gradient.stops[0].color))))
            }
            ("solid", FillNow::None) => Ok(Some(literal(&color_ref_text(&default())))),
            ("gradient", FillNow::Solid(color)) => {
                Ok(Some(echo::gradient(&starting_gradient(color, settings))))
            }
            ("gradient", FillNow::None) => Ok(Some(echo::gradient(&starting_gradient(
                default(),
                settings,
            )))),
            (other, _) => Err(format!("fill: {other} is not none, solid or gradient")),
        },
        _ => Err("fill: expected a color".to_string()),
    }
}

/// A two-color gradient from `color` to halfway to white, at 0° (FR-007).
fn starting_gradient(color: ColorRef, settings: &Settings) -> Gradient {
    let white = Color::from_rgba8(255, 255, 255, 255);
    let light = settings.resolve(&color).mix(white, 0.5);
    Gradient {
        angle: Ratio::ZERO,
        stops: vec![
            GradientStop {
                pos: Ratio::ZERO,
                color,
            },
            GradientStop {
                pos: Ratio::ONE,
                color: ColorRef::Literal(light),
            },
        ],
    }
}
