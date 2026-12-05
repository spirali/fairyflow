//! The console commands of the style actions (feature 028, contracts/console-api.md): the Style
//! picker and resets of elements, and the edits of the Styles view.

use super::fill::FillNow;
use super::*;
use fairyflow_core::Fill;
use fairyflow_core::style::{ConstantKind, builtin_style_for, constant_kind};

/// The console expression for a style: `project.styles.name`, or with brackets for a name the
/// collection uses itself.
fn path(name: &str) -> String {
    if matches!(name, "new" | "from_element") || name.starts_with('_') {
        format!("project.styles[{}]", literal(name))
    } else {
        format!("project.styles.{name}")
    }
}

/// `el.inherit(…)`: one member, or all of them.
pub(super) fn inherit(ids: &[ElementId], member: Option<&str>) -> Result<String, String> {
    let member = match member {
        Some(member) => literal(property(member)?),
        None => String::new(),
    };
    Ok(format!("{}.inherit({member})", echo::target(ids)))
}

fn property(member: &str) -> Result<&'static str, String> {
    fairyflow_core::style::property_name(member)
        .ok_or_else(|| format!("{member}: not a style property"))
}

fn one<'a>(
    context: &'a CommandContext<'_>,
    ids: &[ElementId],
) -> Result<&'a fairyflow_core::Element, String> {
    match ids {
        [id] => find(context, id),
        _ => Err("style: one element at a time".to_string()),
    }
}

/// "New style from selection".
pub(super) fn new_from_element(
    context: &CommandContext<'_>,
    ids: &[ElementId],
    name: &str,
) -> Result<String, String> {
    let element = one(context, ids)?;
    Ok(format!(
        "project.styles.from_element({}, {})",
        element.id(),
        literal(name.trim())
    ))
}

/// "Update style from selection".
pub(super) fn update_from_element(
    context: &CommandContext<'_>,
    ids: &[ElementId],
) -> Result<String, String> {
    let element = one(context, ids)?;
    let name = element
        .style()
        .or_else(|| builtin_style_for(element.kind()))
        .ok_or_else(|| format!("{} has no style", element.id()))?;
    Ok(format!("{}.update_from({})", path(name), element.id()))
}

/// A typed value of a style's property as the console takes it.
fn value_literal(member: &str, value: &EditValue) -> Result<String, String> {
    let kind = constant_kind(member);
    match (kind, value) {
        (Some(ConstantKind::Color), EditValue::Text(text)) if !text.trim().is_empty() => {
            Ok(literal(text.trim()))
        }
        (Some(ConstantKind::Color), EditValue::Null(_)) if member == "fill" => {
            Ok("None".to_string())
        }
        (Some(ConstantKind::Color), _) => Err(wrong(member, "a color")),
        // A number, or the name of a number constant.
        (Some(ConstantKind::Number), EditValue::Number(v)) if v.is_finite() => Ok(number(*v)),
        (Some(ConstantKind::Number), EditValue::Text(text)) if !text.trim().is_empty() => {
            let text = text.trim();
            Ok(match text.parse::<f64>() {
                Ok(v) if v.is_finite() => number(v),
                _ => literal(text),
            })
        }
        (Some(ConstantKind::Number), _) => Err(wrong(member, "a number or a number constant")),
        // Lengths, or the name of a dash constant.
        (Some(ConstantKind::Dash), EditValue::Text(text)) => {
            let text = text.trim();
            if let Some(lengths) = crate::dash::parse(text) {
                Ok(dash_literal(&lengths))
            } else if fairyflow_core::ids::is_valid_element_name(text) {
                Ok(literal(text))
            } else {
                Err(wrong(
                    member,
                    "lengths of 0 or more, such as 12 6, or a dash constant",
                ))
            }
        }
        (Some(ConstantKind::Dash), EditValue::Null(_)) => Ok(dash_literal(&[])),
        (Some(ConstantKind::Dash), _) => Err(wrong(member, "lengths or a dash constant")),
        (None, EditValue::Bool(on)) if member == "italic" => {
            Ok(if *on { "True" } else { "False" }.to_string())
        }
        (None, EditValue::Number(v)) if member == "weight" && v.is_finite() => Ok(number(*v)),
        (None, EditValue::Text(text)) if member == "weight" => {
            let text = text.trim();
            Ok(match text.parse::<f64>() {
                Ok(v) if v.is_finite() => number(v),
                _ => literal(text),
            })
        }
        (None, EditValue::Text(text))
            if !matches!(member, "italic" | "weight") && !text.trim().is_empty() =>
        {
            Ok(literal(text.trim()))
        }
        (None, _) => Err(wrong(member, "a value")),
    }
}

/// The color a style's fill gets when it is switched on: the one it would inherit, else the
/// `shape` style's.
fn fill_color(settings: &Settings, name: &str) -> String {
    let fill_of = |style: &str| {
        let fill = settings.style(style)?.props.fill.as_ref()?.color()?;
        Some(color_ref_text(fill))
    };
    fairyflow_core::style::chain(settings, name)
        .0
        .iter()
        .skip(1)
        .find_map(|link| fill_of(link))
        .or_else(|| fill_of("shape"))
        .unwrap_or_else(|| color_text(fairyflow_core::style::BUILTIN_FILL))
}

/// The fill the style `name` gives: its own, else the nearest base's, else the `shape` style's.
fn style_fill(settings: &Settings, name: &str) -> Option<Fill> {
    let fill_of = |style: &str| settings.style(style)?.props.fill.clone();
    fairyflow_core::style::chain(settings, name)
        .0
        .iter()
        .find_map(|link| fill_of(link))
        .or_else(|| fill_of("shape"))
}

/// The console command for a change of the style `name` in the Styles view.
pub fn style_command(settings: &Settings, name: &str, change: &Change) -> Result<String, String> {
    if settings.style(name).is_none() {
        return Err(OpError::UnknownStyle(name.to_string()).to_string());
    }
    let style = path(name);
    match change {
        Change::Set { member, value } if member == "base" => {
            let base = match value {
                EditValue::Text(text) if !text.trim().is_empty() => literal(text.trim()),
                EditValue::Text(_) | EditValue::Null(_) => "None".to_string(),
                _ => return Err(wrong(member, "a style")),
            };
            Ok(format!("{style}.base = {base}"))
        }
        // The mode picker and gradient edits (feature 033), handled as an element's are.
        Change::Set { member, value }
            if member == "fill"
                && matches!(value, EditValue::Gradient { .. } | EditValue::Mode { .. }) =>
        {
            let default = || {
                fairyflow_core::ColorRef::parse(&fill_color(settings, name)).unwrap_or(
                    fairyflow_core::ColorRef::Literal(fairyflow_core::style::BUILTIN_FILL),
                )
            };
            let now = match style_fill(settings, name) {
                Some(Fill::Color(color)) => FillNow::Solid(color),
                Some(Fill::Linear(gradient)) => FillNow::Gradient(gradient),
                Some(Fill::None) | None => FillNow::None,
            };
            Ok(
                match super::fill::fill_value(value, now, settings, default)? {
                    // A style's fill is switched off with `"none"`.
                    Some(text) if text == "None" => format!("{style}.fill = {}", literal("none")),
                    Some(text) => format!("{style}.fill = {text}"),
                    None => String::new(),
                },
            )
        }
        Change::Set { member, value } => {
            let member = property(member)?;
            Ok(format!(
                "{style}.{member} = {}",
                value_literal(member, value)?
            ))
        }
        Change::Switch { member, on } if member == "fill" => {
            let value = if *on {
                literal(&fill_color(settings, name))
            } else {
                literal("none")
            };
            Ok(format!("{style}.fill = {value}"))
        }
        Change::Inherit {
            member: Some(member),
        } => Ok(format!("del {style}.{}", property(member)?)),
        Change::RenameStyle { name: new } => Ok(format!("{style}.rename({})", literal(new.trim()))),
        Change::DeleteStyle => Ok(format!("del {style}")),
        _ => Err("this change does not apply to a style".to_string()),
    }
}
