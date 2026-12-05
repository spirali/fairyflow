//! Styles (feature 028): named sets of appearance properties, and how an element's own
//! appearance follows from them.
//!
//! An element stores a *style link*: the name of its style and the properties set on the element
//! itself. The concrete appearance fields of its kind are a cache of [`materialize`] applied to
//! [`resolved_props`], which the document keeps up to date (research R-01, R-05).

use crate::color::{Color, ColorRef};
use crate::coord::Coord;
use crate::gradient::Gradient;
use crate::model::{
    BUILTIN_CODE_FONT, BUILTIN_CODE_SIZE, BUILTIN_TEXT_COLOR, BUILTIN_TEXT_FONT, BUILTIN_TEXT_SIZE,
    BUILTIN_THEME, BUILTIN_WEIGHT, ConstValue, Element, ElementKind, LineCap, Paint, Scene,
    Settings, Stroke, THEMES, TextStyle, theme_foreground,
};
use crate::op::OpError;
use crate::path_end::{DEFAULT_HEAD_SIZE, Head, HeadStyle};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// No fill, a fill color, or a linear gradient (feature 033). Written as `"none"`, the color,
/// or `{"linear": {...}}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Fill {
    None,
    Color(ColorRef),
    Linear(Gradient),
}

impl Fill {
    pub fn color(&self) -> Option<&ColorRef> {
        match self {
            Fill::Color(color) => Some(color),
            Fill::None | Fill::Linear(_) => None,
        }
    }

    pub fn gradient(&self) -> Option<&Gradient> {
        match self {
            Fill::Linear(gradient) => Some(gradient),
            Fill::None | Fill::Color(_) => None,
        }
    }

    /// Every color the fill names: the solid color, or the gradient's stops.
    pub fn colors_mut(&mut self) -> Box<dyn Iterator<Item = &mut ColorRef> + '_> {
        match self {
            Fill::None => Box::new(std::iter::empty()),
            Fill::Color(color) => Box::new(std::iter::once(color)),
            Fill::Linear(gradient) => Box::new(gradient.colors_mut()),
        }
    }
}

impl From<Option<ColorRef>> for Fill {
    fn from(color: Option<ColorRef>) -> Fill {
        color.map_or(Fill::None, Fill::Color)
    }
}

impl From<Option<Paint>> for Fill {
    fn from(paint: Option<Paint>) -> Fill {
        match paint {
            None => Fill::None,
            Some(Paint::Color(color)) => Fill::Color(color),
            Some(Paint::Linear(gradient)) => Fill::Linear(gradient),
        }
    }
}

impl Serialize for Fill {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Fill::None => serializer.serialize_str("none"),
            Fill::Color(color) => color.serialize(serializer),
            Fill::Linear(gradient) => gradient.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for Fill {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Fill, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        match value {
            serde_json::Value::String(text) => {
                if text == "none" {
                    return Ok(Fill::None);
                }
                ColorRef::parse(&text)
                    .map(Fill::Color)
                    .map_err(serde::de::Error::custom)
            }
            serde_json::Value::Object(_) => Gradient::deserialize(value)
                .map(Fill::Linear)
                .map_err(serde::de::Error::custom),
            other => Err(serde::de::Error::custom(format!(
                "expected a color, \"none\" or a gradient, got {other}"
            ))),
        }
    }
}

/// A number, or the name of a number constant (styles only).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum NumberRef {
    Literal(Coord),
    Named(String),
}

/// A dash pattern, or the name of a dash constant (styles only).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DashRef {
    Literal(Vec<Coord>),
    Named(String),
}

impl NumberRef {
    pub fn literal(&self) -> Option<Coord> {
        match self {
            NumberRef::Literal(value) => Some(*value),
            NumberRef::Named(_) => None,
        }
    }
}

/// Calls `$then!` with every property, in the order files write them (research R-13).
macro_rules! each_property {
    ($then:ident) => {
        $then! {
            fill,
            stroke_color,
            stroke_width,
            dash,
            dash_offset,
            line_cap,
            corner_radius,
            start_head,
            start_head_size,
            end_head,
            end_head_size,
            font,
            size,
            weight,
            italic,
            color,
            theme
        }
    };
}

/// A sparse set of appearance properties: a style's, or the ones set on an element itself. An
/// unset property is inherited. The field order is the order files write them in.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct StyleProps {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Fill>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_color: Option<ColorRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_width: Option<NumberRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash: Option<DashRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash_offset: Option<NumberRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_cap: Option<LineCap>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<NumberRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_head: Option<HeadStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_head_size: Option<NumberRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_head: Option<HeadStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_head_size: Option<NumberRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<NumberRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorRef>,
    /// Code only: the highlighting theme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
}

macro_rules! names {
    ($($name:ident),*) => {
        /// Every style property, by its console member name, in file order.
        pub const PROPERTIES: [&str; 17] = [$(stringify!($name)),*];
    };
}
each_property!(names);

/// The member called `name`, as the static name errors carry.
pub fn property_name(name: &str) -> Option<&'static str> {
    PROPERTIES.into_iter().find(|p| *p == name)
}

/// A property's group in the panel's Styles view.
pub fn property_group(name: &str) -> &'static str {
    match name {
        "fill" | "stroke_color" | "stroke_width" | "dash" | "dash_offset" | "line_cap" => {
            "Fill & stroke"
        }
        "corner_radius" => "Shape",
        "start_head" | "start_head_size" | "end_head" | "end_head_size" => "Arrowheads",
        _ => "Text",
    }
}

/// The kind of constant a style property may name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstantKind {
    Color,
    Number,
    Dash,
}

/// Which constants a style property may name; `None` for literal-only properties (FR-003).
pub fn constant_kind(name: &str) -> Option<ConstantKind> {
    match name {
        "fill" | "stroke_color" | "color" => Some(ConstantKind::Color),
        "stroke_width" | "dash_offset" | "corner_radius" | "start_head_size" | "end_head_size"
        | "size" => Some(ConstantKind::Number),
        "dash" => Some(ConstantKind::Dash),
        _ => None,
    }
}

fn invalid(member: &'static str, reason: impl Into<String>) -> OpError {
    OpError::InvalidValue {
        member,
        reason: reason.into(),
    }
}

/// Why `value` cannot be the number of `member`, if it cannot.
pub fn number_problem(member: &str, value: Coord) -> Option<&'static str> {
    match member {
        "stroke_width" | "corner_radius" if value < Coord::ZERO => Some("must be 0 or more"),
        "start_head_size" | "end_head_size" | "size" if value <= Coord::ZERO => {
            Some("must be greater than 0")
        }
        _ => None,
    }
}

impl StyleProps {
    pub fn is_empty(&self) -> bool {
        *self == StyleProps::default()
    }

    /// The properties `self` sets, on top of `below`.
    pub fn merge_over(&self, below: &StyleProps) -> StyleProps {
        macro_rules! merge {
            ($($name:ident),*) => {
                StyleProps { $($name: self.$name.clone().or_else(|| below.$name.clone())),* }
            };
        }
        each_property!(merge)
    }

    /// The names of the properties that are set, in file order.
    pub fn set_names(&self) -> Vec<&'static str> {
        let mut found = Vec::new();
        macro_rules! collect {
            ($($name:ident),*) => {{
                $(if self.$name.is_some() { found.push(stringify!($name)); })*
            }};
        }
        each_property!(collect);
        found
    }

    /// The value of a set property, as files write it.
    pub fn get(&self, member: &str) -> Option<serde_json::Value> {
        match serde_json::to_value(self) {
            Ok(serde_json::Value::Object(mut object)) => object.remove(member),
            _ => None,
        }
    }

    /// Sets a property from the form files write it in (`weight` also takes `normal` and
    /// `bold`), checking it as a style's value.
    pub fn set(&mut self, member: &str, value: serde_json::Value) -> Result<(), OpError> {
        use serde_json::Value as Json;
        let name = property_name(member)
            .ok_or_else(|| OpError::InvalidBinding(format!("{member}: not a style property")))?;
        if value.is_null() {
            if name == "fill" {
                self.fill = Some(Fill::None);
                return Ok(());
            }
            return Err(OpError::missing_value(name));
        }
        if value.is_object() {
            return match name {
                "fill" => {
                    self.fill = Some(Fill::Linear(Gradient::from_json(&value)?));
                    Ok(())
                }
                "stroke_color" | "color" => Err(invalid(name, "expected a color, not a gradient")),
                _ => Err(invalid(name, format!("{value} is not a valid value"))),
            };
        }
        let value = match (name, &value) {
            ("weight", Json::String(text)) if text == "normal" => Json::from(400),
            ("weight", Json::String(text)) if text == "bold" => Json::from(700),
            ("weight", Json::Number(n)) => {
                Json::from(crate::model::check_weight(n.as_f64().unwrap_or(f64::NAN))?)
            }
            _ => value,
        };
        let mut one = serde_json::Map::new();
        one.insert(name.to_string(), value.clone());
        let parsed: StyleProps = serde_json::from_value(Json::Object(one)).map_err(|_| {
            let shown = match &value {
                Json::String(text) => text.clone(),
                other => other.to_string(),
            };
            let what = match constant_kind(name) {
                Some(ConstantKind::Color) => "a color",
                Some(ConstantKind::Number) => "a number",
                Some(ConstantKind::Dash) => "a list of lengths",
                None => match name {
                    "line_cap" => "flat, round or square",
                    "start_head" | "end_head" => "none, triangle, chevron or dot",
                    "weight" => "a whole number from 1 to 1000",
                    "italic" => "True or False",
                    _ => "text",
                },
            };
            invalid(name, format!("{shown} is not {what}"))
        })?;
        parsed.validate()?;
        *self = parsed.merge_over(self);
        Ok(())
    }

    /// Unsets a property. Returns whether it was set.
    pub fn clear(&mut self, member: &str) -> bool {
        macro_rules! clear {
            ($($name:ident),*) => {
                match member {
                    $(stringify!($name) => self.$name.take().is_some(),)*
                    _ => false,
                }
            };
        }
        each_property!(clear)
    }

    /// Only the properties `keep` accepts.
    pub fn retain(&self, keep: impl Fn(&str) -> bool) -> StyleProps {
        let mut out = self.clone();
        for name in self.set_names() {
            if !keep(name) {
                out.clear(name);
            }
        }
        out
    }

    /// Whether elements of this kind have the property. Heads belong to open paths.
    pub fn applies_to(member: &str, kind: &ElementKind, closed: bool) -> bool {
        use ElementKind as K;
        match member {
            "fill" | "stroke_color" | "stroke_width" | "dash" | "dash_offset" | "line_cap" => {
                matches!(kind, K::Rect(_) | K::Ellipse(_) | K::Path(_))
            }
            "corner_radius" => matches!(kind, K::Rect(_)),
            "start_head" | "start_head_size" | "end_head" | "end_head_size" => {
                matches!(kind, K::Path(_)) && !closed
            }
            "font" | "weight" | "italic" => matches!(kind, K::Text(_) | K::Code(_)),
            "size" | "color" => matches!(kind, K::Text(_) | K::Code(_) | K::Math(_)),
            "theme" => matches!(kind, K::Code(_)),
            _ => false,
        }
    }

    /// Checks every set value (data-model.md). Constant names are not looked up here.
    pub fn validate(&self) -> Result<(), OpError> {
        let numbers = [
            ("stroke_width", &self.stroke_width),
            ("dash_offset", &self.dash_offset),
            ("corner_radius", &self.corner_radius),
            ("start_head_size", &self.start_head_size),
            ("end_head_size", &self.end_head_size),
            ("size", &self.size),
        ];
        for (member, value) in numbers {
            match value {
                Some(NumberRef::Literal(n)) => {
                    if let Some(reason) = number_problem(member, *n) {
                        return Err(invalid(member, reason));
                    }
                }
                Some(NumberRef::Named(name)) if name.is_empty() => {
                    return Err(OpError::missing_value(member));
                }
                _ => {}
            }
        }
        if let Some(DashRef::Literal(lengths)) = &self.dash
            && lengths.iter().any(|length| *length < Coord::ZERO)
        {
            return Err(invalid("dash", "lengths must be 0 or more"));
        }
        if let Some(Fill::Linear(gradient)) = &self.fill {
            gradient.validate()?;
        }
        if self.font.as_ref().is_some_and(|f| f.trim().is_empty()) {
            return Err(OpError::missing_value("font"));
        }
        if let Some(weight) = self.weight {
            crate::model::check_weight(f64::from(weight))?;
        }
        if let Some(theme) = &self.theme
            && !THEMES.contains(&theme.as_str())
        {
            return Err(invalid(
                "theme",
                format!("{theme} is not one of {}", THEMES.join(", ")),
            ));
        }
        Ok(())
    }

    /// Checks the properties set on an element of this kind: each must apply to it, and numbers
    /// and dashes must be literals (research R-19).
    pub fn validate_own(&self, kind: &ElementKind) -> Result<(), OpError> {
        self.validate()?;
        for name in self.set_names() {
            if !StyleProps::applies_to(name, kind, false) {
                return Err(OpError::PropertyNotOnKind(
                    name.to_string(),
                    kind.name().to_string(),
                ));
            }
        }
        let numbers = [
            ("stroke_width", &self.stroke_width),
            ("dash_offset", &self.dash_offset),
            ("corner_radius", &self.corner_radius),
            ("start_head_size", &self.start_head_size),
            ("end_head_size", &self.end_head_size),
            ("size", &self.size),
        ];
        let named = numbers
            .into_iter()
            .find(|(_, value)| matches!(value, Some(NumberRef::Named(_))))
            .map(|(member, _)| member)
            .or_else(|| matches!(self.dash, Some(DashRef::Named(_))).then_some("dash"));
        match named {
            Some(member) => Err(invalid(
                member,
                "an element takes a number here; use an expression to read a constant",
            )),
            None => Ok(()),
        }
    }

    /// The color names the properties refer to.
    pub fn color_names(&self, mut visit: impl FnMut(&str)) {
        let colors = [
            self.fill.as_ref().and_then(Fill::color),
            self.stroke_color.as_ref(),
            self.color.as_ref(),
        ];
        let stops = self.fill.as_ref().and_then(Fill::gradient).into_iter();
        let stops = stops.flat_map(Gradient::colors);
        for name in colors
            .into_iter()
            .flatten()
            .chain(stops)
            .filter_map(ColorRef::name)
        {
            visit(name);
        }
    }
}

/// A named style: the properties it sets, and the one style it takes the others from.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Style {
    pub base: Option<String>,
    pub props: StyleProps,
}

impl Style {
    pub fn new(props: StyleProps) -> Style {
        Style { base: None, props }
    }
}

/// The styles every project has, used by elements that name none (FR-008).
pub const BUILTIN_STYLES: [&str; 5] = ["shape", "line", "arrow", "text", "code"];

pub fn is_builtin(name: &str) -> bool {
    BUILTIN_STYLES.contains(&name)
}

/// The built-in style elements of this kind use; `None` for kinds without a style (R-06).
pub fn builtin_style_for(kind: &ElementKind) -> Option<&'static str> {
    Some(match kind {
        ElementKind::Rect(_) | ElementKind::Ellipse(_) => "shape",
        ElementKind::Path(path) if path.is_arrow() => "arrow",
        ElementKind::Path(path) if path.shape().is_closed() => "shape",
        ElementKind::Path(_) => "line",
        ElementKind::Text(_) => "text",
        ElementKind::Code(_) => "code",
        ElementKind::Math(_) => "text",
        ElementKind::Image(_) | ElementKind::Group(_) | ElementKind::Component(_) => return None,
    })
}

/// The fill of shapes in the editor's built-in values.
pub const BUILTIN_FILL: Color = Color::from_rgba8(0x96, 0x8a, 0xe0, 0xff);

/// The width of a line whose style gives none.
pub const BUILTIN_LINE_WIDTH: Coord = Coord::from_pixels(2);

fn pixels(value: f64) -> NumberRef {
    NumberRef::Literal(Coord::from_f64(value).expect("built-in sizes are valid coordinates"))
}

fn is_open_path(kind: &ElementKind) -> bool {
    matches!(kind, ElementKind::Path(path) if !path.shape().is_closed())
}

/// The editor's built-in values for an element of this kind: what a property is when neither the
/// element nor any style sets it. Every property is set, except two that follow from others:
/// the stroke color (the fill's) and the color of code (its theme's foreground).
pub fn builtin_values(kind: &ElementKind) -> StyleProps {
    let open = is_open_path(kind);
    let arrow = matches!(kind, ElementKind::Path(path) if path.is_arrow());
    let code = matches!(kind, ElementKind::Code(_));
    let zero = || Some(NumberRef::Literal(Coord::ZERO));
    StyleProps {
        fill: Some(if open {
            Fill::None
        } else {
            Fill::Color(BUILTIN_FILL.into())
        }),
        stroke_color: None,
        stroke_width: Some(NumberRef::Literal(if open {
            BUILTIN_LINE_WIDTH
        } else {
            Coord::ZERO
        })),
        dash: Some(DashRef::Literal(Vec::new())),
        dash_offset: zero(),
        line_cap: Some(LineCap::Flat),
        corner_radius: zero(),
        start_head: Some(HeadStyle::None),
        start_head_size: Some(NumberRef::Literal(DEFAULT_HEAD_SIZE)),
        end_head: Some(if arrow {
            HeadStyle::Triangle
        } else {
            HeadStyle::None
        }),
        end_head_size: Some(NumberRef::Literal(DEFAULT_HEAD_SIZE)),
        font: Some(
            if code {
                BUILTIN_CODE_FONT
            } else {
                BUILTIN_TEXT_FONT
            }
            .to_string(),
        ),
        size: Some(pixels(if code {
            BUILTIN_CODE_SIZE
        } else {
            BUILTIN_TEXT_SIZE
        })),
        weight: Some(BUILTIN_WEIGHT),
        italic: Some(false),
        color: (!code).then(|| BUILTIN_TEXT_COLOR.into()),
        theme: Some(BUILTIN_THEME.to_string()),
    }
}

/// The look a new project starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
}

/// The five built-in styles of a new project (FR-010).
pub fn theme_styles(theme: Theme) -> Vec<(String, Style)> {
    let black = Color::from_rgba8(0, 0, 0, 0xff);
    let (ink, paint, text, code_theme) = match theme {
        Theme::Dark => (
            BUILTIN_FILL,
            BUILTIN_FILL,
            BUILTIN_TEXT_COLOR,
            BUILTIN_THEME,
        ),
        Theme::Light => (black, black, black, "InspiredGitHub"),
    };
    let zero = || Some(NumberRef::Literal(Coord::ZERO));
    let shape = StyleProps {
        fill: Some(Fill::Color(paint.into())),
        stroke_color: Some(ink.into()),
        stroke_width: zero(),
        corner_radius: zero(),
        ..StyleProps::default()
    };
    let line = StyleProps {
        stroke_color: Some(ink.into()),
        stroke_width: Some(NumberRef::Literal(BUILTIN_LINE_WIDTH)),
        ..StyleProps::default()
    };
    let arrow = StyleProps {
        end_head: Some(HeadStyle::Triangle),
        end_head_size: Some(NumberRef::Literal(DEFAULT_HEAD_SIZE)),
        ..line.clone()
    };
    let words = |font: &str, size: f64| StyleProps {
        font: Some(font.to_string()),
        size: Some(pixels(size)),
        weight: Some(BUILTIN_WEIGHT),
        italic: Some(false),
        ..StyleProps::default()
    };
    // Code has no color of its own, so plain text in it follows the theme.
    let code = StyleProps {
        theme: Some(code_theme.to_string()),
        ..words(BUILTIN_CODE_FONT, BUILTIN_CODE_SIZE)
    };
    let text = StyleProps {
        color: Some(text.into()),
        ..words(BUILTIN_TEXT_FONT, BUILTIN_TEXT_SIZE)
    };
    [shape, line, arrow, text, code]
        .into_iter()
        .zip(BUILTIN_STYLES)
        .map(|(props, name)| (name.to_string(), Style::new(props)))
        .collect()
}

/// Why a chain of `base` styles ends before its last style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChainProblem {
    /// The styles from the first to the one that repeats.
    Cycle(Vec<String>),
    /// A style the project does not define.
    Unknown(String),
}

/// `start` and the styles it takes properties from, nearest first, stopping before a style
/// repeats or at a name the project does not define. A built-in style has no base.
pub fn chain(settings: &Settings, start: &str) -> (Vec<String>, Option<ChainProblem>) {
    let mut found: Vec<String> = Vec::new();
    let mut next = Some(start.to_string());
    while let Some(name) = next {
        if found.contains(&name) {
            found.push(name);
            let cycle = found.clone();
            found.pop();
            return (found, Some(ChainProblem::Cycle(cycle)));
        }
        let Some(style) = settings.style(&name) else {
            return (found, Some(ChainProblem::Unknown(name)));
        };
        next = (!is_builtin(&name)).then(|| style.base.clone()).flatten();
        found.push(name);
    }
    (found, None)
}

/// The styles an element with this link takes properties from, nearest first: its style's chain,
/// then the built-in style of its kind.
pub fn layers(settings: &Settings, style: Option<&str>, kind: &ElementKind) -> Vec<String> {
    let mut names = style.map_or_else(Vec::new, |name| chain(settings, name).0);
    if let Some(builtin) = builtin_style_for(kind)
        && settings.style(builtin).is_some()
        && !names.iter().any(|n| n == builtin)
    {
        names.push(builtin.to_string());
    }
    names
}

/// A style's properties with number and dash constants replaced by their values. A name that is
/// no constant of the right type, or whose value the property cannot take, is left out, so the
/// next layer decides it. Color names stay: an unknown one is drawn in the unknown color.
pub fn with_values(settings: &Settings, props: &StyleProps) -> StyleProps {
    let mut out = props.clone();
    let number = |member: &str, value: &mut Option<NumberRef>| {
        let Some(NumberRef::Named(name)) = value else {
            return;
        };
        *value = match settings.constant(name) {
            Some(ConstValue::Number(n)) => Coord::from_f64(n.to_f64())
                .ok()
                .filter(|n| number_problem(member, *n).is_none())
                .map(NumberRef::Literal),
            _ => None,
        };
    };
    number("stroke_width", &mut out.stroke_width);
    number("dash_offset", &mut out.dash_offset);
    number("corner_radius", &mut out.corner_radius);
    number("start_head_size", &mut out.start_head_size);
    number("end_head_size", &mut out.end_head_size);
    number("size", &mut out.size);
    if let Some(DashRef::Named(name)) = &out.dash {
        out.dash = match settings.constant(name) {
            Some(ConstValue::Dash(lengths)) => Some(DashRef::Literal(lengths.clone())),
            _ => None,
        };
    }
    out
}

/// The first of the styles `layers` that gives the property `member`: the one an element or a
/// style with those layers takes it from. `None` when no style does.
pub fn provider<'a>(settings: &Settings, layers: &'a [String], member: &str) -> Option<&'a str> {
    layers.iter().map(String::as_str).find(|name| {
        settings.style(name).is_some_and(|style| {
            with_values(settings, &style.props)
                .set_names()
                .contains(&member)
        })
    })
}

/// Every property of an element with this link, by FR-005: its own, then its style's chain, then
/// the built-in style of its kind, then the built-in values. Numbers and dashes are literal.
pub fn resolved_props(
    settings: &Settings,
    style: Option<&str>,
    own: &StyleProps,
    kind: &ElementKind,
) -> StyleProps {
    let mut props = own.clone();
    for name in layers(settings, style, kind) {
        if let Some(style) = settings.style(&name) {
            props = props.merge_over(&with_values(settings, &style.props));
        }
    }
    let mut props = props.merge_over(&builtin_values(kind));
    if props.stroke_color.is_none() {
        let fill = match &props.fill {
            Some(Fill::Linear(gradient)) => gradient.colors().next().cloned(),
            fill => fill.as_ref().and_then(Fill::color).cloned(),
        };
        props.stroke_color = Some(fill.unwrap_or_else(|| BUILTIN_FILL.into()));
    }
    if props.color.is_none() {
        let theme = props.theme.as_deref().unwrap_or(BUILTIN_THEME);
        props.color = Some(theme_foreground(theme).into());
    }
    props
}

/// Every property of `element`, as [`resolved_props`] gives them.
pub fn element_props(settings: &Settings, element: &Element) -> StyleProps {
    resolved_props(settings, element.style(), element.own(), element.kind())
}

fn literal(value: &Option<NumberRef>, fallback: Coord) -> Coord {
    value
        .as_ref()
        .and_then(NumberRef::literal)
        .unwrap_or(fallback)
}

/// Writes resolved properties into a kind's appearance fields. It never fails: a stroke is drawn
/// when its width is above 0, and heads only on an open path with a stroke.
pub fn materialize(kind: &mut ElementKind, props: &StyleProps) {
    let fill = match &props.fill {
        Some(Fill::Color(color)) => Some(Paint::Color(color.clone())),
        Some(Fill::Linear(gradient)) => Some(Paint::Linear(gradient.clone())),
        Some(Fill::None) | None => None,
    };
    let width = literal(&props.stroke_width, Coord::ZERO);
    let stroke = (width > Coord::ZERO).then(|| Stroke {
        color: props
            .stroke_color
            .clone()
            .unwrap_or_else(|| BUILTIN_FILL.into()),
        width,
        dash: match &props.dash {
            Some(DashRef::Literal(lengths)) => lengths.clone(),
            _ => Vec::new(),
        },
        dash_offset: literal(&props.dash_offset, Coord::ZERO),
        line_cap: props.line_cap.unwrap_or_default(),
    });
    // A closed path keeps its heads without drawing them.
    let drawn = stroke.is_some();
    if let Some((kind_fill, kind_stroke)) = kind.paint_mut() {
        (*kind_fill, *kind_stroke) = (fill, stroke);
    }
    if let Some(style) = kind.text_style_mut() {
        let fallback = TextStyle::default();
        *style = TextStyle {
            font: props.font.clone().unwrap_or(fallback.font),
            size: literal(&props.size, fallback.size),
            weight: props.weight.unwrap_or(fallback.weight),
            italic: props.italic.unwrap_or(false),
            color: props.color.clone().unwrap_or(fallback.color),
        };
    }
    match kind {
        ElementKind::Rect(rect) => {
            rect.corner_radius = literal(&props.corner_radius, Coord::ZERO);
        }
        ElementKind::Path(path) => {
            let head = |style: Option<HeadStyle>, size: &Option<NumberRef>| {
                if drawn {
                    Head {
                        style: style.unwrap_or(HeadStyle::None),
                        size: literal(size, DEFAULT_HEAD_SIZE),
                    }
                } else {
                    Head::none()
                }
            };
            path.start_head = head(props.start_head, &props.start_head_size);
            path.end_head = head(props.end_head, &props.end_head_size);
        }
        ElementKind::Code(code) => {
            code.theme = props
                .theme
                .clone()
                .unwrap_or_else(|| BUILTIN_THEME.to_string());
        }
        _ => {}
    }
}

/// The properties that give a kind the appearance it already has: all of its appearance, as an
/// element's own.
pub fn own_from_kind(kind: &ElementKind) -> StyleProps {
    let mut own = StyleProps::default();
    let number = |value: Coord| Some(NumberRef::Literal(value));
    if let Some((fill, stroke)) = kind.paint() {
        own.fill = Some(fill.cloned().into());
        match stroke {
            Some(stroke) => {
                own.stroke_color = Some(stroke.color.clone());
                own.stroke_width = number(stroke.width);
                own.dash = Some(DashRef::Literal(stroke.dash.clone()));
                own.dash_offset = number(stroke.dash_offset);
                own.line_cap = Some(stroke.line_cap);
            }
            None => own.stroke_width = number(Coord::ZERO),
        }
    }
    if let Some(style) = kind.text_style() {
        own.size = number(style.size);
        own.color = Some(style.color.clone());
        // A formula is set in the math font: of the text style it has the size and color only.
        if !matches!(kind, ElementKind::Math(_)) {
            own.font = Some(style.font.clone());
            own.weight = Some(style.weight);
            own.italic = Some(style.italic);
        }
    }
    match kind {
        ElementKind::Rect(rect) => own.corner_radius = number(rect.corner_radius),
        ElementKind::Path(path) => {
            own.start_head = Some(path.start_head.style);
            own.start_head_size = number(path.start_head.size);
            own.end_head = Some(path.end_head.style);
            own.end_head_size = number(path.end_head.size);
        }
        ElementKind::Code(code) => own.theme = Some(code.theme.clone()),
        _ => {}
    }
    own
}

/// Writes the properties set in `own` into appearance already worked out. A stroke or head that
/// is not drawn stays so. For values that change over time in a component's stored output.
pub(crate) fn overlay(kind: &mut ElementKind, own: &StyleProps) {
    let number = |value: &Option<NumberRef>, field: &mut Coord| {
        if let Some(value) = value.as_ref().and_then(NumberRef::literal) {
            *field = value;
        }
    };
    if let Some((fill, stroke)) = kind.paint_mut() {
        if let Some(own) = &own.fill {
            *fill = match own {
                Fill::None => None,
                Fill::Color(color) => Some(Paint::Color(color.clone())),
                Fill::Linear(gradient) => Some(Paint::Linear(gradient.clone())),
            };
        }
        if let Some(stroke) = stroke {
            if let Some(color) = &own.stroke_color {
                stroke.color = color.clone();
            }
            number(&own.stroke_width, &mut stroke.width);
            if let Some(DashRef::Literal(lengths)) = &own.dash {
                stroke.dash = lengths.clone();
            }
            number(&own.dash_offset, &mut stroke.dash_offset);
            if let Some(cap) = own.line_cap {
                stroke.line_cap = cap;
            }
        }
    }
    if let Some(style) = kind.text_style_mut() {
        if let Some(font) = &own.font {
            style.font = font.clone();
        }
        number(&own.size, &mut style.size);
        style.weight = own.weight.unwrap_or(style.weight);
        style.italic = own.italic.unwrap_or(style.italic);
        if let Some(color) = &own.color {
            style.color = color.clone();
        }
    }
    match kind {
        ElementKind::Rect(rect) => number(&own.corner_radius, &mut rect.corner_radius),
        ElementKind::Path(path) if path.stroke.is_some() => {
            path.start_head.style = own.start_head.unwrap_or(path.start_head.style);
            path.end_head.style = own.end_head.unwrap_or(path.end_head.style);
            number(&own.start_head_size, &mut path.start_head.size);
            number(&own.end_head_size, &mut path.end_head.size);
        }
        ElementKind::Code(code) => {
            if let Some(theme) = &own.theme {
                code.theme = theme.clone();
            }
        }
        _ => {}
    }
}

/// Brings an element's appearance, and that of everything inside it, up to date with its style
/// link and `settings`. A component's stored output over time is inside it.
pub(crate) fn materialize_tree(settings: &Settings, element: &mut Element) {
    materialize_element(settings, element);
    for child in &mut element.children {
        materialize_tree(settings, child);
    }
}

/// [`materialize_tree`] for one element without its children; a component's stored output
/// over time belongs to the component itself.
pub(crate) fn materialize_element(settings: &Settings, element: &mut Element) {
    if element.has_style() {
        let props = element_props(settings, element);
        materialize(&mut element.kind, &props);
    }
    if let ElementKind::Component(component) = &mut element.kind
        && let Some(bake) = &mut component.bake
    {
        for output in bake.outputs_mut() {
            for child in &mut output.children {
                materialize_tree(settings, child);
            }
        }
    }
}

/// A new element with its appearance already worked out, for previews and for creation outside
/// the op layer.
pub fn styled(settings: &Settings, mut element: Element) -> Element {
    materialize_tree(settings, &mut element);
    element
}

/// The width a stroke gets when something else about the stroke of an element without one is
/// set: the `line` style's, or the built-in width.
pub fn line_width(settings: &Settings) -> Coord {
    settings
        .style("line")
        .and_then(|style| with_values(settings, &style.props).stroke_width)
        .and_then(|width| width.literal())
        .filter(|width| *width > Coord::ZERO)
        .unwrap_or(BUILTIN_LINE_WIDTH)
}

/// The built-in style of new code: what code with no style properties anywhere looks like.
pub fn code_text_style() -> TextStyle {
    TextStyle {
        font: BUILTIN_CODE_FONT.to_string(),
        size: Coord::from_f64(BUILTIN_CODE_SIZE).expect("built-in sizes are valid coordinates"),
        color: theme_foreground(BUILTIN_THEME).into(),
        ..TextStyle::default()
    }
}

/// What a constant's value is called in a message.
fn constant_name(value: &ConstValue) -> &'static str {
    match value {
        ConstValue::Number(_) => "a number",
        ConstValue::Color(_) => "a color",
        ConstValue::Bool(_) => "a bool",
        ConstValue::Str(_) => "text",
        ConstValue::Point(..) => "a point",
        ConstValue::Dash(_) => "a dash pattern",
    }
}

/// Why `name` cannot be read as a constant of the `wanted` kind, if it cannot.
pub fn constant_problem(settings: &Settings, name: &str, wanted: ConstantKind) -> Option<String> {
    let Some(value) = settings.constant(name) else {
        return Some(format!("no constant \"{name}\""));
    };
    match (wanted, value) {
        (ConstantKind::Color, ConstValue::Color(_))
        | (ConstantKind::Number, ConstValue::Number(_))
        | (ConstantKind::Dash, ConstValue::Dash(_)) => None,
        (ConstantKind::Color, ConstValue::Str(_)) => Some(format!(
            "\"{name}\" is text; write a color as {{ color = \"…\" }}"
        )),
        _ => {
            let wanted = match wanted {
                ConstantKind::Color => "a color",
                ConstantKind::Number => "a number",
                ConstantKind::Dash => "a dash pattern",
            };
            Some(format!(
                "\"{name}\" is {}, not {wanted}",
                constant_name(value)
            ))
        }
    }
}

/// The constants a style's properties name: the property, the name and the kind it needs.
fn constant_uses(props: &StyleProps) -> Vec<(&'static str, &str, ConstantKind)> {
    let mut uses = Vec::new();
    let colors = [
        ("fill", props.fill.as_ref().and_then(Fill::color)),
        ("stroke_color", props.stroke_color.as_ref()),
        ("color", props.color.as_ref()),
    ];
    for (member, color) in colors {
        if let Some(name) = color.and_then(ColorRef::name) {
            uses.push((member, name, ConstantKind::Color));
        }
    }
    if let Some(Fill::Linear(gradient)) = &props.fill {
        for name in gradient.colors().filter_map(ColorRef::name) {
            uses.push(("fill", name, ConstantKind::Color));
        }
    }
    let numbers = [
        ("stroke_width", &props.stroke_width),
        ("dash_offset", &props.dash_offset),
        ("corner_radius", &props.corner_radius),
        ("start_head_size", &props.start_head_size),
        ("end_head_size", &props.end_head_size),
        ("size", &props.size),
    ];
    for (member, number) in numbers {
        if let Some(NumberRef::Named(name)) = number {
            uses.push((member, name, ConstantKind::Number));
        }
    }
    if let Some(DashRef::Named(name)) = &props.dash {
        uses.push(("dash", name, ConstantKind::Dash));
    }
    uses.sort_by_key(|(member, ..)| PROPERTIES.iter().position(|p| p == member));
    uses
}

/// Everything about the styles that cannot be used as written (FR-024): missing built-in styles,
/// bases that are unknown, cyclic or on a built-in style, and names that are no constant of the
/// needed kind. Each message names the table and key.
pub fn problems(settings: &Settings) -> Vec<String> {
    let mut found = Vec::new();
    for name in BUILTIN_STYLES {
        if settings.style(name).is_none() {
            found.push(format!(
                "styles: \"{name}\" is missing; built-in values are used"
            ));
        }
    }
    let position = |name: &str| settings.styles.iter().position(|(n, _)| n == name);
    for (name, style) in &settings.styles {
        if let Some(base) = &style.base {
            if is_builtin(name) {
                found.push(format!("styles.{name}.base: built-in styles have no base"));
            } else if settings.style(base).is_none() {
                found.push(format!("styles.{name}.base: no style \"{base}\""));
            } else if let (_, Some(ChainProblem::Cycle(cycle))) = chain(settings, name)
                && cycle.last() == Some(name)
                // Once per cycle: at its first style in file order.
                && cycle.iter().all(|other| position(other) >= position(name))
            {
                found.push(format!(
                    "styles.{name}.base: {} is a cycle",
                    cycle.join(" → ")
                ));
            }
        }
        for (member, constant, wanted) in constant_uses(&style.props) {
            if let Some(problem) = constant_problem(settings, constant, wanted) {
                found.push(format!("styles.{name}.{member}: {problem}"));
            } else if let (ConstantKind::Number, Some(ConstValue::Number(n))) =
                (wanted, settings.constant(constant))
                && let Some(reason) = Coord::from_f64(n.to_f64())
                    .ok()
                    .and_then(|n| number_problem(member, n))
            {
                found.push(format!("styles.{name}.{member}: {reason}"));
            }
        }
    }
    if let Some(name) = settings.background.name()
        && let Some(problem) = constant_problem(settings, name, ConstantKind::Color)
    {
        found.push(format!("background: {problem}"));
    }
    found
}

/// An element whose every property is set on itself, so no style is read to show it (R-14).
fn flatten_element(settings: &Settings, element: &mut Element) {
    if element.has_style() {
        let closed = matches!(&element.kind, ElementKind::Path(path) if path.shape.is_closed());
        element.own = element_props(settings, element)
            .retain(|member| StyleProps::applies_to(member, &element.kind, closed));
        element.style = None;
        materialize(&mut element.kind, &element.own);
    }
    for child in &mut element.children {
        flatten_element(settings, child);
    }
    if let ElementKind::Component(component) = &mut element.kind
        && let Some(bake) = &mut component.bake
    {
        bake.map_elements(&|element| flatten_element(settings, element));
    }
}

/// A scene as a package holds it: every element sets all its appearance itself and names no
/// style, so playing never looks one up (FR-023). It looks as it does with `settings`.
pub fn flattened(settings: &Settings, mut scene: Scene) -> Scene {
    for element in &mut scene.elements {
        flatten_element(settings, element);
    }
    scene
}
