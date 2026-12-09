//! Properties-panel changes as console commands (research R-01, contracts/ws-protocol.md).
//!
//! A change is built from typed values into console text, which the session runs exactly as
//! if it had been typed: the console checks it, applies the record-mode rules, and its text is
//! the echo. Member names come from a fixed list, so a panel request can only name things the
//! console offers; only a typed expression is passed through, quoted as text.

use crate::echo;
use crate::protocol::{Change, EditValue};
use crate::python::literal;
use fairyflow_core::model::ElementKind;
use fairyflow_core::track::Property;
use fairyflow_core::{
    Direction, ElementId, HeadStyle, LineCap, OpError, PropKey, ResolvedScene, Scene, Settings,
    StyleProps,
};

pub(crate) mod fill;
mod style_commands;
pub use style_commands::style_command;

/// What a command is built from: the scene as it is and how it is shown.
pub struct CommandContext<'a> {
    pub scene: &'a Scene,
    pub resolved: &'a ResolvedScene,
    pub settings: &'a Settings,
    /// The slide's size, the box of top-level elements.
    pub resolution: (f64, f64),
    /// The playhead: the segment's position in the scene and the milliseconds into it.
    pub playhead: (usize, f64),
}

/// Whether the panel can key a member: a row, or one part of the stroke row.
pub(crate) fn keyable_member(member: &str) -> bool {
    key_properties(member).is_some() && member != "end"
}

/// Whether a panel row (not one part of a row) can be keyed.
pub(crate) fn keyable_row(member: &str) -> bool {
    keyable_member(member) && !matches!(member, "stroke_color" | "stroke_width")
}

/// The tracks a panel member keys, as the console keys them together. Rows that hold two
/// members name them here; the rest is the member table's.
pub(crate) fn key_properties(member: &str) -> Option<Vec<Property>> {
    let pair = |a: &str, b: &str| {
        Some(vec![
            fairyflow_core::member::by_name(a)?.property?,
            fairyflow_core::member::by_name(b)?.property?,
        ])
    };
    match member {
        "scale" => pair("scale_x", "scale_y"),
        "clip" => Some(
            ["clip_left", "clip_top", "clip_right", "clip_bottom"]
                .into_iter()
                .filter_map(|name| fairyflow_core::member::by_name(name)?.property)
                .collect(),
        ),
        "stroke" => pair("stroke_color", "stroke_width"),
        "align" => pair("align_x", "align_y"),
        "end" => pair("end_x", "end_y"),
        _ => Some(vec![fairyflow_core::member::by_name(member)?.property?]),
    }
}

/// The group holding `id`, if it is not at the top level.
pub fn parent_of<'a>(scene: &'a Scene, id: &ElementId) -> Option<&'a fairyflow_core::Element> {
    scene.locate(id).and_then(|(parent, _)| parent)
}

/// The box a child's relative sizes and alignment measure: the parent's size without its
/// padding, or the slide at the top level.
pub fn parent_content_size(
    scene: &Scene,
    resolved: &ResolvedScene,
    resolution: (f64, f64),
    id: &ElementId,
) -> (f64, f64) {
    let Some(parent) = parent_of(scene, id) else {
        return resolution;
    };
    let Some(bounds) = resolved.get(parent.id()).map(|p| p.local_bounds) else {
        return resolution;
    };
    let padding = match parent.kind() {
        ElementKind::Group(group) => group.padding().to_f64(),
        _ => 0.0,
    };
    (
        (bounds.w - 2.0 * padding).max(0.0),
        (bounds.h - 2.0 * padding).max(0.0),
    )
}

/// A number as the console writes it: up to four decimals, no trailing zeros, no `-0`.
pub fn number(value: f64) -> String {
    fairyflow_core::number::decimal(value, 4)
}

fn pair(a: f64, b: f64) -> String {
    format!("({}, {})", number(a), number(b))
}

/// A JSON value as Python source: what a parameter row sends, as the console takes it.
fn python_value(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => "None".to_string(),
        serde_json::Value::Bool(true) => "True".to_string(),
        serde_json::Value::Bool(false) => "False".to_string(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::String(s) => literal(s),
        serde_json::Value::Array(items) => format!(
            "[{}]",
            items
                .iter()
                .map(python_value)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        serde_json::Value::Object(_) => "None".to_string(),
    }
}

/// Number members only the panel names; the rest come from the member table.
const PANEL_NUMBERS: &[&str] = &["corner_radius", "x2", "y2", "size", "start_gap", "end_gap"];
fn is_number(member: &str) -> bool {
    PANEL_NUMBERS.contains(&member)
        || fairyflow_core::member::by_name(member)
            .is_some_and(|m| m.ty == fairyflow_core::member::MemberType::Number)
}
fn is_length(member: &str) -> bool {
    fairyflow_core::member::by_name(member)
        .is_some_and(|m| m.ty == fairyflow_core::member::MemberType::Length)
}
const TEXTS: &[&str] = &["font", "theme", "language", "path"];
/// The member name as the core's errors carry it.
fn static_member(member: &str) -> &'static str {
    fairyflow_core::edit::member_name(member).unwrap_or("value")
}

fn wrong(member: &str, what: &str) -> String {
    format!("{member}: expected {what}")
}

fn value_number(member: &str, value: &EditValue) -> Result<f64, String> {
    match value {
        EditValue::Number(v) if v.is_finite() => Ok(*v),
        EditValue::Text(text) => text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| wrong(member, "a number")),
        _ => Err(wrong(member, "a number")),
    }
}

fn value_pair(member: &str, value: &EditValue) -> Result<(f64, f64), String> {
    match value {
        EditValue::Pair([a, b]) if a.is_finite() && b.is_finite() => Ok((*a, *b)),
        _ => Err(wrong(member, "two numbers")),
    }
}

/// `rel(0.5)` or `rel(1, -40)` as typed, normalized; `None` if the text is not one.
fn parse_rel(text: &str) -> Option<(f64, f64)> {
    let inner = text.trim().strip_prefix("rel(")?.strip_suffix(')')?;
    let mut parts = inner.split(',').map(str::trim);
    let fraction = parts.next()?.parse::<f64>().ok()?;
    let offset = match parts.next() {
        Some(part) => part.parse::<f64>().ok()?,
        None => 0.0,
    };
    if parts.next().is_some() || !fraction.is_finite() || !offset.is_finite() {
        return None;
    }
    Some((fraction, offset))
}

fn rel_text(fraction: f64, offset: f64) -> String {
    // `rel` takes the fraction only; an offset is added to it (feature 017).
    if offset == 0.0 {
        format!("rel({})", number(fraction))
    } else if offset < 0.0 {
        format!("rel({}) - {}", number(fraction), number(-offset))
    } else {
        format!("rel({}) + {}", number(fraction), number(offset))
    }
}

/// A length as typed: pixels, `fill`, `rel(…)`, or nothing (automatic, for images and groups).
fn length_literal(member: &str, value: &EditValue) -> Result<String, String> {
    match value {
        EditValue::Number(v) if v.is_finite() => Ok(number(*v)),
        EditValue::Null(_) => Ok("None".to_string()),
        EditValue::Text(text) => {
            let text = text.trim();
            if text.is_empty() {
                return Ok("None".to_string());
            }
            if text == "fill" {
                return Ok(literal("fill"));
            }
            if let Some((fraction, offset)) = parse_rel(text) {
                return Ok(rel_text(fraction, offset));
            }
            text.parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .map(number)
                .ok_or_else(|| wrong(member, "a number, fill or rel(…)"))
        }
        _ => Err(wrong(member, "a number, fill or rel(…)")),
    }
}

fn find<'a>(
    context: &'a CommandContext<'_>,
    id: &ElementId,
) -> Result<&'a fairyflow_core::Element, String> {
    context
        .scene
        .element(id)
        .ok_or_else(|| format!("no element with ID {id}"))
}

/// What an element's style gives it, leaving out what is set on the element itself.
fn style_look(context: &CommandContext<'_>, element: &fairyflow_core::Element) -> StyleProps {
    fairyflow_core::style::resolved_props(
        context.settings,
        element.style(),
        &StyleProps::default(),
        element.kind(),
    )
}

/// An element's fill at the playhead, as the mode picker sees it.
fn fill_now(context: &CommandContext<'_>, element: &fairyflow_core::Element) -> fill::FillNow {
    if element.kind().fill().is_none() && element.track(Property::Fill).is_none() {
        return fill::FillNow::None;
    }
    match fairyflow_core::timeline::value_at(
        context.scene,
        element,
        Property::Fill,
        context.playhead,
        &context.settings.constants,
    ) {
        fairyflow_core::Value::Linear(gradient) => fill::FillNow::Gradient((*gradient).clone()),
        fairyflow_core::Value::Color(color) => fill::FillNow::Solid(color),
        _ => fill::FillNow::None,
    }
}

/// The color a fill switched on from the panel starts from: its style's, else the color of
/// shapes, else the style's stroke color, else the theme's foreground.
fn default_fill(
    context: &CommandContext<'_>,
    element: &fairyflow_core::Element,
) -> fairyflow_core::ColorRef {
    let look = style_look(context, element);
    look.fill
        .as_ref()
        .and_then(|f| match f {
            fairyflow_core::Fill::Linear(g) => Some(g.stops[0].color.clone()),
            other => other.color().cloned(),
        })
        .or_else(|| {
            let shape = context.settings.style("shape")?;
            shape.props.fill.as_ref()?.color().cloned()
        })
        .or_else(|| look.stroke_color.clone())
        .unwrap_or_else(|| {
            fairyflow_core::model::theme_foreground(fairyflow_core::model::BUILTIN_THEME).into()
        })
}

/// The color and width a stroke switched on from the panel gets: its style's, with the line
/// width where the style draws none.
fn default_stroke(
    context: &CommandContext<'_>,
    element: &fairyflow_core::Element,
) -> (String, f64) {
    let look = style_look(context, element);
    let color = look
        .stroke_color
        .as_ref()
        .map(color_ref_text)
        .unwrap_or_default();
    let width = look
        .stroke_width
        .and_then(|width| width.literal())
        .filter(|width| *width > fairyflow_core::Coord::ZERO)
        .unwrap_or_else(|| fairyflow_core::style::line_width(context.settings));
    (color, width.to_f64())
}

/// A pattern as a Python list.
fn dash_literal(lengths: &[f64]) -> String {
    let lengths: Vec<String> = lengths.iter().map(|l| number(*l)).collect();
    format!("[{}]", lengths.join(", "))
}

/// `el.dash = […]` from a typed pattern or a preset. A preset's lengths follow each element's own
/// stroke width, so elements of different widths get a statement each, in one command.
fn dash_command(
    context: &CommandContext<'_>,
    ids: &[ElementId],
    value: &EditValue,
) -> Result<String, String> {
    let preset = match value {
        EditValue::Text(typed) => {
            let lengths = crate::dash::parse(typed)
                .ok_or_else(|| wrong("dash", "lengths of 0 or more, such as 12 6"))?;
            return Ok(format!(
                "{}.dash = {}",
                echo::target(ids),
                dash_literal(&lengths)
            ));
        }
        EditValue::Preset { preset } => preset.as_str(),
        // A cleared field.
        EditValue::Null(_) => "solid",
        _ => return Err(wrong("dash", "a preset or lengths")),
    };
    let mut lengths = Vec::new();
    for id in ids {
        let stroke = find(context, id)?.kind().stroke();
        // The width now, which may be animated or bound.
        let width = context
            .resolved
            .get(id)
            .and_then(|resolved| resolved.kind.stroke())
            .map(|s| s.width)
            .or_else(|| stroke.map(|s| s.width))
            .ok_or_else(|| format!("dash: {id} has no stroke"))?;
        let preset_lengths = crate::dash::preset_lengths(preset, width.to_f64())
            .ok_or_else(|| wrong("dash", "a preset or lengths"))?;
        lengths.push(dash_literal(
            &preset_lengths
                .iter()
                .map(|l| l.to_f64())
                .collect::<Vec<_>>(),
        ));
    }
    let statements = |who: String, lengths: &str| {
        let mut command = format!("{who}.dash = {lengths}");
        if let Some(cap) = crate::dash::preset_cap(preset) {
            command.push_str(&format!("; {who}.line_cap = {}", literal(cap.name())));
        }
        command
    };
    Ok(match lengths.split_first() {
        Some((first, rest)) if rest.iter().all(|l| l == first) => {
            statements(echo::target(ids), first)
        }
        _ => ids
            .iter()
            .zip(&lengths)
            .map(|(id, lengths)| statements(id.to_string(), lengths))
            .collect::<Vec<_>>()
            .join("; "),
    })
}

/// `el.stroke = (color, width)`, switching the stroke on.
fn stroke_command(context: &CommandContext<'_>, ids: &[ElementId]) -> Result<String, String> {
    let [id] = ids else {
        return Err("stroke: one element at a time".to_string());
    };
    let element = find(context, id)?;
    let (color, width) = default_stroke(context, element);
    Ok(format!(
        "{id}.stroke = ({}, {})",
        literal(&color),
        number(width)
    ))
}

fn head_of(
    element: &fairyflow_core::Element,
    member: &str,
) -> Option<fairyflow_core::path_end::Head> {
    match element.kind() {
        ElementKind::Path(arrow) => Some(if member.starts_with("start") {
            arrow.start_head()
        } else {
            arrow.end_head()
        }),
        _ => None,
    }
}

/// The size of an element now, in its own pixels, and of the box its relative sizes measure.
fn sizes(context: &CommandContext<'_>, id: &ElementId) -> Option<((f64, f64), (f64, f64))> {
    let resolved = context.resolved.get(id)?;
    let own = (resolved.local_bounds.w, resolved.local_bounds.h);
    let parent = parent_content_size(context.scene, context.resolved, context.resolution, id);
    Some((own, parent))
}

/// A color as the panel shows and types it: `#rrggbb`, or `#rrggbbaa` when not opaque.
pub fn color_text(color: fairyflow_core::Color) -> String {
    let text = color.to_string();
    match text.strip_suffix("ff") {
        Some(opaque) if text.len() == 9 => opaque.to_string(),
        _ => text,
    }
}

/// A stored color as the panel shows and types it: a project color's name, or as `color_text`.
pub fn color_ref_text(color: &fairyflow_core::ColorRef) -> String {
    match color {
        fairyflow_core::ColorRef::Literal(color) => color_text(*color),
        fairyflow_core::ColorRef::Named(name) => name.clone(),
    }
}

fn set_command(
    context: &CommandContext<'_>,
    ids: &[ElementId],
    member: &str,
    value: &EditValue,
) -> Result<String, String> {
    let who = echo::target(ids);
    // Opacity also takes a percentage, such as `50%` (feature 019).
    let percent = match (member, value) {
        ("opacity", EditValue::Text(text)) => text
            .trim()
            .strip_suffix('%')
            .and_then(|n| n.trim().parse::<f64>().ok())
            .filter(|n| n.is_finite())
            .map(|n| EditValue::Number(n / 100.0)),
        _ => None,
    };
    let value = percent.as_ref().unwrap_or(value);
    if matches!(member, "w" | "h")
        && (matches!(value, EditValue::Null(_))
            || matches!(value, EditValue::Text(t) if t.trim().is_empty()))
    {
        // Only some kinds can have an automatic size (feature 022, FR-001).
        let spec = fairyflow_core::member::by_name(member).expect("w and h are members");
        for id in ids {
            let kind = find(context, id)?.kind();
            if spec.kinds.contains(kind) && !spec.automatic.contains(kind) {
                return Err(OpError::automatic_size(spec.name, kind.name()).to_string());
            }
        }
    }
    let literal = match member {
        // Text and code always have a whole style (feature 015, FR-004).
        "size" | "font" | "theme" | "color" | "weight"
            if matches!(value, EditValue::Null(_))
                || matches!(value, EditValue::Text(t) if t.trim().is_empty()) =>
        {
            return Err(OpError::missing_value(static_member(member)).to_string());
        }
        "weight" => match value {
            EditValue::Text(t) if t.trim() == "normal" || t.trim() == "bold" => literal(t.trim()),
            _ => {
                let weight = value_number(member, value)?;
                fairyflow_core::check_weight(weight).map_err(|e| e.to_string())?;
                number(weight)
            }
        },
        "color" => match value {
            EditValue::Text(text) => literal(text.trim()),
            _ => return Err(wrong(member, "a color")),
        },
        "fill" => match value {
            EditValue::Text(text) if !text.trim().is_empty() => literal(text.trim()),
            EditValue::Null(_) => "None".to_string(),
            EditValue::Gradient { .. } | EditValue::Mode { .. } => {
                let first = ids.first().ok_or("nothing is selected")?;
                let element = find(context, first)?;
                let now = fill_now(context, element);
                let default = || default_fill(context, element);
                match fill::fill_value(value, now, context.settings, default)? {
                    Some(text) => text,
                    // The mode it already has: nothing to do.
                    None => return Ok(String::new()),
                }
            }
            _ => return Err(wrong(member, "a color")),
        },
        // The style picker; choosing nothing returns to the built-in style.
        "style" => match value {
            EditValue::Text(text) if !text.trim().is_empty() => literal(text.trim()),
            EditValue::Null(_) => "None".to_string(),
            _ => return Err(wrong(member, "a style")),
        },
        "stroke_color" => match value {
            EditValue::Text(text) if !text.trim().is_empty() => literal(text.trim()),
            _ => return Err(wrong(member, "a color")),
        },
        "stroke_width" => number(value_number(member, value)?),
        "dash" => return dash_command(context, ids, value),
        "line_cap" => match value {
            EditValue::Text(text) if LineCap::parse(text).is_some() => literal(text),
            _ => return Err(wrong(member, "flat, round or square")),
        },
        m if is_number(m) => number(value_number(m, value)?),
        m if is_length(m) => length_literal(m, value)?,
        "scale" => match value {
            EditValue::Pair(_) => {
                let (a, b) = value_pair(member, value)?;
                pair(a, b)
            }
            _ => number(value_number(member, value)?),
        },
        "fade_in" | "fade_out" => match value {
            EditValue::Null(_) => "None".to_string(),
            _ => number(value_number(member, value)?),
        },
        // A segment number from 1, or `None` for the start or end of the scene.
        "born" | "dies" => match value {
            EditValue::Null(_) => "None".to_string(),
            _ => {
                let segment = value_number(member, value)?;
                if segment < 1.0 || segment.fract() != 0.0 {
                    return Err(wrong(member, "a segment number from 1"));
                }
                number(segment)
            }
        },
        "origin" | "pivot" | "align" | "align_self" | "focus" => match value {
            EditValue::Null(_) if matches!(member, "pivot" | "focus") => "None".to_string(),
            EditValue::Text(text) if member == "focus" && text.trim().is_empty() => {
                "None".to_string()
            }
            _ => {
                let (a, b) = value_pair(member, value)?;
                pair(a, b)
            }
        },
        m if TEXTS.contains(&m) => match value {
            EditValue::Text(text) if !text.trim().is_empty() => literal(text.trim()),
            _ => return Err(wrong(m, "a name")),
        },
        "closed" | "reserve" | "italic" | "stretch" | "rich" | "zoom_clip" => match value {
            EditValue::Bool(true) => "True".to_string(),
            EditValue::Bool(false) => "False".to_string(),
            _ => return Err(wrong(member, "on or off")),
        },
        "direction" => match value {
            EditValue::Text(text) if text == "row" || text == "column" => literal(text),
            EditValue::Text(text) if text == "none" => "None".to_string(),
            EditValue::Null(_) => "None".to_string(),
            _ => return Err(wrong(member, "row, column or none")),
        },
        "start_head" | "end_head" => {
            let EditValue::Text(style) = value else {
                return Err(wrong(member, "a head style"));
            };
            HeadStyle::parse(static_member(member), style).map_err(|e| e.to_string())?;
            let [id] = ids else {
                return Err(format!("{member}: one element at a time"));
            };
            let size = head_of(find(context, id)?, member)
                .map(|h| h.size.to_f64())
                .unwrap_or(fairyflow_core::path_end::DEFAULT_HEAD_SIZE.to_f64());
            format!("({}, {})", literal(style), number(size))
        }
        "start_head_size" | "end_head_size" => {
            let side = &member[..member.len() - "_size".len()];
            let [id] = ids else {
                return Err(format!("{member}: one element at a time"));
            };
            let style = head_of(find(context, id)?, side)
                .map(|h| h.style.name())
                .unwrap_or("triangle");
            let size = value_number(member, value)?;
            return Ok(format!(
                "{who}.{side} = ({}, {})",
                literal(style),
                number(size)
            ));
        }
        _ => return Err(format!("{member} cannot be set from the panel")),
    };
    Ok(format!("{who}.{member} = {literal}"))
}

fn switch_command(
    context: &CommandContext<'_>,
    ids: &[ElementId],
    member: &str,
    on: bool,
) -> Result<String, String> {
    let who = echo::target(ids);
    if !on {
        // A keyed stroke or fill goes off with its keys: the console refuses to switch it
        // off otherwise.
        let keyed: &[(&str, Property)] = match member {
            "stroke" => &[
                ("stroke_color", Property::StrokeColor),
                ("stroke_width", Property::StrokeWidth),
            ],
            "fill" => &[("fill", Property::Fill)],
            _ => &[],
        };
        let mut clears = Vec::new();
        for id in ids {
            let element = find(context, id)?;
            for (name, property) in keyed {
                if element.track(*property).is_some() {
                    clears.push(format!("{id}.clear_key(\"{name}\")"));
                }
            }
        }
        if !clears.is_empty() {
            return Ok(format!("{}; {who}.{member} = None", clears.join("; ")));
        }
        return match member {
            "stroke" | "fill" | "w" | "h" | "pivot" | "color" => {
                Ok(format!("{who}.{member} = None"))
            }
            _ => Err(format!("{member} cannot be switched off")),
        };
    }
    match member {
        "stroke" => stroke_command(context, ids),
        "fill" | "color" => {
            let first = ids.first().ok_or("nothing is selected")?;
            let element = find(context, first)?;
            let look = style_look(context, element);
            let color = if member == "fill" {
                // A style that fills nothing leaves the color of shapes.
                Some(default_fill(context, element))
            } else {
                look.color.clone()
            };
            let color = color.map(|c| color_ref_text(&c)).unwrap_or_default();
            Ok(format!("{who}.{member} = {}", literal(&color)))
        }
        "w" | "h" => {
            let [id] = ids else {
                return Err(format!("{member}: one element at a time"));
            };
            let ((w, h), _) =
                sizes(context, id).ok_or_else(|| format!("no element with ID {id}"))?;
            let size = if member == "w" { w } else { h };
            Ok(format!("{who}.{member} = {}", number(size.max(1.0))))
        }
        "pivot" => {
            let [id] = ids else {
                return Err("pivot: one element at a time".to_string());
            };
            let bounds = context
                .resolved
                .bounds_of(id)
                .ok_or_else(|| format!("no element with ID {id}"))?;
            Ok(format!(
                "{who}.pivot = {}",
                pair(bounds.x + bounds.w / 2.0, bounds.y + bounds.h / 2.0)
            ))
        }
        _ => Err(format!("{member} cannot be switched on")),
    }
}

fn child_align_command(
    context: &CommandContext<'_>,
    ids: &[ElementId],
    choice: Option<&str>,
    x: Option<f64>,
    y: Option<f64>,
    to: Option<&str>,
) -> Result<String, String> {
    let [id] = ids else {
        return Err("align one child at a time".to_string());
    };
    let run = parent_of(context.scene, id).and_then(|parent| match parent.kind() {
        ElementKind::Group(group) => group.direction(),
        _ => None,
    });
    // The size across the run, and whether it is `fill` now (a stretched child; feature 022).
    let across = match run {
        Some(Direction::Column) => Some(("w", PropKey::W)),
        Some(Direction::Row) => Some(("h", PropKey::H)),
        None => None,
    };
    if choice == Some("stretch") {
        let (dim, _) = across.ok_or_else(|| format!("{id} is not in a row or column"))?;
        return Ok(format!("{id}.{dim} = {}", literal("fill")));
    }
    // Leaving stretch keeps the size it had, then aligns.
    let unstretch = match across {
        Some((dim, key))
            if choice.is_some()
                && find(context, id)?
                    .expr(key)
                    .is_some_and(|expr| expr.is_fill()) =>
        {
            let ((w, h), _) =
                sizes(context, id).ok_or_else(|| format!("no element with ID {id}"))?;
            let current = if dim == "w" { w } else { h };
            format!("{id}.{dim} = {}; ", number(current))
        }
        _ => String::new(),
    };
    if choice == Some("group") {
        return Ok(format!("{unstretch}{id}.align_self = None"));
    }
    if let Some(choice) = choice {
        let fraction = match choice {
            "start" => 0.0,
            "center" => 0.5,
            "end" => 1.0,
            _ => return Err(format!("unknown alignment {choice}")),
        };
        let axis = match run {
            Some(Direction::Column) => "x",
            Some(Direction::Row) => "y",
            None => return Err(format!("{id} is not in a row or column")),
        };
        return Ok(format!(
            "{unstretch}{id}.align_to({axis}={})",
            number(fraction)
        ));
    }
    let mut parts = Vec::new();
    if let Some(x) = x.filter(|v| v.is_finite()) {
        parts.push(format!("x={}", number(x)));
    }
    if let Some(y) = y.filter(|v| v.is_finite()) {
        parts.push(format!("y={}", number(y)));
    }
    if parts.is_empty() {
        return Err("nothing to align".to_string());
    }
    if let Some(to) = to {
        if !valid_reference(to) {
            return Err(format!("{to} is not something to align inside"));
        }
        if to == id.to_string() || to.starts_with(&format!("{id}.")) {
            return Err("an element cannot be aligned inside itself".to_string());
        }
        parts.push(format!("to={to}"));
    }
    Ok(format!("{id}.align_to({})", parts.join(", ")))
}

/// Whether `text` names an element or slide: identifiers joined by dots, such as `card.box`.
fn valid_reference(text: &str) -> bool {
    !text.is_empty()
        && text.split('.').all(|part| {
            let mut chars = part.chars();
            chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
                && chars.all(|c| c.is_alphanumeric() || c == '_')
        })
}

fn strip_command(ids: &[ElementId], action: &str, gap: Option<f64>) -> Result<String, String> {
    let who = echo::target(ids);
    match action {
        "left" | "center" | "right" | "top" | "middle" | "bottom" => {
            Ok(format!("{who}.align({})", literal(action)))
        }
        "distribute_h" | "distribute_v" => match gap.filter(|g| g.is_finite()) {
            Some(gap) => Ok(format!("{who}.{action}({})", number(gap))),
            None => Ok(format!("{who}.{action}()")),
        },
        "center_on_slide" => Ok(format!("{who}.center_on_slide()")),
        _ => Err(format!("unknown action {action}")),
    }
}

/// The binding key a member's value is bound under, for the guard in `add_key`.
fn bound_on(element: &fairyflow_core::Element, member: &str) -> bool {
    let keys: &[&str] = match member {
        "x" | "y" => &["x", "y", "pos"],
        other => &[other],
    };
    fairyflow_core::track::PropKey::ALL
        .into_iter()
        .any(|k| keys.contains(&k.name()) && element.expr(k).is_some())
}

fn add_key_command(
    context: &CommandContext<'_>,
    targets: &[ElementId],
    member: &str,
) -> Result<String, String> {
    if !keyable_member(member) {
        return Err(format!("{member} cannot be animated"));
    }
    for id in targets {
        if bound_on(find(context, id)?, member) {
            return Err(format!("{member} is set by an expression: unbind it first"));
        }
    }
    let who = echo::target(targets);
    if member == "stroke" {
        Ok(format!("{who}.key(\"stroke_color\", \"stroke_width\")"))
    } else {
        Ok(format!("{who}.key({})", literal(member)))
    }
}

fn remove_key_command(
    context: &CommandContext<'_>,
    targets: &[ElementId],
    member: &str,
) -> Result<String, String> {
    if !keyable_member(member) {
        return Err(format!("{member} cannot be animated"));
    }
    let properties = key_properties(member).unwrap_or_default();
    let (index, ms) = context.playhead;
    let Some(segment) = context.scene.segments().get(index).map(|s| *s.id()) else {
        return Err(format!("no key of {member} here"));
    };
    // The moment of the key under the playhead, which every target must have.
    let mut moment: Option<u32> = None;
    for id in targets {
        let element = find(context, id)?;
        let here = properties
            .iter()
            .filter_map(|p| element.track(*p))
            .flatten()
            .find(|k| k.seg == segment && (f64::from(k.at) - ms).abs() < 0.5)
            .map(|k| k.at);
        match (here, moment) {
            (None, _) => return Err(format!("no key of {member} here")),
            (Some(at), Some(first)) if at != first => {
                return Err(format!("the keys of {member} are at different moments"));
            }
            (Some(at), _) => moment = Some(at),
        }
    }
    let at = f64::from(moment.unwrap_or(0)) / 1000.0;
    let who = echo::target(targets);
    let call = |name: &str| {
        format!(
            "{who}.clear_key({}, at={}, segment={})",
            literal(name),
            number(at),
            index + 1
        )
    };
    if member == "stroke" {
        Ok(format!(
            "{}; {}",
            call("stroke_color"),
            call("stroke_width")
        ))
    } else {
        Ok(call(member))
    }
}

/// The console command for a change to the slide camera's `zoom` or `focus` (feature 036): the
/// panel's Camera tab, whose target is `scene`.
pub fn slide_command(context: &CommandContext<'_>, change: &Change) -> Result<String, String> {
    let camera_member = |member: &str| -> Result<(), String> {
        match member {
            "zoom" | "focus" => Ok(()),
            _ => Err(format!("scene has no member \"{member}\"")),
        }
    };
    let (w, h) = context.resolved.slide_size;
    let (zoom, focus) = context
        .resolved
        .played_slide_camera
        .map_or((1.0, (w / 2.0, h / 2.0)), |c| (c.zoom, c.focus));
    match change {
        Change::Set { member, value } => {
            camera_member(member)?;
            if member == "zoom" {
                let zoom = value_number(member, value)?;
                if zoom <= 0.0 {
                    return Err("zoom must be greater than 0".to_string());
                }
                return Ok(format!("scene.zoom = {}", number(zoom)));
            }
            if matches!(value, EditValue::Null(_))
                || matches!(value, EditValue::Text(text) if text.trim().is_empty())
            {
                return Ok("scene.focus = None".to_string());
            }
            let (x, y) = value_pair(member, value)?;
            Ok(format!("scene.focus = {}", pair(x, y)))
        }
        Change::Switch { member, on } => {
            camera_member(member)?;
            match (member.as_str(), on) {
                ("focus", false) => Ok("scene.focus = None".to_string()),
                ("focus", true) => Ok(format!("scene.focus = {}", pair(focus.0, focus.1))),
                _ => Err(format!("{member} cannot be switched off")),
            }
        }
        Change::AddKey { member } => {
            camera_member(member)?;
            Ok(if member == "zoom" {
                format!("scene.key(zoom={})", number(zoom))
            } else {
                format!("scene.key(focus={})", pair(focus.0, focus.1))
            })
        }
        Change::Expression { own, text } => {
            camera_member(own)?;
            let text = text.trim();
            if text.is_empty() || text.contains('\n') {
                return Err("type one expression, such as 1 + scene.progress".to_string());
            }
            Ok(format!("scene.bind({}, {})", literal(own), literal(text)))
        }
        Change::RemoveKey { .. } | Change::ClearTrack { .. } | Change::Unbind { .. } => {
            Err("remove camera keys in the timeline".to_string())
        }
        _ => Err("that change does not apply to the slide camera".to_string()),
    }
}

/// The console command for a panel change.
pub fn command(
    context: &CommandContext<'_>,
    targets: &[ElementId],
    change: &Change,
) -> Result<String, String> {
    if targets.is_empty() {
        return Err("nothing is selected".to_string());
    }
    for id in targets {
        find(context, id)?;
    }
    match change {
        Change::Set { member, value } => set_command(context, targets, member, value),
        Change::Switch { member, on } => switch_command(context, targets, member, *on),
        Change::Inherit { member } => style_commands::inherit(targets, member.as_deref()),
        Change::NewStyle { name } => style_commands::new_from_element(context, targets, name),
        Change::UpdateStyle => style_commands::update_from_element(context, targets),
        Change::RenameStyle { .. } | Change::DeleteStyle => {
            Err("choose a style in the Styles view".to_string())
        }
        Change::ClearTrack { member } => {
            if !keyable_member(member) {
                return Err(format!("{member} cannot be animated"));
            }
            let who = echo::target(targets);
            if member == "stroke" {
                Ok(format!(
                    "{who}.clear_key(\"stroke_color\"); {who}.clear_key(\"stroke_width\")"
                ))
            } else {
                Ok(format!("{who}.clear_key({})", literal(member)))
            }
        }
        Change::AddKey { member } => add_key_command(context, targets, member),
        Change::RemoveKey { member } => remove_key_command(context, targets, member),
        Change::HoldKey { member } => {
            if !keyable_member(member) {
                return Err(format!("{member} cannot be animated"));
            }
            let who = echo::target(targets);
            if member == "stroke" {
                Ok(format!(
                    "{who}.key(\"stroke_color\", \"stroke_width\", hold=True)"
                ))
            } else {
                Ok(format!("{who}.key({}, hold=True)", literal(member)))
            }
        }
        Change::BindTo { member, to } => bind_to_command(context, targets, member, to),
        Change::Param {
            action,
            name,
            value,
            text,
        } => {
            let [id] = targets else {
                return Err("parameters are edited one component at a time".to_string());
            };
            if !fairyflow_core::ids::is_valid_member_name(name) {
                return Err(format!("{name} is not a parameter"));
            }
            let param = format!("{id}.params.{name}");
            match action.as_str() {
                "set" => {
                    let json: serde_json::Value = value
                        .as_deref()
                        .and_then(|v| serde_json::from_str(v).ok())
                        .ok_or_else(|| "no value".to_string())?;
                    Ok(format!("{param} = {}", python_value(&json)))
                }
                "key" => match value.as_deref().and_then(|v| serde_json::from_str(v).ok()) {
                    Some(json) => Ok(format!("{param}.key({})", python_value(&json))),
                    None => Ok(format!("{param}.key({param}.value)")),
                },
                "bind" => {
                    let text = text.as_deref().unwrap_or("").trim();
                    if text.is_empty() || text.contains('\n') {
                        return Err("type one expression, such as slider.x / 10".to_string());
                    }
                    Ok(format!("{param} = expr({})", literal(text)))
                }
                // Carry the parameter from the previous segment's output of the same name
                // (feature 035).
                "carry" => Ok(format!(
                    "{param}.carry = expr(\"self.outputs.previous.{name}\")"
                )),
                "remove_carry" => Ok(format!("{param}.carry = None")),
                // The key under the playhead, as a variable's (feature 019).
                "remove_key" => Ok(format!(
                    "{param}.remove_key({}, {})",
                    number(context.playhead.1.round() / 1000.0),
                    context.playhead.0 + 1
                )),
                other => Err(format!("unknown parameter action {other}")),
            }
        }
        Change::Variable {
            action,
            name,
            ty,
            text,
        } => {
            let [id] = targets else {
                return Err("variables are edited one group at a time".to_string());
            };
            variable_command(
                &id.to_string(),
                action,
                name,
                ty.as_deref(),
                text.as_deref(),
                context.playhead,
            )
        }
        Change::Unbind { member } => {
            if member.is_empty()
                || !member
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                return Err(format!("{member} is not a property"));
            }
            Ok(format!(
                "{}.unbind({})",
                echo::target(targets),
                literal(member)
            ))
        }
        Change::Expression { own, text } => {
            let text = text.trim();
            if text.is_empty() || text.contains('\n') {
                return Err("type one expression, such as box1.right + 10".to_string());
            }
            Ok(format!(
                "{}.{own} = expr({})",
                echo::target(targets),
                literal(text)
            ))
        }
        Change::ChildAlign { choice, x, y, to } => {
            child_align_command(context, targets, choice.as_deref(), *x, *y, to.as_deref())
        }
        Change::MoveChild { child, index } => {
            let [group] = targets else {
                return Err("reorder one group at a time".to_string());
            };
            let child = ElementId::parse(child).map_err(|_| format!("unknown child {child}"))?;
            Ok(format!("{group}.move_child({child}, {index})"))
        }
        Change::Strip { action, gap } => strip_command(targets, action, *gap),
        Change::Always => Ok(format!("{}.always()", echo::target(targets))),
        Change::Fade { side, seconds } => {
            let member = match side.as_str() {
                "in" => "fade_in",
                "out" => "fade_out",
                _ => return Err(format!("unknown fade side {side}")),
            };
            let value = match seconds {
                Some(s) if s.is_finite() => number(*s),
                Some(_) => return Err(wrong(member, "a number of seconds")),
                None => "None".to_string(),
            };
            Ok(format!("{}.{member} = {value}", echo::target(targets)))
        }
        Change::Wipe {
            side,
            direction,
            seconds,
        } => {
            let member = match side.as_str() {
                "in" => "wipe_in",
                "out" => "wipe_out",
                _ => return Err(format!("unknown wipe side {side}")),
            };
            let value = match (direction, seconds) {
                (None, _) => "None".to_string(),
                (Some(direction), Some(s)) if s.is_finite() => {
                    format!("({}, {})", literal(direction), number(*s))
                }
                (Some(direction), None) => literal(direction),
                (Some(_), Some(_)) => return Err(wrong(member, "a number of seconds")),
            };
            Ok(format!("{}.{member} = {value}", echo::target(targets)))
        }
    }
}

/// The console text for a value typed into a variable's field: `=expression`, a number,
/// `true`/`false`, a `(x, y)` point, a `#color`, or otherwise text.
fn variable_value(ty: Option<&str>, text: &str) -> Result<String, String> {
    let text = text.trim();
    if let Some(expression) = text.strip_prefix('=') {
        let expression = expression.trim();
        if expression.is_empty() || expression.contains('\n') {
            return Err("type one expression after =".to_string());
        }
        return Ok(format!("expr({})", literal(expression)));
    }
    Ok(match ty {
        Some("number") | None if text.parse::<f64>().is_ok_and(f64::is_finite) => text.to_string(),
        Some("bool") => match text {
            "true" | "True" => "True".to_string(),
            "false" | "False" => "False".to_string(),
            _ => return Err("a bool is true or false".to_string()),
        },
        Some("color") => format!("ff.color({})", literal(text)),
        Some("point") => {
            let parts: Vec<f64> = text
                .trim_matches(|c| c == '(' || c == ')')
                .split(',')
                .filter_map(|p| p.trim().parse().ok())
                .collect();
            let [x, y] = parts[..] else {
                return Err("a point is two numbers, such as (10, 20)".to_string());
            };
            format!("({}, {})", number(x), number(y))
        }
        Some("number") => return Err("a number, or =expression".to_string()),
        _ => literal(text),
    })
}

pub(crate) fn variable_command(
    who: &str,
    action: &str,
    name: &str,
    ty: Option<&str>,
    text: Option<&str>,
    playhead: (usize, f64),
) -> Result<String, String> {
    if name.is_empty()
        || name.starts_with(|c: char| c.is_ascii_digit())
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(format!("{name} is not a name; use letters, digits and _"));
    }
    let id = who;
    match action {
        "rename" => {
            let new = text.unwrap_or("").trim();
            if new.is_empty() {
                return Err("type the new name".to_string());
            }
            Ok(format!("{id}.vars.{name}.rename({})", literal(new)))
        }
        "remove" => Ok(format!("del {id}.vars.{name}")),
        "set" => {
            let default = match ty {
                Some("number") | None => "0",
                Some("bool") => "false",
                Some("color") => "#ffffff",
                Some("point") => "(0, 0)",
                _ => "",
            };
            let value = variable_value(ty, text.unwrap_or(default))?;
            Ok(format!("{id}.vars.{name} = {value}"))
        }
        "key" => {
            let value = variable_value(ty, text.unwrap_or("0"))?;
            if value.starts_with("expr(") {
                return Err("a key holds a value, not an expression".to_string());
            }
            Ok(format!("{id}.vars.{name}.key({value})"))
        }
        // The key under the playhead (feature 019).
        "remove_key" => Ok(format!(
            "{id}.vars.{name}.remove_key({}, {})",
            number(playhead.1.round() / 1000.0),
            playhead.0 + 1
        )),
        other => Err(format!("unknown variable action {other}")),
    }
}

#[cfg(test)]
mod variable_tests {
    use super::*;

    #[test]
    fn variable_changes_become_console_commands() {
        let run = |action, ty: Option<&str>, text: Option<&str>| {
            variable_command("group1", action, "hours", ty, text, (0, 0.0))
        };
        assert_eq!(
            run("set", Some("number"), Some("3")).unwrap(),
            "group1.vars.hours = 3"
        );
        assert_eq!(run("set", None, None).unwrap(), "group1.vars.hours = 0");
        assert_eq!(
            run("set", Some("number"), Some("=a + 1")).unwrap(),
            "group1.vars.hours = expr(\"a + 1\")"
        );
        assert_eq!(
            run("set", Some("color"), Some("#f80")).unwrap(),
            "group1.vars.hours = ff.color(\"#f80\")"
        );
        assert_eq!(
            run("set", Some("point"), Some("(1, 2)")).unwrap(),
            "group1.vars.hours = (1, 2)"
        );
        assert_eq!(run("remove", None, None).unwrap(), "del group1.vars.hours");
        assert_eq!(
            run("key", Some("number"), Some("6")).unwrap(),
            "group1.vars.hours.key(6)"
        );
        assert_eq!(
            variable_command("group1", "remove_key", "hours", None, None, (1, 500.0)).unwrap(),
            "group1.vars.hours.remove_key(0.5, 2)"
        );
        assert!(run("set", Some("number"), Some("x")).is_err());
        assert!(variable_command("group1", "set", "1x", None, None, (0, 0.0)).is_err());
    }
}

#[cfg(test)]
mod rel_tests {
    use super::*;

    #[test]
    fn an_offset_is_added_to_the_fraction() {
        assert_eq!(rel_text(0.5, 0.0), "rel(0.5)");
        assert_eq!(rel_text(0.5, -40.0), "rel(0.5) - 40");
        assert_eq!(rel_text(1.0, 20.0), "rel(1) + 20");
    }
}

/// `el.x = other.ref.right + (el.x - other.right)`: the element follows `other`'s edge on the
/// side it is on, and stays where it is now. The offset is worked out by the console.
fn bind_to_command(
    context: &CommandContext<'_>,
    ids: &[ElementId],
    member: &str,
    to: &str,
) -> Result<String, String> {
    let [id] = ids else {
        return Err("bind one element at a time".to_string());
    };
    let axes: &[usize] = match member {
        "x" => &[0],
        "y" => &[1],
        "pos" => &[0, 1],
        _ => {
            return Err(format!(
                "{member} cannot be bound to another element this way"
            ));
        }
    };
    let bounds = context
        .resolved
        .bounds_of(id)
        .ok_or_else(|| format!("no element with ID {id}"))?;
    let (reference, read, size) = if to == "slide" {
        ("slide.ref".to_string(), "slide".to_string(), None)
    } else {
        let other = ElementId::parse(to).map_err(|_| format!("{to} is not an element"))?;
        if &other == id {
            return Err("an element cannot follow itself".to_string());
        }
        let b = context
            .resolved
            .bounds_of(&other)
            .ok_or_else(|| format!("no element with ID {to}"))?;
        (format!("{other}.ref"), other.to_string(), Some(b))
    };
    // Per axis: the side of the other element this one is on, and the offset from it.
    let mut edges = Vec::new();
    for &axis in axes {
        let me = if axis == 0 {
            bounds.x + bounds.w / 2.0
        } else {
            bounds.y + bounds.h / 2.0
        };
        let there = match &size {
            Some(b) if axis == 0 => b.x + b.w / 2.0,
            Some(b) => b.y + b.h / 2.0,
            None if axis == 0 => 960.0,
            None => 540.0,
        };
        let (low, high) = if axis == 0 {
            ("left", "right")
        } else {
            ("top", "bottom")
        };
        edges.push(if me >= there { high } else { low });
    }
    if let [edge] = edges[..] {
        return Ok(format!(
            "{id}.{member} = {reference}.{edge} + ({id}.{member} - {read}.{edge})"
        ));
    }
    let corner = format!(
        "{}_{}",
        if edges[1] == "bottom" {
            "bottom"
        } else {
            "top"
        },
        edges[0]
    );
    Ok(format!(
        "{id}.pos = {reference}.{corner} + ({id}.x - {read}.{}, {id}.y - {read}.{})",
        edges[0], edges[1]
    ))
}
