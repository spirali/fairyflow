//! Properties-panel changes as console commands (research R-01, contracts/ws-protocol.md).
//!
//! A change is built from typed values into console text, which the session runs exactly as
//! if it had been typed: the console checks it, applies the record-mode rules, and its text is
//! the echo. Member names come from a fixed list, so a panel request can only name things the
//! console offers; only the relation popover's raw expression is passed through as typed.

use crate::protocol::{Change, EditValue};
use ff2_core::model::{ElementKind, Placement};
use ff2_core::{Anchor, Defaults, Direction, ElementId, Length, ResolvedScene, Scene};

/// What a command is built from: the scene as it is and how it is shown.
pub struct CommandContext<'a> {
    pub scene: &'a Scene,
    pub resolved: &'a ResolvedScene,
    pub defaults: &'a Defaults,
    /// The slide's size, the box of top-level elements.
    pub resolution: (f64, f64),
}

/// The group holding `id`, if it is not at the top level.
pub fn parent_of<'a>(scene: &'a Scene, id: &ElementId) -> Option<&'a ff2_core::Element> {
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
    let rounded = (value * 10_000.0).round() / 10_000.0;
    let text = format!("{rounded:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_string()
    } else {
        text.to_string()
    }
}

/// A Python string literal.
pub fn quoted(text: &str) -> String {
    let escaped = text.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

fn pair(a: f64, b: f64) -> String {
    format!("({}, {})", number(a), number(b))
}

/// The console expression for the elements a change applies to.
pub fn target(ids: &[ElementId]) -> String {
    crate::echo::target(ids)
}

const NUMBERS: &[&str] = &[
    "x",
    "y",
    "rotation",
    "opacity",
    "corner_radius",
    "x2",
    "y2",
    "size",
    "start_gap",
    "end_gap",
    "padding",
    "gap",
];
const LENGTHS: &[&str] = &["w", "h"];
const TEXTS: &[&str] = &["font", "theme", "language", "path"];
const HEAD_STYLES: &[&str] = &["none", "triangle", "chevron", "dot"];
const ANCHORS: &[&str] = &[
    "center",
    "left",
    "right",
    "top",
    "bottom",
    "top_left",
    "top_right",
    "bottom_left",
    "bottom_right",
    "baseline",
    "start",
    "end",
];
const OWN_ANCHORS: &[&str] = &[
    "center",
    "left",
    "right",
    "top",
    "bottom",
    "top_left",
    "top_right",
    "bottom_left",
    "bottom_right",
    "baseline",
    "start",
    "end",
];
/// Members `clear_key()` accepts, as the panel names its rows.
const KEYABLE: &[&str] = &[
    "x", "y", "scale", "rotation", "opacity", "fill", "stroke", "w", "h", "align",
];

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
    if offset == 0.0 {
        format!("rel({})", number(fraction))
    } else {
        format!("rel({}, {})", number(fraction), number(offset))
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
                return Ok(quoted("fill"));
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
) -> Result<&'a ff2_core::Element, String> {
    context
        .scene
        .element(id)
        .ok_or_else(|| format!("no element with ID {id}"))
}

fn stroke_of(kind: &ElementKind) -> Option<&ff2_core::Stroke> {
    match kind {
        ElementKind::Rect(r) => r.stroke(),
        ElementKind::Ellipse(e) => e.stroke(),
        ElementKind::Path(p) => p.stroke(),
        _ => None,
    }
}

fn default_stroke(context: &CommandContext<'_>) -> (String, f64) {
    let defaults = context.defaults;
    let color = defaults.stroke.as_ref().unwrap_or(&defaults.fill);
    let width = Some(defaults.stroke_width.to_f64())
        .filter(|w| *w > 0.0)
        .unwrap_or(2.0);
    (color_ref_text(color), width)
}

/// `el.stroke = (color, width)` with one part changed.
fn stroke_command(
    context: &CommandContext<'_>,
    ids: &[ElementId],
    color: Option<String>,
    width: Option<f64>,
) -> Result<String, String> {
    let [id] = ids else {
        return Err("stroke: one element at a time".to_string());
    };
    let element = find(context, id)?;
    let (default_color, default_width) = default_stroke(context);
    let current = stroke_of(element.kind());
    let color = color.unwrap_or_else(|| {
        current
            .map(|s| color_ref_text(&s.color))
            .unwrap_or(default_color)
    });
    let width = width.unwrap_or_else(|| current.map(|s| s.width.to_f64()).unwrap_or(default_width));
    Ok(format!(
        "{id}.stroke = ({}, {})",
        quoted(&color),
        number(width)
    ))
}

fn head_of(element: &ff2_core::Element, member: &str) -> Option<ff2_core::path_end::Head> {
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
pub fn color_text(color: ff2_core::Color) -> String {
    let text = color.to_string();
    match text.strip_suffix("ff") {
        Some(opaque) if text.len() == 9 => opaque.to_string(),
        _ => text,
    }
}

/// A stored color as the panel shows and types it: a project color's name, or as `color_text`.
pub fn color_ref_text(color: &ff2_core::ColorRef) -> String {
    match color {
        ff2_core::ColorRef::Literal(color) => color_text(*color),
        ff2_core::ColorRef::Named(name) => name.clone(),
    }
}

fn set_command(
    context: &CommandContext<'_>,
    ids: &[ElementId],
    member: &str,
    value: &EditValue,
) -> Result<String, String> {
    let who = target(ids);
    let literal = match member {
        // Text and code always have a whole style (feature 015, FR-004).
        "size" | "font" | "theme" | "color" | "weight"
            if matches!(value, EditValue::Null(_))
                || matches!(value, EditValue::Text(t) if t.trim().is_empty()) =>
        {
            return Err(format!("{member}: a value is needed"));
        }
        "weight" => match value {
            EditValue::Text(t) if t.trim() == "normal" || t.trim() == "bold" => quoted(t.trim()),
            _ => {
                let weight = value_number(member, value)?;
                if weight.fract() != 0.0 || !(1.0..=1000.0).contains(&weight) {
                    return Err("weight: from 1 to 1000, normal or bold".to_string());
                }
                number(weight)
            }
        },
        m if NUMBERS.contains(&m) => number(value_number(m, value)?),
        m if LENGTHS.contains(&m) => length_literal(m, value)?,
        "color" => match value {
            EditValue::Text(text) => quoted(text.trim()),
            _ => return Err(wrong(member, "a color")),
        },
        "fill" => match value {
            EditValue::Text(text) if !text.trim().is_empty() => quoted(text.trim()),
            EditValue::Null(_) => "None".to_string(),
            _ => return Err(wrong(member, "a color")),
        },
        "stroke_color" => {
            let EditValue::Text(text) = value else {
                return Err(wrong(member, "a color"));
            };
            return stroke_command(context, ids, Some(text.trim().to_string()), None);
        }
        "stroke_width" => {
            return stroke_command(context, ids, None, Some(value_number(member, value)?));
        }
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
        "pivot" | "align" | "align_self" | "offset" | "start_offset" | "end_offset" => {
            match value {
                EditValue::Null(_) if member == "pivot" => "None".to_string(),
                _ => {
                    let (a, b) = value_pair(member, value)?;
                    pair(a, b)
                }
            }
        }
        m if TEXTS.contains(&m) => match value {
            EditValue::Text(text) if !text.trim().is_empty() => quoted(text.trim()),
            _ => return Err(wrong(m, "a name")),
        },
        "closed" | "reserve" | "italic" => match value {
            EditValue::Bool(true) => "True".to_string(),
            EditValue::Bool(false) => "False".to_string(),
            _ => return Err(wrong(member, "on or off")),
        },
        "direction" => match value {
            EditValue::Text(text) if text == "row" || text == "column" => quoted(text),
            EditValue::Text(text) if text == "none" => "None".to_string(),
            EditValue::Null(_) => "None".to_string(),
            _ => return Err(wrong(member, "row, column or none")),
        },
        "start_head" | "end_head" => {
            let EditValue::Text(style) = value else {
                return Err(wrong(member, "a head style"));
            };
            if !HEAD_STYLES.contains(&style.as_str()) {
                return Err(wrong(member, "none, triangle, chevron or dot"));
            }
            let [id] = ids else {
                return Err(format!("{member}: one element at a time"));
            };
            let size = head_of(find(context, id)?, member)
                .map(|h| h.size.to_f64())
                .unwrap_or(24.0);
            format!("({}, {})", quoted(style), number(size))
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
                quoted(style),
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
    let who = target(ids);
    if !on {
        return match member {
            "stroke" | "fill" | "w" | "h" | "pivot" | "color" => {
                Ok(format!("{who}.{member} = None"))
            }
            _ => Err(format!("{member} cannot be switched off")),
        };
    }
    match member {
        "stroke" => stroke_command(context, ids, None, None),
        "fill" => Ok(format!(
            "{who}.fill = {}",
            quoted(&color_ref_text(&context.defaults.fill))
        )),
        "color" => Ok(format!(
            "{who}.color = {}",
            quoted(&color_ref_text(&context.defaults.text_style().color))
        )),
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

fn unit_command(
    context: &CommandContext<'_>,
    ids: &[ElementId],
    member: &str,
    unit: &str,
) -> Result<String, String> {
    if !LENGTHS.contains(&member) {
        return Err(format!("{member} has no unit"));
    }
    let [id] = ids else {
        return Err(format!("{member}: one element at a time"));
    };
    let ((w, h), parent) = sizes(context, id).ok_or_else(|| format!("no element with ID {id}"))?;
    let horizontal = member == "w";
    let px = if horizontal { w } else { h };
    let literal = match unit {
        "px" => number(px.max(1.0)),
        "fill" => quoted("fill"),
        "relative" => {
            let base = if horizontal { parent.0 } else { parent.1 };
            if base <= 0.0 {
                return Err(format!(
                    "{member}: the parent has no size to be relative to"
                ));
            }
            rel_text(((px / base) * 10_000.0).round() / 10_000.0, 0.0)
        }
        _ => return Err(format!("{member}: unknown unit {unit}")),
    };
    Ok(format!("{id}.{member} = {literal}"))
}

fn valid_reference(text: &str) -> bool {
    if text == "slide" {
        return true;
    }
    let (base, rest) = match text.find('.') {
        Some(i) => (&text[..i], &text[i..]),
        None => (text, ""),
    };
    if ElementId::parse(base).is_err() && !is_identifier(base) {
        return false;
    }
    if rest.is_empty() {
        return true;
    }
    if let Some(tag) = rest
        .strip_prefix(".tag(\"")
        .and_then(|r| r.strip_suffix("\")"))
    {
        return !tag.is_empty() && !tag.contains(['"', '\\', '\n']);
    }
    if let Some(line) = rest
        .strip_prefix(".line(")
        .and_then(|r| r.strip_suffix(')'))
    {
        return line.parse::<u32>().is_ok();
    }
    if let Some(lines) = rest
        .strip_prefix(".lines(")
        .and_then(|r| r.strip_suffix(')'))
    {
        let mut parts = lines.split(',').map(str::trim);
        return parts.next().is_some_and(|p| p.parse::<u32>().is_ok())
            && parts.next().is_some_and(|p| p.parse::<u32>().is_ok())
            && parts.next().is_none();
    }
    false
}

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn valid_anchor(text: &str) -> bool {
    if ANCHORS.contains(&text) {
        return true;
    }
    text.strip_prefix("at(")
        .and_then(|r| r.strip_suffix(')'))
        .is_some_and(|inner| {
            let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
            parts.len() == 2 && parts.iter().all(|p| p.parse::<f64>().is_ok())
        })
}

/// The relation an element (or an arrow end) has now, if any.
fn current_relation<'a>(
    element: &'a ff2_core::Element,
    own: &str,
) -> Option<&'a ff2_core::model::Relative> {
    let placement = match (element.kind(), own) {
        (ElementKind::Path(arrow), "end") => &arrow.end()?.placement,
        _ => element.placement(),
    };
    match placement {
        Placement::Relative(relative) => Some(relative),
        _ => None,
    }
}

/// The console name of an anchor.
pub fn anchor_name(anchor: Anchor) -> String {
    crate::path_ends::anchor_member(anchor).into_owned()
}

/// The member a relation is set through: the own anchor, or `start`/`end` for an arrow.
fn relation_member(element: &ff2_core::Element, own: &str) -> Result<String, String> {
    if !OWN_ANCHORS.contains(&own) {
        return Err(format!("unknown anchor {own}"));
    }
    match (element.kind(), own) {
        (ElementKind::Path(path), "start" | "end") if !path.shape().is_closed() => {
            Ok(own.to_string())
        }
        (_, "start" | "end") => Err(format!("{own} is only for open paths")),
        _ => Ok(own.to_string()),
    }
}

fn relation_command(
    context: &CommandContext<'_>,
    ids: &[ElementId],
    own: &str,
    anchor: Option<&str>,
    reference: Option<&str>,
    offset: Option<[f64; 2]>,
) -> Result<String, String> {
    let [id] = ids else {
        return Err("relations are changed one element at a time".to_string());
    };
    let element = find(context, id)?;
    let current = current_relation(element, own);
    // An own point at fractions of the box other than a named anchor, as `align_to` writes it,
    // has no member the console can assign; a new target or anchor then places the top left
    // instead, keeping the element where it is.
    let fraction = own.starts_with("at(") && valid_anchor(own);
    let own = if fraction { "top_left" } else { own };
    let member = relation_member(element, own)?;
    if anchor.is_none() && reference.is_none() {
        let Some([dx, dy]) = offset else {
            return Err("nothing to change".to_string());
        };
        if current.is_none() {
            return Err(format!("{id} has no relation; use place()"));
        }
        let offset_member = match (element.kind(), own) {
            (ElementKind::Path(_), "start") => "start_offset",
            (ElementKind::Path(_), "end") => "end_offset",
            _ => "offset",
        };
        return Ok(format!("{id}.{offset_member} = {}", pair(dx, dy)));
    }
    let reference = match reference {
        Some(text) => {
            if !valid_reference(text) {
                return Err(format!("{text} is not something a relation can refer to"));
            }
            text.to_string()
        }
        None => match current {
            Some(relative) => crate::path_ends::reference_expression(&relative.reference),
            None => return Err("pick what to relate to first".to_string()),
        },
    };
    let anchor = match anchor {
        Some(text) => {
            if !valid_anchor(text) {
                return Err(format!("unknown anchor {text}"));
            }
            text.to_string()
        }
        None => current.map_or_else(
            || "center".to_string(),
            |r| anchor_name(crate::path_ends::named_anchor(r.anchor)),
        ),
    };
    // A relation to something else keeps the element where it is, as a new one does: the
    // offset is the distance between the two anchors now. A new anchor on the same reference
    // keeps the offset.
    let new_reference =
        current.is_some_and(|r| crate::path_ends::reference_expression(&r.reference) != reference);
    let (dx, dy) = match (offset, current) {
        (Some([dx, dy]), _) => (dx, dy),
        (None, Some(r)) if !new_reference && !fraction => (r.dx.to_f64(), r.dy.to_f64()),
        (None, Some(r)) => keep_in_place(context, id, own, &reference, &anchor)
            .unwrap_or((r.dx.to_f64(), r.dy.to_f64())),
        (None, None) => keep_in_place(context, id, own, &reference, &anchor).unwrap_or((0.0, 0.0)),
    };
    let offset_text = if dx == 0.0 && dy == 0.0 {
        String::new()
    } else {
        format!(" + {}", pair(dx, dy))
    };
    Ok(format!("{id}.{member} = {reference}.{anchor}{offset_text}"))
}

fn parse_anchor(name: &str) -> Option<Anchor> {
    if let Some(inner) = name.strip_prefix("at(").and_then(|r| r.strip_suffix(')')) {
        let mut parts = inner.split(',').map(|p| p.trim().parse::<f64>());
        let fx = ff2_core::Ratio::from_f64(parts.next()?.ok()?).ok()?;
        let fy = ff2_core::Ratio::from_f64(parts.next()?.ok()?).ok()?;
        return Some(Anchor::Fraction(fx, fy));
    }
    serde_json::from_str(&format!("\"{name}\"")).ok()
}

/// The offset that makes a new relation leave the element where it is.
fn keep_in_place(
    context: &CommandContext<'_>,
    id: &ElementId,
    own: &str,
    reference: &str,
    anchor: &str,
) -> Option<(f64, f64)> {
    let own_anchor = parse_anchor(own)?;
    let target_anchor = parse_anchor(anchor)?;
    let own_point = match own_anchor {
        // An open path's start and end are its own points, not points of its box.
        Anchor::Start | Anchor::End => {
            let current = context.resolved.get(id)?;
            let ff2_core::ResolvedKind::Path {
                ends: Some(ends), ..
            } = &current.kind
            else {
                return None;
            };
            let point = if own_anchor == Anchor::Start {
                ends.start
            } else {
                ends.end
            };
            current.transform.apply(point.0, point.1)
        }
        _ => context.resolved.bounds_of(id)?.anchor(own_anchor),
    };
    let target_bounds = if reference == "slide" {
        ff2_core::eval::Bounds::new(0.0, 0.0, context.resolution.0, context.resolution.1)
    } else {
        let base = reference.split('.').next()?;
        let target = ElementId::parse(base).ok()?;
        let part = if let Some(tag) = reference
            .split_once(".tag(\"")
            .and_then(|(_, rest)| rest.strip_suffix("\")"))
        {
            Some(ff2_core::model::Part::Tag(tag.to_string()))
        } else if let Some(line) = reference
            .split_once(".line(")
            .and_then(|(_, rest)| rest.strip_suffix(')'))
        {
            let line = line.parse::<u32>().ok()?;
            Some(ff2_core::model::Part::Lines(line, line))
        } else {
            None
        };
        match part {
            Some(part) => context.resolved.part_bounds(&target, &part)?,
            None => context.resolved.bounds_of(&target)?,
        }
    };
    let target_point = target_bounds.anchor(target_anchor);
    Some((
        ((own_point.0 - target_point.0) * 100.0).round() / 100.0,
        ((own_point.1 - target_point.1) * 100.0).round() / 100.0,
    ))
}

fn bake_command(
    context: &CommandContext<'_>,
    ids: &[ElementId],
    own: &str,
) -> Result<String, String> {
    let [id] = ids else {
        return Err("bake one element at a time".to_string());
    };
    let element = find(context, id)?;
    let resolved = context
        .resolved
        .get(id)
        .ok_or_else(|| format!("no element with ID {id}"))?;
    match (element.kind(), own) {
        (ElementKind::Path(_), "end") => {
            let ff2_core::eval::ResolvedKind::Path {
                ends: Some(ends), ..
            } = &resolved.kind
            else {
                return Err(format!("{id} has no end"));
            };
            let (x, y) = resolved.transform.apply(ends.end.0, ends.end.1);
            Ok(format!("{id}.end = {}", pair(x, y)))
        }
        (ElementKind::Path(_), "start") => {
            let (x, y) = resolved.slide_position();
            Ok(format!("{id}.start = {}", pair(x, y)))
        }
        _ => {
            let (x, y) = resolved.slide_position();
            Ok(format!("{id}.place({}, {})", number(x), number(y)))
        }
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
    if choice == Some("group") {
        return Ok(format!("{id}.align_self = None"));
    }
    if let Some(choice) = choice {
        let fraction = match choice {
            "start" => 0.0,
            "center" => 0.5,
            "end" => 1.0,
            _ => return Err(format!("unknown alignment {choice}")),
        };
        let parent = parent_of(context.scene, id)
            .ok_or_else(|| format!("{id} is not in a row or column"))?;
        let axis = match parent.kind() {
            ElementKind::Group(group) => match group.direction() {
                Some(Direction::Column) => "x",
                Some(Direction::Row) => "y",
                None => return Err(format!("{id} is not in a row or column")),
            },
            _ => return Err(format!("{id} is not in a row or column")),
        };
        return Ok(format!("{id}.align_to({axis}={})", number(fraction)));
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
        if to == id.as_str() || to.starts_with(&format!("{id}.")) {
            return Err("an element cannot be aligned inside itself".to_string());
        }
        parts.push(format!("to={to}"));
    }
    Ok(format!("{id}.align_to({})", parts.join(", ")))
}

fn strip_command(
    ids: &[ElementId],
    action: &str,
    gap: Option<f64>,
    keep: Option<bool>,
) -> Result<String, String> {
    let who = target(ids);
    match action {
        "left" | "center" | "right" | "top" | "middle" | "bottom" => {
            Ok(format!("{who}.align({})", quoted(action)))
        }
        "distribute_h" | "distribute_v" => match gap.filter(|g| g.is_finite()) {
            Some(gap) => Ok(format!("{who}.{action}({})", number(gap))),
            None => Ok(format!("{who}.{action}()")),
        },
        "center_on_slide" => {
            if keep.unwrap_or(false) {
                Ok(format!("{who}.center_on_slide(keep=True)"))
            } else {
                Ok(format!("{who}.center_on_slide()"))
            }
        }
        _ => Err(format!("unknown action {action}")),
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
        Change::Unit { member, unit } => unit_command(context, targets, member, unit),
        Change::ClearTrack { member } => {
            if !KEYABLE.contains(&member.as_str()) {
                return Err(format!("{member} cannot be animated"));
            }
            let who = target(targets);
            if member == "stroke" {
                Ok(format!(
                    "{who}.clear_key(\"stroke_color\"); {who}.clear_key(\"stroke_width\")"
                ))
            } else {
                Ok(format!("{who}.clear_key({})", quoted(member)))
            }
        }
        Change::HoldKey { member } => {
            if !KEYABLE.contains(&member.as_str()) {
                return Err(format!("{member} cannot be animated"));
            }
            let who = target(targets);
            if member == "stroke" {
                Ok(format!(
                    "{who}.key(\"stroke_color\", \"stroke_width\", hold=True)"
                ))
            } else {
                Ok(format!("{who}.key({}, hold=True)", quoted(member)))
            }
        }
        Change::Relation {
            own,
            anchor,
            reference,
            offset,
        } => relation_command(
            context,
            targets,
            own,
            anchor.as_deref(),
            reference.as_deref(),
            *offset,
        ),
        Change::Expression { own, text } => {
            let [id] = targets else {
                return Err("relations are changed one element at a time".to_string());
            };
            if own.starts_with("at(") {
                return Err(format!(
                    "{id} is placed by its point {own}, which only align_to can set; pick a new target or anchor first"
                ));
            }
            let member = relation_member(find(context, id)?, own)?;
            let text = text.trim();
            if text.is_empty() || text.contains('\n') {
                return Err("type one expression, such as box1.right + (10, 0)".to_string());
            }
            Ok(format!("{id}.{member} = {text}"))
        }
        Change::Bake { own } => bake_command(context, targets, own),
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
        Change::Strip { action, gap, keep } => strip_command(targets, action, *gap, *keep),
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
            Ok(format!("{}.{member} = {value}", target(targets)))
        }
    }
}

/// The length's value as shown: pixels now, or the relative form.
pub fn length_parts(length: Option<Length>) -> (Option<(f64, f64)>, bool) {
    match length {
        Some(Length::Rel { fraction, offset }) => {
            let f = fraction.to_f64();
            let o = offset.to_f64();
            if (f - 1.0).abs() < 1e-9 && o == 0.0 {
                (None, true)
            } else {
                (Some((f, o)), false)
            }
        }
        _ => (None, false),
    }
}
