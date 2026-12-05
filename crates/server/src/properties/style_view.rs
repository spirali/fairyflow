//! The Styles view (feature 028, US2): every style as the list shows it, and the selected one's
//! properties as panel rows, each set in the style or inherited.

use super::sources::{style_names, used_style};
use super::*;
use crate::protocol::{StyleSummary, StyleView};
use fairyflow_core::path_end::{Head, PathEnd, straight_body};
use fairyflow_core::style::{
    ConstantKind, PROPERTIES, builtin_style_for, chain, constant_kind, constant_problem,
    is_builtin, layers, materialize, property_group, provider, resolved_props,
};
use fairyflow_core::{
    Color, ConstValue, DashRef, Fill, HeadStyle, LineCap, NumberRef, Stroke, StyleProps, TextStyle,
};

/// How many elements use each style, and in how many scenes, by style name.
fn users(scenes: &[Scene]) -> std::collections::HashMap<String, (u32, u32)> {
    let mut found: std::collections::HashMap<String, (u32, u32)> = Default::default();
    for scene in scenes {
        let mut here = std::collections::HashSet::new();
        scene.walk(&mut |element| {
            let Some(name) = used_style(element) else {
                return;
            };
            let entry = found.entry(name.to_string()).or_default();
            entry.0 += 1;
            if here.insert(name.to_string()) {
                entry.1 += 1;
            }
        });
    }
    found
}

/// The built-in style of the kind of element `name` is for, which decides what it inherits last
/// and how its swatch looks: the one it is or is based on, else its first user's, else the one
/// its own properties suggest.
fn sample_builtin(settings: &Settings, scenes: &[Scene], name: &str) -> &'static str {
    let chain = chain(settings, name).0;
    let builtin = |name: &str| {
        fairyflow_core::style::BUILTIN_STYLES
            .into_iter()
            .find(|b| *b == name)
    };
    if let Some(found) = builtin(name).or_else(|| chain.iter().find_map(|link| builtin(link))) {
        return found;
    }
    for scene in scenes {
        let mut found = None;
        scene.walk(&mut |element| {
            if found.is_none() && element.style() == Some(name) {
                found = builtin_style_for(element.kind());
            }
        });
        if let Some(found) = found {
            return found;
        }
    }
    let set: Vec<&str> = chain
        .iter()
        .filter_map(|link| settings.style(link))
        .flat_map(|style| style.props.set_names())
        .collect();
    let any = |names: &[&str]| names.iter().any(|name| set.contains(name));
    if any(&["theme"]) {
        "code"
    } else if any(&["font", "size", "weight", "italic", "color"]) {
        "text"
    } else if any(&["start_head", "start_head_size", "end_head", "end_head_size"]) {
        "arrow"
    } else if any(&["fill", "corner_radius"]) {
        "shape"
    } else if any(&["stroke_color", "stroke_width", "dash", "line_cap"]) {
        "line"
    } else {
        "shape"
    }
}

/// An element's kind that uses the built-in style `builtin`, with no appearance yet.
fn sample_kind(builtin: &str) -> ElementKind {
    let size = (Coord::from_pixels(100), Coord::from_pixels(100));
    let blank = Stroke::solid(Color::from_rgba8(0, 0, 0, 255), Coord::from_pixels(1));
    let across = (Coord::from_pixels(100), Coord::ZERO);
    match builtin {
        "line" => ElementKind::Path(fairyflow_core::Path::line(across, blank)),
        "arrow" => ElementKind::Path(fairyflow_core::Path::arrow(
            PathEnd::at(across.0, across.1),
            straight_body(),
            blank,
            Head::none(),
            Head::none(),
        )),
        "text" => ElementKind::Text(fairyflow_core::Text::new("", TextStyle::default())),
        "code" => ElementKind::Code(fairyflow_core::Code::new(
            "",
            "text",
            "",
            TextStyle::default(),
        )),
        _ => ElementKind::Rect(fairyflow_core::Rect::new(size, None, None, Coord::ZERO)),
    }
}

/// Every style, built-in ones first, as the Styles view lists them.
pub fn style_summaries(settings: &Settings, scenes: &[Scene]) -> Vec<StyleSummary> {
    let users = users(scenes);
    style_names(settings)
        .into_iter()
        .map(|name| {
            let mut kind = sample_kind(sample_builtin(settings, scenes, &name));
            let props = resolved_props(settings, Some(&name), &StyleProps::default(), &kind);
            materialize(&mut kind, &props);
            let (count, in_scenes) = users.get(&name).copied().unwrap_or_default();
            StyleSummary {
                builtin: is_builtin(&name),
                base: settings.style(&name).and_then(|style| style.base.clone()),
                chain: chain(settings, &name).0,
                swatch: crate::swatches::of_kind(&kind, settings),
                users: count,
                scenes: in_scenes,
                name,
            }
        })
        .collect()
}

fn label(member: &str) -> &'static str {
    match member {
        "fill" => "fill",
        "stroke_color" => "stroke",
        "stroke_width" => "width",
        "dash" => "dash",
        "dash_offset" => "offset",
        "line_cap" => "Ends",
        "corner_radius" => "radius",
        "start_head" => "start",
        "end_head" => "end",
        "start_head_size" | "end_head_size" | "size" => "size",
        "font" => "font",
        "weight" => "weight",
        "italic" => "italic",
        "color" => "color",
        _ => "theme",
    }
}

/// The constants of a kind, in file order.
fn constants_of(settings: &Settings, wanted: ConstantKind) -> Vec<String> {
    settings
        .constants
        .iter()
        .filter(|(_, value)| {
            matches!(
                (wanted, value),
                (ConstantKind::Number, ConstValue::Number(_))
                    | (ConstantKind::Dash, ConstValue::Dash(_))
            )
        })
        .map(|(name, _)| name.clone())
        .collect()
}

fn choice<'a>(value: &str, options: impl IntoIterator<Item = &'a str>) -> RowValue {
    RowValue::Choice {
        value: value.to_string(),
        options: options.into_iter().map(str::to_string).collect(),
    }
}

/// The row value of one property as `props` holds it: a constant's name stays a name.
fn value_of(settings: &Settings, props: &StyleProps, member: &str) -> RowValue {
    use crate::panel::{color_ref_text, number};
    let reference = |value: &Option<NumberRef>| {
        let text = match value {
            Some(NumberRef::Literal(n)) => number(n.to_f64()),
            Some(NumberRef::Named(name)) => name.clone(),
            None => String::new(),
        };
        RowValue::Ref {
            text,
            constants: constants_of(settings, ConstantKind::Number),
        }
    };
    let color = |value: Option<&fairyflow_core::ColorRef>| match value {
        Some(color) => RowValue::Color {
            value: color_ref_text(color),
        },
        None => RowValue::Off,
    };
    let head = |value: Option<HeadStyle>| {
        choice(
            value.unwrap_or(HeadStyle::None).name(),
            HeadStyle::ALL.iter().map(|style| style.name()),
        )
    };
    match member {
        "fill" => match &props.fill {
            Some(Fill::Linear(gradient)) => gradient_row(gradient, settings),
            fill => color(fill.as_ref().and_then(Fill::color)),
        },
        "stroke_color" => color(props.stroke_color.as_ref()),
        "color" => color(props.color.as_ref()),
        "stroke_width" => reference(&props.stroke_width),
        "dash_offset" => reference(&props.dash_offset),
        "corner_radius" => reference(&props.corner_radius),
        "start_head_size" => reference(&props.start_head_size),
        "end_head_size" => reference(&props.end_head_size),
        "size" => reference(&props.size),
        "dash" => RowValue::Ref {
            text: match &props.dash {
                Some(DashRef::Literal(lengths)) => crate::dash::text(lengths),
                Some(DashRef::Named(name)) => name.clone(),
                None => String::new(),
            },
            constants: constants_of(settings, ConstantKind::Dash),
        },
        "line_cap" => choice(
            props.line_cap.unwrap_or_default().name(),
            LineCap::ALL.iter().map(|cap| cap.name()),
        ),
        "start_head" => head(props.start_head),
        "end_head" => head(props.end_head),
        "font" => RowValue::Text {
            value: props.font.clone().unwrap_or_default(),
        },
        "weight" => RowValue::Number {
            value: f64::from(props.weight.unwrap_or_default()),
        },
        "italic" => RowValue::Bool {
            value: props.italic.unwrap_or(false),
        },
        _ => choice(
            props.theme.as_deref().unwrap_or_default(),
            fairyflow_core::model::THEMES,
        ),
    }
}

/// One property of the style `name`, set in it or inherited.
fn property_row(
    settings: &Settings,
    layers: &[String],
    resolved: &StyleProps,
    name: &str,
    member: &'static str,
) -> PropertyRow {
    let own = settings.style(name).map(|style| &style.props);
    let set = own.filter(|props| props.set_names().contains(&member));
    // What shows: the value as written by whoever gives it, else the built-in value.
    let (value, source, inherited_from) = match set {
        Some(props) => (value_of(settings, props, member), RowSource::Static, None),
        None => {
            let from = provider(settings, &layers[1.min(layers.len())..], member);
            let written = from.and_then(|from| settings.style(from));
            let props = written.map_or(resolved, |style| &style.props);
            (
                value_of(settings, props, member),
                RowSource::Inherited,
                from.map(str::to_string),
            )
        }
    };
    let mut result = row(member, label(member), property_group(member), value);
    result.tab = PanelTab::Style;
    result.source = source;
    result.sources = vec![source];
    result.styled = true;
    result.inherited_from = inherited_from;
    // Fill is the one color that can be switched off, which is `none`.
    result.optional = member == "fill";
    result.step = if member == "weight" { 100.0 } else { 1.0 };
    // A name the style sets that cannot be used says why at its field.
    result.problem = set.and_then(|props| {
        let wanted = constant_kind(member)?;
        let serde_json::Value::String(text) = props.get(member)? else {
            return None;
        };
        let literal_color = wanted == ConstantKind::Color
            && (text == "none"
                || fairyflow_core::ColorRef::parse(&text).is_ok_and(|c| c.name().is_none()));
        if literal_color {
            None
        } else {
            constant_problem(settings, &text, wanted)
        }
    });
    result
}

/// The `base` row: none, or another style. Built-in styles have none.
fn base_row(settings: &Settings, name: &str) -> PropertyRow {
    let base = settings.style(name).and_then(|style| style.base.clone());
    let mut options = vec![String::new()];
    // Only styles that would not make a cycle.
    options.extend(
        style_names(settings)
            .into_iter()
            .filter(|other| !chain(settings, other).0.iter().any(|link| link == name)),
    );
    if let Some(base) = &base
        && !options.contains(base)
    {
        options.push(base.clone());
    }
    let mut result = row(
        "base",
        "base",
        "base",
        RowValue::Choice {
            value: base.unwrap_or_default(),
            options,
        },
    );
    result.tab = PanelTab::Style;
    result.sources = vec![RowSource::Static];
    if is_builtin(name) {
        result.value = RowValue::Off;
        result.editable = false;
        result.hint = Some("—".to_string());
    }
    result
}

/// What the Styles view shows of the style `name`, if the project has it.
pub fn style_view(
    settings: &Settings,
    scenes: &[Scene],
    name: &str,
    read_only: bool,
) -> Option<StyleView> {
    settings.style(name)?;
    let kind = sample_kind(sample_builtin(settings, scenes, name));
    let layers = layers(settings, Some(name), &kind);
    let resolved = resolved_props(settings, Some(name), &StyleProps::default(), &kind);
    let rows = PROPERTIES
        .into_iter()
        .map(|member| property_row(settings, &layers, &resolved, name, member))
        .collect();
    let (count, in_scenes) = users(scenes).get(name).copied().unwrap_or_default();
    Some(StyleView {
        name: name.to_string(),
        builtin: is_builtin(name),
        chain: chain(settings, name).0,
        base: base_row(settings, name),
        rows,
        users: count,
        scenes: in_scenes,
        read_only,
    })
}
