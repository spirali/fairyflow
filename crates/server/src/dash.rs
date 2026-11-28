//! Dash patterns in the properties panel (feature 027): the presets, which of them a stroke
//! has, and a pattern as it is shown and typed.

use crate::panel::number;
use crate::protocol::{DashPreset, RowValue};
use fairyflow_core::{Coord, LineCap};

/// The presets, in the order the panel offers them.
const PRESETS: [&str; 4] = ["solid", "dashed", "dotted", "dash-dot"];
/// What the picker shows for a pattern no preset gives.
const CUSTOM: &str = "custom";

/// A preset's lengths for a stroke `width` pixels wide, rounded as they are stored.
pub(crate) fn preset_lengths(name: &str, width: f64) -> Option<Vec<Coord>> {
    let widths: &[f64] = match name {
        "solid" => &[],
        "dashed" => &[4.0, 2.0],
        "dotted" => &[0.0, 2.0],
        "dash-dot" => &[4.0, 2.0, 0.0, 2.0],
        _ => return None,
    };
    widths
        .iter()
        .map(|w| Coord::from_f64(w * width).ok())
        .collect()
}

/// The line ends a preset needs: its zero-length dashes only show as dots with round ends.
pub(crate) fn preset_cap(name: &str) -> Option<LineCap> {
    matches!(name, "dotted" | "dash-dot").then_some(LineCap::Round)
}

/// The preset that gives exactly this pattern at this width, or `custom`.
fn matching_preset(lengths: &[Coord], width: f64, cap: LineCap) -> &'static str {
    if lengths.iter().all(|length| *length == Coord::ZERO) {
        return "solid";
    }
    PRESETS
        .into_iter()
        .find(|name| {
            preset_lengths(name, width).is_some_and(|l| l == lengths)
                && preset_cap(name).is_none_or(|needed| needed == cap)
        })
        .unwrap_or(CUSTOM)
}

/// A pattern as the panel shows it: its lengths, separated by spaces.
pub(crate) fn text(lengths: &[Coord]) -> String {
    lengths
        .iter()
        .map(|length| number(length.to_f64()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// A typed pattern: lengths separated by spaces or commas, none for solid. `None` for anything
/// else, negative lengths included.
pub(crate) fn parse(typed: &str) -> Option<Vec<f64>> {
    typed
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|part| !part.is_empty())
        .map(|part| {
            let length = part.parse::<f64>().ok()?;
            (length.is_finite() && length >= 0.0).then_some(length)
        })
        .collect()
}

/// The value of the dash row for a stored pattern.
pub(crate) fn row_value(lengths: &[Coord], width: f64, cap: LineCap) -> RowValue {
    RowValue::Dash {
        text: text(lengths),
        preset: matching_preset(lengths, width, cap).to_string(),
        presets: PRESETS
            .into_iter()
            .map(|name| DashPreset {
                name: name.to_string(),
                text: preset_lengths(name, width).map_or_else(String::new, |l| text(&l)),
            })
            .collect(),
    }
}

/// The dash row of several elements with one pattern, which may be different presets at their
/// widths. `None` when the patterns differ.
pub(crate) fn shared_value<'a>(
    first: &RowValue,
    others: impl Iterator<Item = &'a RowValue>,
) -> Option<RowValue> {
    let mut shared = first.clone();
    let RowValue::Dash { text, preset, .. } = &mut shared else {
        return None;
    };
    for other in others {
        match other {
            RowValue::Dash {
                text: theirs,
                preset: name,
                ..
            } if theirs == text => {
                if name != preset {
                    *preset = CUSTOM.to_string();
                }
            }
            _ => return None,
        }
    }
    Some(shared)
}
