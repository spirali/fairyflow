//! The persistent document. Fields are private to this crate, so the op layer
//! is the only way to change a document.

use crate::color::{Color, ColorRef};
use crate::component::ComponentBake;
use crate::coord::{Coord, Ratio};
use crate::eval;
use crate::expr::Expr;
use crate::ids::{
    ElementId, SceneId, SegmentId, is_valid_element_name, is_valid_member_name, is_valid_scene_name,
};
use crate::markup;
use crate::op::OpError;
use crate::path_end::{Head, PathEnd};
use crate::shape::Shape;
use crate::track::{self, Ease, Key, PropKey, Property, Track, Value, ValueType};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Starting values for new text or code elements (`[defaults.text]` and `[defaults.code]`).
/// Every key is optional; a missing one uses the built-in value. They are read only when an
/// element is created (feature 015).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StyleDefaults {
    pub font: Option<String>,
    pub size: Option<Coord>,
    pub weight: Option<u16>,
    pub italic: Option<bool>,
    pub color: Option<ColorRef>,
    /// Code only: the highlighting theme.
    pub theme: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Defaults {
    pub background: ColorRef,
    pub fill: ColorRef,
    pub stroke: Option<ColorRef>,
    pub stroke_width: Coord,
    pub corner_radius: Coord,
    pub text: StyleDefaults,
    pub code: StyleDefaults,
    /// How long a recorded transition takes, in milliseconds.
    pub transition_ms: u32,
    pub transition_ease: Ease,
}

pub const BUILTIN_TEXT_FONT: &str = "sans-serif";
pub const BUILTIN_CODE_FONT: &str = "monospace";
pub const BUILTIN_THEME: &str = "base16-ocean.dark";
pub const BUILTIN_TEXT_SIZE: f64 = 48.0;
pub const BUILTIN_CODE_SIZE: f64 = 32.0;
pub const BUILTIN_WEIGHT: u16 = 400;
pub const BUILTIN_TEXT_COLOR: Color = Color::from_rgba8(0xff, 0xff, 0xff, 0xff);

/// The foreground color of a built-in highlighting theme, which plain-text code is drawn in
/// unless it has its own color. Unknown themes fall back to the built-in theme, as rendering does.
/// The raster crate's tests check this table against syntect.
pub fn theme_foreground(theme: &str) -> Color {
    match theme {
        "InspiredGitHub" => Color::from_rgba8(0x32, 0x32, 0x32, 0xff),
        "Solarized (dark)" => Color::from_rgba8(0x83, 0x94, 0x96, 0xff),
        "Solarized (light)" => Color::from_rgba8(0x65, 0x7b, 0x83, 0xff),
        "base16-eighties.dark" => Color::from_rgba8(0xd3, 0xd0, 0xc8, 0xff),
        "base16-mocha.dark" => Color::from_rgba8(0xd0, 0xc8, 0xc6, 0xff),
        "base16-ocean.light" => Color::from_rgba8(0x4f, 0x5b, 0x66, 0xff),
        _ => Color::from_rgba8(0xc0, 0xc5, 0xce, 0xff),
    }
}

/// The built-in highlighting themes, by name.
pub const THEMES: [&str; 7] = [
    "InspiredGitHub",
    "Solarized (dark)",
    "Solarized (light)",
    "base16-eighties.dark",
    "base16-mocha.dark",
    "base16-ocean.dark",
    "base16-ocean.light",
];

impl Default for Defaults {
    fn default() -> Defaults {
        Defaults {
            background: Color::from_rgba8(0x14, 0x15, 0x1f, 0xff).into(),
            fill: Color::from_rgba8(0x96, 0x8a, 0xe0, 0xff).into(),
            stroke: None,
            stroke_width: Coord::ZERO,
            corner_radius: Coord::ZERO,
            text: StyleDefaults::default(),
            code: StyleDefaults::default(),
            transition_ms: 500,
            transition_ease: Ease::EaseInOut,
        }
    }
}

impl Defaults {
    /// A new project's defaults for a dark slide: the built-in ones, with white text.
    pub fn dark() -> Defaults {
        let mut defaults = Defaults::default();
        defaults.text.color = Some(BUILTIN_TEXT_COLOR.into());
        defaults
    }

    /// A new project's defaults for a light slide: white, with black shapes, outlines and text,
    /// and code highlighting meant for a light background.
    pub fn light() -> Defaults {
        let black = Color::from_rgba8(0, 0, 0, 0xff);
        let mut defaults = Defaults {
            background: Color::from_rgba8(0xff, 0xff, 0xff, 0xff).into(),
            fill: black.into(),
            stroke: Some(black.into()),
            ..Defaults::default()
        };
        defaults.text.color = Some(black.into());
        defaults.code.theme = Some("InspiredGitHub".to_string());
        defaults
    }

    /// The complete style a new text gets: `[defaults.text]` over the built-in values.
    pub fn text_style(&self) -> TextStyle {
        let d = &self.text;
        TextStyle {
            font: d
                .font
                .clone()
                .unwrap_or_else(|| BUILTIN_TEXT_FONT.to_string()),
            size: d.size.unwrap_or_else(|| coord(BUILTIN_TEXT_SIZE)),
            weight: d.weight.unwrap_or(BUILTIN_WEIGHT),
            italic: d.italic.unwrap_or(false),
            color: d.color.clone().unwrap_or(BUILTIN_TEXT_COLOR.into()),
        }
    }

    /// The complete style and theme new code gets: `[defaults.code]` over the built-in values.
    /// Without a configured color, plain-text code uses the theme's foreground.
    pub fn code_style(&self) -> (TextStyle, String) {
        let d = &self.code;
        let theme = d.theme.clone().unwrap_or_else(|| BUILTIN_THEME.to_string());
        let style = TextStyle {
            font: d
                .font
                .clone()
                .unwrap_or_else(|| BUILTIN_CODE_FONT.to_string()),
            size: d.size.unwrap_or_else(|| coord(BUILTIN_CODE_SIZE)),
            weight: d.weight.unwrap_or(BUILTIN_WEIGHT),
            italic: d.italic.unwrap_or(false),
            color: d
                .color
                .clone()
                .unwrap_or_else(|| theme_foreground(&theme).into()),
        };
        (style, theme)
    }
}

fn coord(value: f64) -> Coord {
    Coord::from_f64(value).expect("built-in sizes are valid coordinates")
}

/// Font folders and generic-family aliases (`[defaults.fonts]`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FontSettings {
    /// Folders to load fonts from, relative to the project or absolute.
    pub paths: Vec<String>,
    /// Generic family name (such as `monospace`) to a concrete family.
    pub aliases: BTreeMap<String, String>,
}

/// The generic family names an alias may define.
pub const GENERIC_FAMILIES: [&str; 13] = [
    "serif",
    "sans-serif",
    "monospace",
    "cursive",
    "fantasy",
    "system-ui",
    "ui-serif",
    "ui-sans-serif",
    "ui-monospace",
    "ui-rounded",
    "emoji",
    "math",
    "fangsong",
];

/// A file extension as the editors setting keys it: lower case, without the
/// dot. `None` for text that is not an extension.
pub fn normalize_extension(text: &str) -> Option<String> {
    let extension = text.trim().trim_start_matches('.').to_lowercase();
    let valid = !extension.is_empty()
        && extension
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    valid.then_some(extension)
}

/// Project-wide values stored in the manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub resolution: (u32, u32),
    pub defaults: Defaults,
    pub fonts: FontSettings,
    /// The project colors (`[colors]`), in file order.
    pub colors: Vec<(String, Color)>,
    /// The project constants (`[constants]`), in file order. Expressions read them by name.
    pub constants: Vec<(String, ConstValue)>,
    /// The program for each file extension, lower case without the dot, as a
    /// program and its arguments. Extensions not listed use the defaults.
    pub editors: std::collections::BTreeMap<String, Vec<String>>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            resolution: (1920, 1080),
            defaults: Defaults::default(),
            fonts: FontSettings::default(),
            colors: Vec::new(),
            constants: Vec::new(),
            editors: Default::default(),
        }
    }
}

/// A value in `[constants]`: the type is inferred from how it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConstValue {
    Number(Ratio),
    Color(Color),
    Bool(bool),
    Str(String),
    Point(Coord, Coord),
}

impl ConstValue {
    /// The same value as a keyable `Value`.
    pub fn to_value(&self) -> Value {
        match self {
            ConstValue::Number(n) => Value::Number(*n),
            ConstValue::Color(c) => Value::Color(ColorRef::Literal(*c)),
            ConstValue::Bool(b) => Value::Bool(*b),
            ConstValue::Str(s) => Value::Str(s.clone()),
            ConstValue::Point(x, y) => Value::Point(*x, *y),
        }
    }
}

/// Drawn for a color name the project does not define, so the mistake is visible.
pub const UNKNOWN_COLOR: Color = Color::from_rgba8(0xff, 0x00, 0xff, 0xff);

impl Settings {
    /// The concrete color of `color`; an undefined name gives [`UNKNOWN_COLOR`].
    pub fn resolve(&self, color: &ColorRef) -> Color {
        color.resolve(&self.colors).unwrap_or(UNKNOWN_COLOR)
    }

    /// Whether `color` is a literal or names a defined project color.
    pub fn defines(&self, color: &ColorRef) -> bool {
        color.resolve(&self.colors).is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stroke {
    pub color: ColorRef,
    pub width: Coord,
}

/// Generates read-only accessors for fields that are `Copy`.
macro_rules! getters {
    ($type:ident { $($field:ident : $value:ty),* $(,)? }) => {
        impl $type {
            $(pub fn $field(&self) -> $value { self.$field })*
        }
    };
}

fn stroke_is_valid(stroke: Option<&Stroke>) -> bool {
    stroke.is_none_or(|s| s.width > Coord::ZERO)
}

fn check(valid: bool) -> Result<(), OpError> {
    if valid {
        Ok(())
    } else {
        Err(OpError::InvalidGeometry)
    }
}

fn is_zero_coord(value: &Coord) -> bool {
    *value == Coord::ZERO
}

fn size_is_valid(value: Coord) -> bool {
    value > Coord::ZERO
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub(crate) w: Coord,
    pub(crate) h: Coord,
    /// Absent means no fill, as for ellipses (feature 012, FR-022).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) fill: Option<ColorRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) stroke: Option<Stroke>,
    pub(crate) corner_radius: Coord,
}

getters!(Rect {
    w: Coord,
    h: Coord,
    corner_radius: Coord
});

impl Rect {
    /// The same rectangle with another size.
    pub fn with_size(mut self, (w, h): (Coord, Coord)) -> Rect {
        self.w = w;
        self.h = h;
        self
    }

    pub fn fill(&self) -> Option<&ColorRef> {
        self.fill.as_ref()
    }
    pub fn stroke(&self) -> Option<&Stroke> {
        self.stroke.as_ref()
    }
}

impl Rect {
    pub fn new(
        (w, h): (Coord, Coord),
        fill: impl Into<Option<ColorRef>>,
        stroke: Option<Stroke>,
        corner_radius: Coord,
    ) -> Rect {
        Rect {
            w,
            h,
            fill: fill.into(),
            stroke,
            corner_radius,
        }
    }

    pub(crate) fn validate(&self) -> Result<(), OpError> {
        check(
            size_is_valid(self.w)
                && size_is_valid(self.h)
                && self.corner_radius >= Coord::ZERO
                && stroke_is_valid(self.stroke.as_ref()),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ellipse {
    pub(crate) w: Coord,
    pub(crate) h: Coord,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) fill: Option<ColorRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) stroke: Option<Stroke>,
}

getters!(Ellipse { w: Coord, h: Coord });

impl Ellipse {
    pub fn new(
        (w, h): (Coord, Coord),
        fill: impl Into<Option<ColorRef>>,
        stroke: Option<Stroke>,
    ) -> Ellipse {
        Ellipse {
            w,
            h,
            fill: fill.into(),
            stroke,
        }
    }

    /// The same ellipse with another size.
    pub fn with_size(mut self, (w, h): (Coord, Coord)) -> Ellipse {
        self.w = w;
        self.h = h;
        self
    }

    pub fn fill(&self) -> Option<&ColorRef> {
        self.fill.as_ref()
    }
    pub fn stroke(&self) -> Option<&Stroke> {
        self.stroke.as_ref()
    }

    fn validate(&self) -> Result<(), OpError> {
        check(
            size_is_valid(self.w) && size_is_valid(self.h) && stroke_is_valid(self.stroke.as_ref()),
        )
    }
}

/// The style of a whole text or code element, beneath any markup spans. Every field is concrete:
/// a new element copies it from the project defaults once, when it is created (feature 015).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TextStyle {
    pub font: String,
    pub size: Coord,
    /// 1 to 1000, as markup's `weight`.
    pub weight: u16,
    pub italic: bool,
    pub color: ColorRef,
}

impl TextStyle {
    /// The built-in style of new text, without any project defaults.
    pub fn builtin_text() -> TextStyle {
        Defaults::default().text_style()
    }

    /// The built-in style of new code, without any project defaults.
    pub fn builtin_code() -> TextStyle {
        Defaults::default().code_style().0
    }

    fn validate(&self) -> Result<(), OpError> {
        check(
            !self.font.trim().is_empty()
                && self.size > Coord::ZERO
                && (1..=1000).contains(&self.weight),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Text {
    pub(crate) markup: String,
    pub(crate) font: String,
    pub(crate) size: Coord,
    pub(crate) weight: u16,
    pub(crate) italic: bool,
    pub(crate) color: ColorRef,
    /// Whether `<text …>` runs are read (the default). Off, the markup is plain text with
    /// `«name:…»` tags only. Stored only when `false` (feature 022).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub(crate) rich: bool,
}

impl Text {
    pub fn new(markup: impl Into<String>, style: TextStyle) -> Text {
        Text {
            markup: markup.into(),
            font: style.font,
            size: style.size,
            weight: style.weight,
            italic: style.italic,
            color: style.color,
            rich: true,
        }
    }

    /// Whether `<text …>` runs in the markup are read.
    pub fn rich(&self) -> bool {
        self.rich
    }

    pub fn with_rich(mut self, rich: bool) -> Text {
        self.rich = rich;
        self
    }

    /// The markup as parsed in this element's mode: with runs when rich, else tags only.
    pub fn parsed(&self) -> Result<markup::Parsed, markup::MarkupError> {
        if self.rich {
            markup::parse_text(&self.markup)
        } else {
            markup::parse_code(&self.markup, false)
        }
    }

    pub fn markup(&self) -> &str {
        &self.markup
    }
    pub fn font(&self) -> &str {
        &self.font
    }
    pub fn size(&self) -> Coord {
        self.size
    }
    pub fn weight(&self) -> u16 {
        self.weight
    }
    pub fn italic(&self) -> bool {
        self.italic
    }
    pub fn color(&self) -> &ColorRef {
        &self.color
    }
    pub fn style(&self) -> TextStyle {
        TextStyle {
            font: self.font.clone(),
            size: self.size,
            weight: self.weight,
            italic: self.italic,
            color: self.color.clone(),
        }
    }

    /// The same text with other markup and the same style.
    pub fn with_markup(&self, markup: impl Into<String>) -> Text {
        Text::new(markup, self.style()).with_rich(self.rich)
    }

    fn validate(&self) -> Result<(), OpError> {
        self.style().validate()?;
        self.parsed().map(|_| ()).map_err(OpError::InvalidMarkup)?;
        // Functions run only for bound properties and variables, which are baked (feature 021,
        // FR-011a). Code is not checked: its braces are source text, not substitutions.
        let mut calls = false;
        markup::substitute(&self.markup, true, &mut |expression, _| {
            if let Ok(ast) = crate::expr::parse_ast(expression) {
                calls |= crate::expr::has_external_calls(&ast);
            }
            None
        });
        if calls {
            return Err(OpError::InvalidBinding(
                "Python functions can only be used in property and variable expressions"
                    .to_string(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Code {
    pub(crate) source: String,
    pub(crate) language: String,
    pub(crate) theme: String,
    pub(crate) font: String,
    pub(crate) size: Coord,
    pub(crate) weight: u16,
    pub(crate) italic: bool,
    pub(crate) color: ColorRef,
    /// Whether `<text …>` runs in the source are read, over the highlighting. Stored only
    /// when `true` (feature 022).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) rich: bool,
}

impl Code {
    pub fn new(
        source: impl Into<String>,
        language: impl Into<String>,
        theme: impl Into<String>,
        style: TextStyle,
    ) -> Code {
        Code {
            source: source.into(),
            language: language.into(),
            theme: theme.into(),
            font: style.font,
            size: style.size,
            weight: style.weight,
            italic: style.italic,
            color: style.color,
            rich: false,
        }
    }

    /// Whether `<text …>` runs in the source are read.
    pub fn rich(&self) -> bool {
        self.rich
    }

    pub fn with_rich(mut self, rich: bool) -> Code {
        self.rich = rich;
        self
    }

    /// The source as parsed in this element's mode.
    pub fn parsed(&self) -> Result<markup::Parsed, markup::MarkupError> {
        markup::parse_code(&self.source, self.rich)
    }

    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn language(&self) -> &str {
        &self.language
    }
    pub fn theme(&self) -> &str {
        &self.theme
    }
    pub fn font(&self) -> &str {
        &self.font
    }
    pub fn size(&self) -> Coord {
        self.size
    }
    pub fn weight(&self) -> u16 {
        self.weight
    }
    pub fn italic(&self) -> bool {
        self.italic
    }
    pub fn color(&self) -> &ColorRef {
        &self.color
    }
    pub fn style(&self) -> TextStyle {
        TextStyle {
            font: self.font.clone(),
            size: self.size,
            weight: self.weight,
            italic: self.italic,
            color: self.color.clone(),
        }
    }

    /// The same code element with other source and the same language, theme and style.
    pub fn with_source(&self, source: impl Into<String>) -> Code {
        Code::new(
            source,
            self.language.clone(),
            self.theme.clone(),
            self.style(),
        )
        .with_rich(self.rich)
    }

    fn validate(&self) -> Result<(), OpError> {
        self.style().validate()?;
        check(!self.theme.trim().is_empty())?;
        self.parsed().map(|_| ()).map_err(OpError::InvalidMarkup)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Image {
    pub(crate) path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) w: Option<Coord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) h: Option<Coord>,
    /// Fill the `w`×`h` box exactly, distorting the image. Stored only when `true`; `false`
    /// keeps the proportions and draws the image as large as fits, centered.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) stretch: bool,
}

getters!(Image { w: Option<Coord>, h: Option<Coord> });

impl Image {
    pub fn new(path: impl Into<String>, w: Option<Coord>, h: Option<Coord>) -> Image {
        Image {
            path: path.into(),
            w,
            h,
            stretch: false,
        }
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    /// Whether the image fills its box exactly instead of keeping its proportions.
    pub fn stretch(&self) -> bool {
        self.stretch
    }

    /// The same image with other sizes; `None` is automatic.
    pub fn with_size(mut self, w: Option<Coord>, h: Option<Coord>) -> Image {
        self.w = w;
        self.h = h;
        self
    }

    pub fn with_stretch(mut self, stretch: bool) -> Image {
        self.stretch = stretch;
        self
    }

    fn validate(&self) -> Result<(), OpError> {
        check(
            self.w.is_none_or(size_is_valid)
                && self.h.is_none_or(size_is_valid)
                && !self.path.is_empty(),
        )
    }
}

/// The axis a group lays its children out along, if it lays them out at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Row,
    Column,
}

fn center_align() -> (Ratio, Ratio) {
    let half = Ratio::from_ten_thousandths(5_000);
    (half, half)
}

fn is_center_align(align: &(Ratio, Ratio)) -> bool {
    *align == center_align()
}

fn is_true(value: &bool) -> bool {
    *value
}

fn yes() -> bool {
    true
}

/// A group: the one container kind. Without a direction it places its children freely; with one
/// it lays them out in a row or a column. Its transform is on the element, as for every kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) direction: Option<Direction>,
    /// Where content goes inside the content box, as fractions: 0 is the left or top edge, 1 the
    /// right or bottom edge.
    #[serde(default = "center_align", skip_serializing_if = "is_center_align")]
    pub(crate) align: (Ratio, Ratio),
    #[serde(default, skip_serializing_if = "is_zero_coord")]
    pub(crate) gap: Coord,
    /// With a direction: keep room for children outside their lifetime.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub(crate) reserve: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) w: Option<Coord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) h: Option<Coord>,
    #[serde(default, skip_serializing_if = "is_zero_coord")]
    pub(crate) padding: Coord,
}

impl Default for Group {
    fn default() -> Group {
        Group {
            direction: None,
            align: center_align(),
            gap: Coord::ZERO,
            reserve: true,
            w: None,
            h: None,
            padding: Coord::ZERO,
        }
    }
}

getters!(Group {
    direction: Option<Direction>,
    align: (Ratio, Ratio),
    gap: Coord,
    reserve: bool,
    w: Option<Coord>,
    h: Option<Coord>,
    padding: Coord
});

impl Group {
    /// A row or a column, as stacks were: `align` is the cross-axis fraction.
    pub fn run(direction: Direction, cross: Ratio, gap: Coord, reserve: bool) -> Group {
        let half = Ratio::from_ten_thousandths(5_000);
        Group {
            direction: Some(direction),
            align: match direction {
                Direction::Column => (cross, half),
                Direction::Row => (half, cross),
            },
            gap,
            reserve,
            ..Group::default()
        }
    }

    pub fn with_direction(mut self, direction: Option<Direction>) -> Group {
        self.direction = direction;
        self
    }

    pub fn with_align(mut self, align: (Ratio, Ratio)) -> Group {
        self.align = align;
        self
    }

    pub fn with_size(mut self, w: Option<Coord>, h: Option<Coord>) -> Group {
        self.w = w;
        self.h = h;
        self
    }

    pub fn with_padding(mut self, padding: Coord) -> Group {
        self.padding = padding;
        self
    }

    /// The fraction across the run's axis, for a row or a column.
    pub fn cross_align(&self) -> Ratio {
        match self.direction {
            Some(Direction::Row) => self.align.1,
            _ => self.align.0,
        }
    }

    fn validate(&self) -> Result<(), OpError> {
        check(
            self.gap >= Coord::ZERO
                && self.padding >= Coord::ZERO
                && self.w.is_none_or(size_is_valid)
                && self.h.is_none_or(size_is_valid),
        )
    }
}

/// The point of an element's box that `x` and `y` place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Origin {
    /// Fractions of the box: `(0, 0)` is the top left, `(0.5, 0.5)` the center.
    Fraction(Ratio, Ratio),
    /// An open path's start node.
    Start,
}

impl Origin {
    pub const TOP_LEFT: Origin = Origin::Fraction(Ratio::ZERO, Ratio::ZERO);
}

impl Serialize for Origin {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Origin::Fraction(x, y) => (x, y).serialize(serializer),
            Origin::Start => serializer.serialize_str("start"),
        }
    }
}

impl<'de> Deserialize<'de> for Origin {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Origin, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Wire {
            Fraction(Ratio, Ratio),
            Word(String),
        }
        match Wire::deserialize(deserializer)? {
            Wire::Fraction(x, y) => Ok(Origin::Fraction(x, y)),
            Wire::Word(word) if word == "start" => Ok(Origin::Start),
            Wire::Word(word) => Err(serde::de::Error::custom(format!(
                "origin must be [fx, fy] or \"start\", not \"{word}\""
            ))),
        }
    }
}

fn half_pivot() -> (Ratio, Ratio) {
    center_align()
}

fn is_half_pivot(pivot: &(Ratio, Ratio)) -> bool {
    *pivot == half_pivot()
}

/// How an element is scaled, turned and faded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transform {
    pub(crate) scale_x: Ratio,
    pub(crate) scale_y: Ratio,
    /// In degrees, to two decimals.
    pub(crate) rotation: Coord,
    pub(crate) opacity: Ratio,
    /// What `x` and `y` place. `None` is the default for the kind: the start node of a path
    /// with an end, the top left of anything else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) origin: Option<Origin>,
    /// The point scale and rotation turn about, as fractions of the element's box.
    #[serde(default = "half_pivot", skip_serializing_if = "is_half_pivot")]
    pub(crate) pivot: (Ratio, Ratio),
}

getters!(Transform {
    scale_x: Ratio,
    scale_y: Ratio,
    rotation: Coord,
    opacity: Ratio
});

impl Default for Transform {
    fn default() -> Transform {
        Transform::identity()
    }
}

impl Transform {
    pub fn new(scale_x: Ratio, scale_y: Ratio, rotation: Coord, opacity: Ratio) -> Transform {
        Transform {
            scale_x,
            scale_y,
            rotation,
            opacity,
            origin: None,
            pivot: half_pivot(),
        }
    }

    /// The pivot as fractions of the box; `(0.5, 0.5)` unless set.
    pub fn pivot(&self) -> (Ratio, Ratio) {
        self.pivot
    }

    pub fn with_pivot(mut self, pivot: (Ratio, Ratio)) -> Transform {
        self.pivot = pivot;
        self
    }

    /// What `x` and `y` place, if the element says; otherwise it is the kind's default.
    pub fn origin(&self) -> Option<Origin> {
        self.origin
    }

    pub fn with_origin(mut self, origin: Option<Origin>) -> Transform {
        self.origin = origin;
        self
    }

    pub fn identity() -> Transform {
        Transform::new(Ratio::ONE, Ratio::ONE, Coord::ZERO, Ratio::ONE)
    }

    /// Whether it neither scales nor rotates.
    pub fn is_unscaled_and_unrotated(&self) -> bool {
        self.scale_x == Ratio::ONE && self.scale_y == Ratio::ONE && self.rotation == Coord::ZERO
    }

    pub(crate) fn validate(&self) -> Result<(), OpError> {
        check(
            self.scale_x > Ratio::ZERO
                && self.scale_y > Ratio::ZERO
                && (Ratio::ZERO..=Ratio::ONE).contains(&self.opacity),
        )
    }
}

/// The span between two cues, or a scene's start or end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Segment {
    pub(crate) id: SegmentId,
    /// The name of the cue closing this segment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) cue: Option<String>,
    /// A length of its own, in milliseconds, so it can end after its latest key (a pause).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) min_ms: Option<u32>,
}

impl Segment {
    pub fn new(id: SegmentId, cue: Option<String>) -> Segment {
        Segment {
            id,
            cue,
            min_ms: None,
        }
    }

    /// The segment with a length of its own.
    pub fn with_min_ms(mut self, min_ms: Option<u32>) -> Segment {
        self.min_ms = min_ms;
        self
    }

    pub fn min_ms(&self) -> Option<u32> {
        self.min_ms
    }

    pub fn id(&self) -> &SegmentId {
        &self.id
    }
    pub fn cue(&self) -> Option<&str> {
        self.cue.as_deref()
    }
}

/// The segments an element exists in. An open end reaches the scene's edge.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lifetime {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<SegmentId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<SegmentId>,
}

impl Lifetime {
    pub fn is_always(&self) -> bool {
        self.from.is_none() && self.to.is_none()
    }
}

/// A Bézier path: the one element kind for lines, arrows and free shapes (feature 012). Its
/// nodes are in the element's own coordinates. An open path may have a head at each end. A path
/// with `end` set is *pinned*: its body is mapped between its start and its end by the
/// similarity that takes the stored first and last nodes onto them (research R-02).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Path {
    pub(crate) shape: Shape,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) fill: Option<ColorRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) stroke: Option<Stroke>,
    #[serde(default, skip_serializing_if = "Head::is_default")]
    pub(crate) start_head: Head,
    #[serde(default, skip_serializing_if = "Head::is_default")]
    pub(crate) end_head: Head,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) end: Option<PathEnd>,
}

impl Path {
    pub fn new(shape: Shape, fill: impl Into<Option<ColorRef>>, stroke: Option<Stroke>) -> Path {
        Path {
            shape,
            fill: fill.into(),
            stroke,
            start_head: Head::none(),
            end_head: Head::none(),
            end: None,
        }
    }

    /// A two-node path from the origin to `(dx, dy)`, as the line tool and `Line()` make.
    pub fn line((dx, dy): (Coord, Coord), stroke: Stroke) -> Path {
        let shape = Shape::new(
            vec![
                crate::shape::Node::corner(Coord::ZERO, Coord::ZERO),
                crate::shape::Node::corner(dx, dy),
            ],
            false,
        );
        Path::new(shape, None::<ColorRef>, Some(stroke))
    }

    /// A pinned path with heads, as the arrow tool and `Arrow()` make: `body` in the chord
    /// frame, its start at the element's placement and its end at `end`.
    pub fn arrow(
        end: PathEnd,
        body: Shape,
        stroke: Stroke,
        start_head: Head,
        end_head: Head,
    ) -> Path {
        Path {
            start_head,
            end_head,
            end: Some(end),
            ..Path::new(body, None::<ColorRef>, Some(stroke))
        }
    }

    pub fn with_heads(mut self, start: Head, end: Head) -> Path {
        self.start_head = start;
        self.end_head = end;
        self
    }

    pub fn with_end(mut self, end: Option<PathEnd>) -> Path {
        self.end = end;
        self
    }

    pub fn start_head(&self) -> Head {
        self.start_head
    }
    pub fn end_head(&self) -> Head {
        self.end_head
    }
    pub fn end(&self) -> Option<&PathEnd> {
        self.end.as_ref()
    }
    pub fn set_end(&mut self, end: Option<PathEnd>) {
        self.end = end;
    }
    pub fn set_shape(&mut self, shape: Shape) {
        self.shape = shape;
    }

    /// Whether the body is mapped between a start and an end (research R-02).
    pub fn is_pinned(&self) -> bool {
        self.end.is_some()
    }

    /// Whether any head is drawn: only open paths draw them.
    pub fn shows_heads(&self) -> bool {
        !self.shape.is_closed() && (self.start_head.is_shown() || self.end_head.is_shown())
    }

    pub fn shape(&self) -> &Shape {
        &self.shape
    }
    pub fn fill(&self) -> Option<&ColorRef> {
        self.fill.as_ref()
    }
    pub fn stroke(&self) -> Option<&Stroke> {
        self.stroke.as_ref()
    }

    fn validate(&self) -> Result<(), OpError> {
        self.shape.validate()?;
        check(
            stroke_is_valid(self.stroke.as_ref())
                && self.start_head.size > Coord::ZERO
                && self.end_head.size > Coord::ZERO,
        )?;
        let heads = self.start_head.is_shown() || self.end_head.is_shown();
        if heads && self.stroke.is_none() {
            return Err(OpError::HeadsNeedStroke);
        }
        if self.end.is_some() {
            let nodes = self.shape.nodes();
            let (first, last) = (&nodes[0], &nodes[nodes.len() - 1]);
            if self.shape.is_closed() || (first.x(), first.y()) == (last.x(), last.y()) {
                return Err(OpError::InvalidGeometry);
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ElementKind {
    Rect(Rect),
    Ellipse(Ellipse),
    Text(Text),
    Code(Code),
    Image(Image),
    Group(Group),
    Path(Path),
    Component(Component),
}

impl ElementKind {
    pub fn name(&self) -> &'static str {
        match self {
            ElementKind::Rect(_) => "rect",
            ElementKind::Ellipse(_) => "ellipse",
            ElementKind::Text(_) => "text",
            ElementKind::Code(_) => "code",
            ElementKind::Image(_) => "image",
            ElementKind::Group(_) => "group",
            ElementKind::Path(_) => "path",
            ElementKind::Component(_) => "component",
        }
    }

    /// The prefix of IDs given to elements of this kind.
    pub fn id_prefix(&self) -> &'static str {
        match self {
            ElementKind::Image(_) => "img",
            ElementKind::Group(group) => match group.direction {
                Some(Direction::Row) => "row",
                Some(Direction::Column) => "column",
                None => "group",
            },
            other => other.name(),
        }
    }

    /// Whether this is a group with a direction, which lays out its children.
    pub fn lays_out(&self) -> bool {
        matches!(
            self,
            ElementKind::Group(Group {
                direction: Some(_),
                ..
            })
        )
    }

    pub fn can_have_children(&self) -> bool {
        matches!(self, ElementKind::Group(_) | ElementKind::Component(_))
    }

    pub(crate) fn validate(&self) -> Result<(), OpError> {
        match self {
            ElementKind::Rect(kind) => kind.validate(),
            ElementKind::Ellipse(kind) => kind.validate(),
            ElementKind::Text(kind) => kind.validate(),
            ElementKind::Code(kind) => kind.validate(),
            ElementKind::Image(kind) => kind.validate(),
            ElementKind::Group(kind) => kind.validate(),
            ElementKind::Path(kind) => kind.validate(),
            ElementKind::Component(kind) => kind.validate(),
        }
    }
}

/// A programmable component (feature 023): a box, ordered parameters and the generator's stored
/// output. The output is the element's `children`; an animated component also has a bake.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Component {
    pub generator: String,
    pub w: Coord,
    pub h: Coord,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<Port>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bake: Option<ComponentBake>,
}

impl Component {
    fn validate(&self) -> Result<(), OpError> {
        if !is_valid_element_name(&self.generator) {
            return Err(OpError::InvalidName(self.generator.clone()));
        }
        check(self.w > Coord::ZERO && self.h > Coord::ZERO)
    }

    /// The rules that need the component's own element: names, nesting and ports.
    fn validate_inside(&self, element: &Element) -> Result<(), OpError> {
        let mut names = HashSet::new();
        for param in &self.params {
            if !is_valid_member_name(&param.name)
                || !names.insert(param.name.as_str())
                || element.children.iter().any(|c| c.name == param.name)
            {
                return Err(OpError::InvalidName(param.name.clone()));
            }
        }
        for port in &self.ports {
            if !is_valid_member_name(&port.name) || !names.insert(port.name.as_str()) {
                return Err(OpError::InvalidName(port.name.clone()));
            }
            if let PortAt::Anchor { child, .. } = &port.at {
                let mut level: &[Element] = &element.children;
                let mut found = !child.is_empty();
                for step in child {
                    match level.iter().find(|c| &c.name == step) {
                        Some(next) => level = &next.children,
                        None => {
                            found = false;
                            break;
                        }
                    }
                }
                if !found {
                    return Err(OpError::InvalidBinding(format!(
                        "port {} names a child that does not exist",
                        port.name
                    )));
                }
            }
        }
        let mut nested = false;
        for child in &element.children {
            child.walk(&mut |e| nested |= matches!(e.kind, ElementKind::Component(_)));
        }
        if nested {
            return Err(OpError::NestedComponent);
        }
        Ok(())
    }

    pub fn new(generator: impl Into<String>, w: Coord, h: Coord) -> Component {
        Component {
            generator: generator.into(),
            w,
            h,
            params: Vec::new(),
            ports: Vec::new(),
            bake: None,
        }
    }

    pub fn param(&self, name: &str) -> Option<&Param> {
        self.params.iter().find(|p| p.name == name)
    }
}

/// What a parameter holds. Lists hold values of one scalar type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParamType {
    Number,
    Bool,
    #[serde(rename = "string")]
    Str,
    Color,
    Point,
    List(VarType),
}

impl ParamType {
    pub fn name(self) -> String {
        match self {
            ParamType::Number => "number".to_string(),
            ParamType::Bool => "bool".to_string(),
            ParamType::Str => "string".to_string(),
            ParamType::Color => "color".to_string(),
            ParamType::Point => "point".to_string(),
            ParamType::List(item) => format!("list of {}", item.name()),
        }
    }

    /// The scalar type, or none for a list.
    pub fn scalar(self) -> Option<VarType> {
        match self {
            ParamType::Number => Some(VarType::Number),
            ParamType::Bool => Some(VarType::Bool),
            ParamType::Str => Some(VarType::Str),
            ParamType::Color => Some(VarType::Color),
            ParamType::Point => Some(VarType::Point),
            ParamType::List(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParamValue {
    Scalar(VarValue),
    List(Vec<Value>),
}

/// A named, typed input of a component. Scalars are constant, keyed or bound as variables are
/// (feature 017); a list is constant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    pub name: String,
    pub ty: ParamType,
    pub value: ParamValue,
}

impl Param {
    pub fn constant(name: impl Into<String>, ty: VarType, value: Value) -> Param {
        let ty = match ty {
            VarType::Number => ParamType::Number,
            VarType::Bool => ParamType::Bool,
            VarType::Str => ParamType::Str,
            VarType::Color => ParamType::Color,
            VarType::Point => ParamType::Point,
        };
        Param {
            name: name.into(),
            ty,
            value: ParamValue::Scalar(VarValue::Const(value)),
        }
    }

    pub fn list(name: impl Into<String>, item: VarType, values: Vec<Value>) -> Param {
        Param {
            name: name.into(),
            ty: ParamType::List(item),
            value: ParamValue::List(values),
        }
    }

    pub(crate) fn validate(&self, order: &track::SegmentOrder<'_>) -> Result<(), OpError> {
        match (&self.ty, &self.value) {
            (ParamType::List(item), ParamValue::List(values)) => {
                if values.iter().all(|v| item.accepts(v)) {
                    Ok(())
                } else {
                    Err(OpError::InvalidKey(format!("parameter {}", self.name)))
                }
            }
            (ParamType::List(_), ParamValue::Scalar(_)) => Err(OpError::InvalidBinding(
                "A list parameter is constant".to_string(),
            )),
            (ty, ParamValue::Scalar(value)) => match ty.scalar() {
                Some(ty) => Variable {
                    ty,
                    value: value.clone(),
                }
                .validate(order),
                None => Err(OpError::InvalidKey(format!("parameter {}", self.name))),
            },
            (_, ParamValue::List(_)) => Err(OpError::InvalidBinding(
                "A list parameter is constant".to_string(),
            )),
        }
    }
}

#[derive(Serialize)]
#[serde(untagged)]
enum ParamValueOut<'a> {
    One(&'a Value),
    Many(&'a [Value]),
}

#[derive(Serialize)]
struct ParamOut<'a> {
    name: &'a str,
    #[serde(rename = "type")]
    ty: ParamType,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<ParamValueOut<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    keys: Option<&'a Track>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expr: Option<&'a Expr>,
}

impl Serialize for Param {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut out = ParamOut {
            name: &self.name,
            ty: self.ty,
            value: None,
            keys: None,
            expr: None,
        };
        match &self.value {
            ParamValue::List(values) => out.value = Some(ParamValueOut::Many(values)),
            ParamValue::Scalar(VarValue::Const(value)) => {
                out.value = Some(ParamValueOut::One(value))
            }
            ParamValue::Scalar(VarValue::Keys(keys)) => out.keys = Some(keys),
            ParamValue::Scalar(VarValue::Expr(expr)) => out.expr = Some(expr),
        }
        out.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Param {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Param, D::Error> {
        use serde::de::Error;
        let mut file = serde_json::Map::<String, serde_json::Value>::deserialize(deserializer)?;
        let name = match file.remove("name") {
            Some(serde_json::Value::String(name)) => name,
            _ => return Err(D::Error::custom("a parameter needs a `name`")),
        };
        let ty: ParamType = serde_json::from_value(
            file.get("type")
                .cloned()
                .ok_or_else(|| D::Error::custom("a parameter needs a `type`"))?,
        )
        .map_err(D::Error::custom)?;
        match ty {
            ParamType::List(item) => {
                let Some(serde_json::Value::Array(items)) = file.remove("value") else {
                    return Err(D::Error::custom("a list parameter holds `value`: [..]"));
                };
                let values = items
                    .into_iter()
                    .map(|v| item.value_from_json(v).map_err(D::Error::custom))
                    .collect::<Result<Vec<_>, D::Error>>()?;
                Ok(Param {
                    name,
                    ty,
                    value: ParamValue::List(values),
                })
            }
            scalar => {
                let item = scalar.scalar().expect("not a list");
                file.insert(
                    "type".to_string(),
                    serde_json::to_value(item).map_err(D::Error::custom)?,
                );
                let variable: Variable = serde_json::from_value(serde_json::Value::Object(file))
                    .map_err(D::Error::custom)?;
                Ok(Param {
                    name,
                    ty,
                    value: ParamValue::Scalar(variable.value),
                })
            }
        }
    }
}

/// Where a port is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PortAt {
    /// A point in the component box.
    Point { at: (Coord, Coord) },
    /// An anchor of a child, named by its path.
    Anchor { child: Vec<String>, anchor: Anchor },
}

/// A named point of a component that arrows and expressions attach to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Port {
    pub name: String,
    #[serde(flatten)]
    pub at: PortAt,
}

/// A point on an element's bounds, or on a tag's baseline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    Center,
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Baseline,
    /// An open path's start: its own anchor when placing it, or a point of a
    /// referenced open path.
    Start,
    /// An open path's end, as for `Start`.
    End,
    /// A point at fractions of the box: `(0, 0)` is the top left, `(0.5, 0.5)` the center and
    /// `(1, 1)` the bottom right. Stored as `{"fraction": [x, y]}`.
    Fraction(Ratio, Ratio),
}

/// A narrower part of a text or code element.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Part {
    Tag(String),
    /// First and last line, 1-based.
    Lines(u32, u32),
}

/// Where an element is, in its parent's coordinates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "PlacementFile", into = "PlacementFile")]
pub enum Placement {
    Absolute {
        x: Coord,
        y: Coord,
    },
    /// No position of its own: placed by the parent's alignment, or by its own alignment in the
    /// parent's content box. At the top level the slide is the parent box.
    Auto {
        align: Option<(Ratio, Ratio)>,
    },
}

impl Placement {
    pub fn at(x: Coord, y: Coord) -> Placement {
        Placement::Absolute { x, y }
    }

    pub fn origin() -> Placement {
        Placement::at(Coord::ZERO, Coord::ZERO)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum PlacementFile {
    Absolute { x: Coord, y: Coord },
    AutoAligned { align_self: (Ratio, Ratio) },
    // Matches anything, so it must stay last: no position keys means automatic.
    Auto {},
}

impl From<PlacementFile> for Placement {
    fn from(file: PlacementFile) -> Placement {
        match file {
            PlacementFile::Absolute { x, y } => Placement::Absolute { x, y },
            PlacementFile::AutoAligned { align_self } => Placement::Auto {
                align: Some(align_self),
            },
            PlacementFile::Auto {} => Placement::Auto { align: None },
        }
    }
}

impl From<Placement> for PlacementFile {
    fn from(placement: Placement) -> PlacementFile {
        match placement {
            Placement::Absolute { x, y } => PlacementFile::Absolute { x, y },
            Placement::Auto {
                align: Some(align_self),
            } => PlacementFile::AutoAligned { align_self },
            Placement::Auto { align: None } => PlacementFile::Auto {},
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub(crate) id: ElementId,
    /// Unique among siblings. A new element is named after its ID.
    pub(crate) name: String,
    pub(crate) placement: Placement,
    pub(crate) kind: ElementKind,
    pub(crate) transform: Transform,
    pub(crate) lifetime: Lifetime,
    pub(crate) tracks: BTreeMap<Property, Track>,
    /// Properties bound to expressions. A property has keys or an expression, never both.
    pub(crate) exprs: BTreeMap<PropKey, Expr>,
    /// Groups only.
    pub(crate) vars: BTreeMap<String, Variable>,
    pub(crate) children: Vec<Element>,
}

/// The fields of each kind without its tag, so a file lists `kind` before the
/// position, as the first file format did.
#[derive(Serialize)]
#[serde(untagged)]
enum KindFields<'a> {
    Rect(&'a Rect),
    Ellipse(&'a Ellipse),
    Text(&'a Text),
    Code(&'a Code),
    Image(&'a Image),
    Group(&'a Group),
    Path(&'a Path),
    Component(&'a Component),
}

#[derive(Serialize)]
struct ElementOut<'a> {
    id: &'a ElementId,
    name: &'a str,
    kind: &'static str,
    #[serde(flatten)]
    placement: PlacementFile,
    #[serde(flatten)]
    fields: KindFields<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    scale_x: Option<Ratio>,
    #[serde(skip_serializing_if = "Option::is_none")]
    scale_y: Option<Ratio>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rotation: Option<Coord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    opacity: Option<Ratio>,
    #[serde(skip_serializing_if = "Option::is_none")]
    origin: Option<Origin>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pivot: Option<(Ratio, Ratio)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    life: Option<&'a Lifetime>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    exprs: &'a BTreeMap<PropKey, Expr>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    vars: &'a BTreeMap<String, Variable>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    tracks: &'a BTreeMap<Property, Track>,
    #[serde(skip_serializing_if = "<[Element]>::is_empty")]
    children: &'a [Element],
}

fn ratio_one() -> Ratio {
    Ratio::ONE
}

#[derive(Deserialize)]
struct ElementIn {
    id: ElementId,
    /// Schema 7 always writes it; the ID's text stands in when a test builds a file by hand.
    #[serde(default)]
    name: Option<String>,
    #[serde(flatten)]
    placement: PlacementFile,
    #[serde(flatten)]
    kind: ElementKind,
    #[serde(default = "ratio_one")]
    scale_x: Ratio,
    #[serde(default = "ratio_one")]
    scale_y: Ratio,
    #[serde(default)]
    rotation: Coord,
    #[serde(default = "ratio_one")]
    opacity: Ratio,
    #[serde(default)]
    origin: Option<Origin>,
    #[serde(default = "half_pivot")]
    pivot: (Ratio, Ratio),
    #[serde(default)]
    life: Lifetime,
    #[serde(default)]
    exprs: BTreeMap<PropKey, Expr>,
    #[serde(default)]
    vars: BTreeMap<String, Variable>,
    #[serde(default)]
    tracks: BTreeMap<Property, Track>,
    #[serde(default)]
    children: Vec<Element>,
}

impl Serialize for Element {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let fields = match &self.kind {
            ElementKind::Rect(kind) => KindFields::Rect(kind),
            ElementKind::Ellipse(kind) => KindFields::Ellipse(kind),
            ElementKind::Text(kind) => KindFields::Text(kind),
            ElementKind::Code(kind) => KindFields::Code(kind),
            ElementKind::Image(kind) => KindFields::Image(kind),
            ElementKind::Group(kind) => KindFields::Group(kind),
            ElementKind::Path(kind) => KindFields::Path(kind),
            ElementKind::Component(kind) => KindFields::Component(kind),
        };
        // Free groups have always written these. Other kinds, rows and columns write what is
        // not the default.
        let always = matches!(self.kind, ElementKind::Group(_)) && !self.kind.lays_out();
        let transform = self.transform;
        ElementOut {
            id: &self.id,
            name: &self.name,
            kind: self.kind.name(),
            placement: self.placement.clone().into(),
            fields,
            scale_x: (always || transform.scale_x != Ratio::ONE).then_some(transform.scale_x),
            scale_y: (always || transform.scale_y != Ratio::ONE).then_some(transform.scale_y),
            rotation: (always || transform.rotation != Coord::ZERO).then_some(transform.rotation),
            opacity: (always || transform.opacity != Ratio::ONE).then_some(transform.opacity),
            origin: transform.origin,
            pivot: (transform.pivot != half_pivot()).then_some(transform.pivot),
            life: (!self.lifetime.is_always()).then_some(&self.lifetime),
            exprs: &self.exprs,
            vars: &self.vars,
            tracks: &self.tracks,
            children: &self.children,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Element {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Element, D::Error> {
        let file = ElementIn::deserialize(deserializer)?;
        Ok(Element {
            name: file.name.unwrap_or_else(|| file.id.to_string()),
            id: file.id,
            placement: file.placement.into(),
            kind: file.kind,
            transform: Transform {
                scale_x: file.scale_x,
                scale_y: file.scale_y,
                rotation: file.rotation,
                opacity: file.opacity,
                origin: file.origin,
                pivot: file.pivot,
            },
            lifetime: file.life,
            exprs: file.exprs,
            vars: file.vars,
            tracks: file.tracks,
            children: file.children,
        })
    }
}

impl Element {
    pub fn new(id: ElementId, placement: Placement, kind: ElementKind) -> Element {
        Element {
            name: id.to_string(),
            id,
            placement,
            kind,
            transform: Transform::identity(),
            lifetime: Lifetime::default(),
            tracks: BTreeMap::new(),
            exprs: BTreeMap::new(),
            vars: BTreeMap::new(),
            children: Vec::new(),
        }
    }

    pub fn with_placement(mut self, placement: Placement) -> Element {
        self.placement = placement;
        self
    }

    pub fn with_transform(mut self, transform: Transform) -> Element {
        self.transform = transform;
        self
    }

    pub fn with_lifetime(mut self, lifetime: Lifetime) -> Element {
        self.lifetime = lifetime;
        self
    }

    pub fn with_track(mut self, property: Property, track: Track) -> Element {
        self.tracks.insert(property, track);
        self
    }

    pub fn with_name(mut self, name: impl Into<String>) -> Element {
        self.name = name.into();
        self
    }

    pub fn with_expr(mut self, key: PropKey, expr: Expr) -> Element {
        self.exprs.insert(key, expr);
        self
    }

    pub fn with_var(mut self, name: impl Into<String>, variable: Variable) -> Element {
        self.vars.insert(name.into(), variable);
        self
    }

    pub fn with_children(mut self, children: Vec<Element>) -> Element {
        self.children = children;
        self
    }

    pub fn id(&self) -> &ElementId {
        &self.id
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn exprs(&self) -> &BTreeMap<PropKey, Expr> {
        &self.exprs
    }
    pub fn expr(&self, key: PropKey) -> Option<&Expr> {
        self.exprs.get(&key)
    }
    pub fn vars(&self) -> &BTreeMap<String, Variable> {
        &self.vars
    }
    pub fn placement(&self) -> &Placement {
        &self.placement
    }
    pub fn kind(&self) -> &ElementKind {
        &self.kind
    }
    pub fn children(&self) -> &[Element] {
        &self.children
    }
    pub fn transform(&self) -> &Transform {
        &self.transform
    }
    pub fn lifetime(&self) -> &Lifetime {
        &self.lifetime
    }
    pub fn tracks(&self) -> &BTreeMap<Property, Track> {
        &self.tracks
    }
    pub fn track(&self, property: Property) -> Option<&[Key]> {
        self.tracks.get(&property).map(Vec::as_slice)
    }

    /// This element and everything inside it, parents before children.
    pub fn walk(&self, visit: &mut impl FnMut(&Element)) {
        visit(self);
        for child in &self.children {
            child.walk(visit);
        }
    }

    fn contains(&self, id: &ElementId) -> bool {
        &self.id == id || self.children.iter().any(|c| c.contains(id))
    }

    pub(crate) fn validate_own(&self) -> Result<(), OpError> {
        if !is_valid_element_name(&self.name) {
            return Err(OpError::InvalidName(self.name.clone()));
        }
        if !self.children.is_empty() && !self.kind.can_have_children() {
            return Err(OpError::CannotHaveChildren(self.kind.name().to_string()));
        }

        if self.kind.lays_out()
            && self.children.iter().any(|c| {
                c.tracks.contains_key(&Property::X)
                    || c.tracks.contains_key(&Property::Y)
                    || [PropKey::X, PropKey::Y, PropKey::Pos]
                        .iter()
                        .any(|k| c.exprs.contains_key(k))
            })
        {
            return Err(OpError::PlacementInStack);
        }
        let shape_owner = match &self.kind {
            ElementKind::Path(p) => Some(p.shape().nodes().len()),
            _ => None,
        };
        if let (Some(track), Some(count)) = (self.tracks.get(&Property::Shape), shape_owner) {
            for key in track {
                let Some(shape) = key.v.as_shape() else {
                    continue;
                };
                if shape.nodes().len() != count {
                    return Err(OpError::ShapeMismatch(self.id.to_string()));
                }
                shape.validate()?;
            }
        }
        if let Some(property) = self.tracks.keys().find(|p| !p.applies_to(&self.kind)) {
            return Err(OpError::PropertyNotOnKind(
                property.name().to_string(),
                self.kind.name().to_string(),
            ));
        }
        self.validate_bindings()?;
        self.transform.validate()?;
        self.kind.validate()
    }
}

/// What a variable holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VarType {
    Number,
    Color,
    Bool,
    #[serde(rename = "string")]
    Str,
    Point,
}

impl VarType {
    pub fn name(self) -> &'static str {
        match self {
            VarType::Number => "number",
            VarType::Color => "color",
            VarType::Bool => "bool",
            VarType::Str => "string",
            VarType::Point => "point",
        }
    }

    /// Whether `value` is a value of this type.
    pub fn accepts(self, value: &Value) -> bool {
        matches!(
            (self, value),
            (VarType::Number, Value::Number(_))
                | (VarType::Color, Value::Color(_))
                | (VarType::Bool, Value::Bool(_))
                | (VarType::Str, Value::Str(_))
                | (VarType::Point, Value::Point(..))
        )
    }

    /// The value a new variable of this type starts with.
    pub fn zero(self) -> Value {
        match self {
            VarType::Number => Value::Number(Ratio::ZERO),
            VarType::Color => Value::Color(ColorRef::Literal(Color::from_rgba8(0, 0, 0, 255))),
            VarType::Bool => Value::Bool(false),
            VarType::Str => Value::Str(String::new()),
            VarType::Point => Value::Point(Coord::ZERO, Coord::ZERO),
        }
    }
}

/// Where a variable gets its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VarValue {
    Const(Value),
    Keys(Track),
    Expr(Expr),
}

/// A named value on a group or the slide (feature 017).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
    pub ty: VarType,
    pub value: VarValue,
}

impl Variable {
    pub fn constant(ty: VarType, value: Value) -> Variable {
        Variable {
            ty,
            value: VarValue::Const(value),
        }
    }

    pub(crate) fn validate(&self, order: &track::SegmentOrder<'_>) -> Result<(), OpError> {
        match &self.value {
            VarValue::Const(value) if self.ty.accepts(value) => Ok(()),
            VarValue::Const(_) => Err(OpError::InvalidKey("variable".to_string())),
            VarValue::Keys(keys) => {
                let mut previous = None;
                for key in keys {
                    let Some(&index) = order.get(&key.seg) else {
                        return Err(OpError::UnknownSegment(key.seg.to_string()));
                    };
                    if !self.ty.accepts(&key.v) {
                        return Err(OpError::InvalidKey("variable".to_string()));
                    }
                    if previous.is_some_and(|p| p >= (index, key.at)) {
                        return Err(OpError::KeysOutOfOrder("variable".to_string()));
                    }
                    previous = Some((index, key.at));
                }
                Ok(())
            }
            VarValue::Expr(expr) if self.ty.accepts(expr.fallback()) => Ok(()),
            VarValue::Expr(_) => Err(OpError::InvalidKey("variable".to_string())),
        }
    }
}

#[derive(Serialize)]
struct VariableOut<'a> {
    #[serde(rename = "type")]
    ty: VarType,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<&'a Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    keys: Option<&'a Track>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expr: Option<&'a Expr>,
}

#[derive(Deserialize)]
struct KeyIn {
    seg: SegmentId,
    at: u32,
    v: serde_json::Value,
    ease: Ease,
}

#[derive(Deserialize)]
struct ExprIn {
    #[serde(rename = "=")]
    text: String,
    fallback: serde_json::Value,
}

#[derive(Deserialize)]
struct VariableIn {
    #[serde(rename = "type")]
    ty: VarType,
    #[serde(default)]
    value: Option<serde_json::Value>,
    #[serde(default)]
    keys: Option<Vec<KeyIn>>,
    #[serde(default)]
    expr: Option<ExprIn>,
}

impl VarType {
    /// Reads a stored value of this type. The type decides what a string means, so a string
    /// variable can hold `"red"` without it becoming a color.
    pub fn value_from_json(self, json: serde_json::Value) -> Result<Value, String> {
        let wrong =
            |json: &serde_json::Value| format!("a {} variable cannot hold {json}", self.name());
        match self {
            VarType::Str => match json {
                serde_json::Value::String(text) => Ok(Value::Str(text)),
                other => Err(wrong(&other)),
            },
            _ => {
                let value: Value =
                    serde_json::from_value(json.clone()).map_err(|_| wrong(&json))?;
                if self.accepts(&value) {
                    Ok(value)
                } else {
                    Err(wrong(&json))
                }
            }
        }
    }
}

impl Serialize for Variable {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut out = VariableOut {
            ty: self.ty,
            value: None,
            keys: None,
            expr: None,
        };
        match &self.value {
            VarValue::Const(value) => out.value = Some(value),
            VarValue::Keys(keys) => out.keys = Some(keys),
            VarValue::Expr(expr) => out.expr = Some(expr),
        }
        out.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Variable {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Variable, D::Error> {
        use serde::de::Error;
        let file = VariableIn::deserialize(deserializer)?;
        let ty = file.ty;
        let value = match (file.value, file.keys, file.expr) {
            (Some(value), None, None) => {
                VarValue::Const(ty.value_from_json(value).map_err(D::Error::custom)?)
            }
            (None, Some(keys), None) => VarValue::Keys(
                keys.into_iter()
                    .map(|key| {
                        Ok(Key {
                            seg: key.seg,
                            at: key.at,
                            v: ty.value_from_json(key.v).map_err(D::Error::custom)?,
                            ease: key.ease,
                        })
                    })
                    .collect::<Result<Track, D::Error>>()?,
            ),
            (None, None, Some(expr)) => {
                let fallback = ty
                    .value_from_json(expr.fallback)
                    .map_err(D::Error::custom)?;
                VarValue::Expr(
                    Expr::parse_for_variable(&expr.text, fallback)
                        .map_err(|e| D::Error::custom(format!("expression `{}` {e}", expr.text)))?,
                )
            }
            _ => {
                return Err(D::Error::custom(
                    "a variable has exactly one of `value`, `keys` or `expr`",
                ));
            }
        };
        Ok(Variable { ty, value })
    }
}

impl Element {
    /// Checks bindings against what the element is: keys or an expression but never both, each
    /// key applies to the kind, pairs exclude their halves, and variables sit on groups only.
    pub(crate) fn validate_bindings(&self) -> Result<(), OpError> {
        let bad = |message: &str| Err(OpError::InvalidBinding(message.to_string()));
        for (key, expr) in &self.exprs {
            if !key.applies_to(&self.kind) {
                return Err(OpError::PropertyNotOnKind(
                    key.name().to_string(),
                    self.kind.name().to_string(),
                ));
            }
            let fits = match key.value_type() {
                ValueType::Number => matches!(expr.fallback(), Value::Number(_)),
                ValueType::Color => matches!(expr.fallback(), Value::Color(_)),
                ValueType::Point => matches!(expr.fallback(), Value::Point(..)),
            };
            if !fits {
                return bad(&format!(
                    "the fallback of `{}` has the wrong type",
                    key.name()
                ));
            }
            if key
                .as_property()
                .is_some_and(|p| self.tracks.contains_key(&p))
            {
                return bad(&format!("`{}` has both keys and an expression", key.name()));
            }
        }
        let bound = |keys: &[PropKey]| keys.iter().any(|k| self.exprs.contains_key(k));
        let keyed = |props: &[Property]| props.iter().any(|p| self.tracks.contains_key(p));
        if self.exprs.contains_key(&PropKey::Pos)
            && (bound(&[PropKey::X, PropKey::Y]) || keyed(&[Property::X, Property::Y]))
        {
            return bad("`pos` excludes `x` and `y`");
        }
        if self.exprs.contains_key(&PropKey::End)
            && (bound(&[PropKey::EndX, PropKey::EndY]) || keyed(&[Property::EndX, Property::EndY]))
        {
            return bad("`end` excludes `end_x` and `end_y`");
        }
        if let ElementKind::Component(component) = &self.kind {
            if !self.vars.is_empty() {
                return bad("`vars` must be empty");
            }
            component.validate_inside(self)?;
        } else if !self.vars.is_empty() && !matches!(self.kind, ElementKind::Group(_)) {
            return bad("only groups have variables");
        }
        for name in self.vars.keys() {
            if !is_valid_element_name(name) || self.children.iter().any(|c| &c.name == name) {
                return Err(OpError::InvalidName(name.clone()));
            }
        }
        match (&self.transform.origin, &self.kind) {
            (Some(Origin::Start), ElementKind::Path(path)) if !path.shape().is_closed() => {}
            (Some(Origin::Start), _) => return bad("`start` is the origin of open paths only"),
            _ => {}
        }
        if let ElementKind::Path(path) = &self.kind
            && path.is_pinned()
            && matches!(self.placement, Placement::Auto { .. })
        {
            return bad("a path with an end needs a position for its start");
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    pub(crate) id: SceneId,
    pub(crate) name: String,
    pub(crate) elements: Vec<Element>,
    pub(crate) segments: Vec<Segment>,
    /// This scene's own background, or `None` for the project's.
    pub(crate) background: Option<ColorRef>,
    /// Slide variables: the outermost scope for names.
    pub(crate) vars: BTreeMap<String, Variable>,
}

/// The one segment of a scene that has no cues.
pub(crate) fn default_segments() -> Vec<Segment> {
    vec![Segment::new(SegmentId::new(1), None)]
}

impl Settings {
    /// The first color name in the defaults that is not a project color.
    pub fn unknown_color(&self) -> Option<String> {
        let d = &self.defaults;
        [
            Some(&d.background),
            Some(&d.fill),
            d.stroke.as_ref(),
            d.text.color.as_ref(),
            d.code.color.as_ref(),
        ]
        .into_iter()
        .flatten()
        .find(|c| !self.defines(c))
        .and_then(|c| c.name().map(str::to_string))
    }
}

/// The color names an element refers to: its fill, stroke, text or code color, keyframe values
/// and markup span colors.
pub fn color_names(element: &Element, mut visit: impl FnMut(&str)) {
    let mut color = |c: Option<&ColorRef>| {
        if let Some(name) = c.and_then(ColorRef::name) {
            visit(name);
        }
    };
    match element.kind() {
        ElementKind::Rect(r) => {
            color(r.fill());
            color(r.stroke().map(|s| &s.color));
        }
        ElementKind::Ellipse(e) => {
            color(e.fill());
            color(e.stroke().map(|s| &s.color));
        }
        ElementKind::Path(p) => {
            color(p.fill());
            color(p.stroke().map(|s| &s.color));
        }
        ElementKind::Text(t) => {
            color(Some(t.color()));
            if t.markup().contains("color")
                && let Ok(parsed) = t.parsed()
            {
                for run in &parsed.runs {
                    color(run.style.color.as_ref());
                }
            }
        }
        ElementKind::Code(c) => {
            color(Some(c.color()));
            if c.rich()
                && c.source().contains("color")
                && let Ok(parsed) = c.parsed()
            {
                for run in &parsed.runs {
                    color(run.style.color.as_ref());
                }
            }
        }
        _ => {}
    }
    for track in element.tracks().values() {
        for key in track {
            color(key.v.as_color());
        }
    }
}

impl Scene {
    pub fn new(id: SceneId, name: String, elements: Vec<Element>) -> Scene {
        Scene {
            id,
            name,
            elements,
            segments: default_segments(),
            background: None,
            vars: BTreeMap::new(),
        }
    }

    pub fn with_vars(mut self, vars: BTreeMap<String, Variable>) -> Scene {
        self.vars = vars;
        self
    }

    pub fn vars(&self) -> &BTreeMap<String, Variable> {
        &self.vars
    }

    pub fn with_segments(mut self, segments: Vec<Segment>) -> Scene {
        self.segments = segments;
        self
    }

    pub fn with_background(mut self, background: Option<ColorRef>) -> Scene {
        self.background = background;
        self
    }

    /// This scene's own background, or `None` when it uses the project's.
    pub fn background(&self) -> Option<&ColorRef> {
        self.background.as_ref()
    }

    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    pub fn segment_index(&self, id: &SegmentId) -> Option<usize> {
        self.segments.iter().position(|s| &s.id == id)
    }

    pub(crate) fn segment_order(&self) -> track::SegmentOrder<'_> {
        self.segments
            .iter()
            .enumerate()
            .map(|(i, s)| (&s.id, i))
            .collect()
    }

    /// Each segment's length in milliseconds: the time of its latest key, or its own length
    /// if that is later.
    pub fn durations(&self) -> Vec<u32> {
        let order = self.segment_order();
        let mut durations: Vec<u32> = self
            .segments
            .iter()
            .map(|s| s.min_ms.unwrap_or(0))
            .collect();
        let mut stretch = |keys: &[Key]| {
            for key in keys {
                if let Some(&index) = order.get(&key.seg) {
                    durations[index] = durations[index].max(key.at);
                }
            }
        };
        for var in self.vars.values() {
            if let VarValue::Keys(keys) = &var.value {
                stretch(keys);
            }
        }
        self.walk(&mut |e| {
            for keys in e.tracks.values() {
                stretch(keys);
            }
            for var in e.vars.values() {
                if let VarValue::Keys(keys) = &var.value {
                    stretch(keys);
                }
            }
        });
        durations
    }

    /// A segment ID no segment has.
    pub fn next_segment_id(&self) -> SegmentId {
        let highest = self
            .segments
            .iter()
            .map(|s| s.id.number())
            .max()
            .unwrap_or(0);
        SegmentId::new(highest + 1)
    }

    /// The first and last segment an element's lifetime covers, as indices.
    pub fn lifetime_range(&self, lifetime: &Lifetime) -> (usize, usize) {
        let index = |id: &Option<SegmentId>, fallback: usize| {
            id.as_ref()
                .and_then(|id| self.segment_index(id))
                .unwrap_or(fallback)
        };
        (
            index(&lifetime.from, 0),
            index(&lifetime.to, self.segments.len().saturating_sub(1)),
        )
    }

    pub fn id(&self) -> &SceneId {
        &self.id
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn elements(&self) -> &[Element] {
        &self.elements
    }

    /// Every element in the scene, parents before children.
    /// The first color name in this scene that is not among `colors`.
    pub fn unknown_color(&self, colors: &[(String, Color)]) -> Option<String> {
        let defined = |name: &str| colors.iter().any(|(n, _)| n == name);
        let mut found = self
            .background
            .as_ref()
            .and_then(ColorRef::name)
            .filter(|n| !defined(n))
            .map(str::to_string);
        self.walk(&mut |element| {
            if found.is_none() {
                color_names(element, |name| {
                    if found.is_none() && !defined(name) {
                        found = Some(name.to_string());
                    }
                });
            }
        });
        found
    }

    pub fn walk(&self, visit: &mut impl FnMut(&Element)) {
        for element in &self.elements {
            element.walk(visit);
        }
    }

    /// Finds an element anywhere in the tree.
    pub fn element(&self, id: &ElementId) -> Option<&Element> {
        fn find<'a>(elements: &'a [Element], id: &ElementId) -> Option<&'a Element> {
            elements.iter().find_map(|e| {
                if &e.id == id {
                    Some(e)
                } else {
                    find(&e.children, id)
                }
            })
        }
        find(&self.elements, id)
    }

    pub(crate) fn element_mut(&mut self, id: &ElementId) -> Result<&mut Element, OpError> {
        fn find<'a>(elements: &'a mut [Element], id: &ElementId) -> Option<&'a mut Element> {
            elements.iter_mut().find_map(|e| {
                if &e.id == id {
                    Some(e)
                } else {
                    find(&mut e.children, id)
                }
            })
        }
        find(&mut self.elements, id).ok_or_else(|| OpError::UnknownElement(id.to_string()))
    }

    /// The element containing `id`, or `None` at the top level, plus its index there.
    pub fn locate(&self, id: &ElementId) -> Option<(Option<&Element>, usize)> {
        fn find<'a>(
            parent: Option<&'a Element>,
            elements: &'a [Element],
            id: &ElementId,
        ) -> Option<(Option<&'a Element>, usize)> {
            if let Some(index) = elements.iter().position(|e| &e.id == id) {
                return Some((parent, index));
            }
            elements.iter().find_map(|e| find(Some(e), &e.children, id))
        }
        find(None, &self.elements, id)
    }

    /// The list holding the children of `parent`, or the top level.
    pub(crate) fn children_mut(
        &mut self,
        parent: Option<&ElementId>,
    ) -> Result<&mut Vec<Element>, OpError> {
        match parent {
            None => Ok(&mut self.elements),
            Some(id) => {
                let element = self.element_mut(id)?;
                if element.kind.can_have_children() {
                    Ok(&mut element.children)
                } else {
                    Err(OpError::CannotHaveChildren(element.kind.name().to_string()))
                }
            }
        }
    }

    /// Whether `inner` is `outer` or inside it.
    pub fn is_within(&self, inner: &ElementId, outer: &ElementId) -> bool {
        self.element(outer).is_some_and(|e| e.contains(inner))
    }

    /// The variables of a group, or of the slide when `owner` is `None`.
    pub(crate) fn vars_mut(
        &mut self,
        owner: Option<&ElementId>,
    ) -> Result<&mut BTreeMap<String, Variable>, OpError> {
        match owner {
            None => Ok(&mut self.vars),
            Some(id) => {
                let element = self.element_mut(id)?;
                if matches!(element.kind, ElementKind::Group(_)) {
                    Ok(&mut element.vars)
                } else {
                    Err(OpError::InvalidBinding("only groups have variables".into()))
                }
            }
        }
    }

    /// Checks that no variable of a scope shares a name with one of its children.
    pub(crate) fn validate_scope_names(&self, owner: Option<&ElementId>) -> Result<(), OpError> {
        let (siblings, vars) = match owner.and_then(|id| self.element(id)) {
            Some(group) => (&group.children, &group.vars),
            None => (&self.elements, &self.vars),
        };
        check_sibling_names(siblings, vars)
    }

    /// Whether a sibling of `parent`'s children (or a top-level element) other than `except`
    /// is already called `name`, or a variable of that scope is.
    pub(crate) fn name_taken(
        &self,
        parent: Option<&ElementId>,
        name: &str,
        except: Option<&ElementId>,
    ) -> bool {
        let (siblings, vars) = match parent.and_then(|id| self.element(id)) {
            Some(group) => (&group.children, &group.vars),
            None => (&self.elements, &self.vars),
        };
        vars.contains_key(name)
            || siblings
                .iter()
                .any(|e| e.name == name && Some(&e.id) != except)
    }

    /// Checks that the expressions form no cycle. A scene without expressions or variables
    /// has nothing to check.
    pub(crate) fn validate_relations(&self) -> Result<(), OpError> {
        let mut any = !self.vars.is_empty();
        self.walk(&mut |e| any |= !e.exprs.is_empty() || !e.vars.is_empty());
        if !any {
            return Ok(());
        }
        match eval::find_cycle(self) {
            None => Ok(()),
            Some(path) => Err(OpError::ReferenceCycle(path)),
        }
    }

    pub(crate) fn validate_lifetime(&self, lifetime: &Lifetime) -> Result<(), OpError> {
        for id in [&lifetime.from, &lifetime.to].into_iter().flatten() {
            if self.segment_index(id).is_none() {
                return Err(OpError::UnknownSegment(id.to_string()));
            }
        }
        let (first, last) = self.lifetime_range(lifetime);
        if first > last {
            return Err(OpError::LifetimeOutOfOrder);
        }
        Ok(())
    }

    fn validate_segments(&self) -> Result<(), OpError> {
        let Some(last) = self.segments.last() else {
            return Err(OpError::LastSegment);
        };
        if last.cue.is_some() {
            return Err(OpError::CueOnLastSegment);
        }
        let mut ids = HashSet::new();
        let mut cues: HashMap<&str, ()> = HashMap::new();
        for segment in &self.segments {
            if !ids.insert(&segment.id) {
                return Err(OpError::DuplicateSegment(segment.id.to_string()));
            }
            if let Some(cue) = &segment.cue {
                if !markup::is_identifier(cue) {
                    return Err(OpError::InvalidName(cue.clone()));
                }
                if cues.insert(cue, ()).is_some() {
                    return Err(OpError::NameCollision(cue.clone()));
                }
            }
        }
        Ok(())
    }

    fn validate_timing(&self) -> Result<(), OpError> {
        let order = self.segment_order();
        let mut problem = Ok(());
        self.walk(&mut |e| {
            if problem.is_err() {
                return;
            }
            problem = self.validate_lifetime(&e.lifetime);
            for (property, keys) in &e.tracks {
                if problem.is_ok() {
                    problem = track::validate_track(*property, keys, &order);
                }
            }
        });
        problem
    }

    /// Checks everything a scene must satisfy, independent of the project.
    pub fn validate(&self) -> Result<(), OpError> {
        self.validate_structure()?;
        self.validate_relations()
    }

    /// Everything except the check for cycles among expressions. A file with a cycle still
    /// loads: the cycle is a diagnostic and the fallbacks are used (FR-041).
    pub fn validate_structure(&self) -> Result<(), OpError> {
        if !is_valid_scene_name(&self.name) {
            return Err(OpError::InvalidName(self.name.clone()));
        }
        let mut seen = HashSet::new();
        let mut problem = Ok(());
        self.walk(&mut |e| {
            if problem.is_err() {
                return;
            }
            problem = e.validate_own();
            if problem.is_ok() && !seen.insert(e.id.as_str().to_string()) {
                problem = Err(OpError::NameCollision(e.id.to_string()));
            }
            if problem.is_ok() {
                problem = check_sibling_names(&e.children, &e.vars);
            }
        });
        problem?;
        check_sibling_names(&self.elements, &self.vars)?;
        self.validate_segments()?;
        self.validate_timing()?;
        let order = self.segment_order();
        for variable in self.vars.values() {
            variable.validate(&order)?;
        }
        let mut problem = Ok(());
        self.walk(&mut |e| {
            for variable in e.vars.values() {
                if problem.is_ok() {
                    problem = variable.validate(&order);
                }
            }
            if let ElementKind::Component(component) = &e.kind {
                for param in &component.params {
                    if problem.is_ok() {
                        problem = param.validate(&order);
                    }
                }
                if problem.is_ok()
                    && let Some(bake) = &component.bake
                    && bake.segments.len() != self.segments.len()
                {
                    problem = Err(OpError::InvalidBinding(
                        "a component bake needs one entry per scene segment".to_string(),
                    ));
                }
            }
        });
        problem?;
        crate::component::validate_scopes(self)?;
        Ok(())
    }
}

/// Names among siblings, and against the variables of the same scope, must be unique.
fn check_sibling_names(
    siblings: &[Element],
    vars: &BTreeMap<String, Variable>,
) -> Result<(), OpError> {
    let mut names = HashSet::new();
    for sibling in siblings {
        if !names.insert(sibling.name.as_str()) || vars.contains_key(&sibling.name) {
            return Err(OpError::NameCollision(sibling.name.clone()));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub(crate) settings: Settings,
    pub(crate) scenes: Vec<Scene>,
}

impl Document {
    /// Builds a document, checking every rule the op layer maintains except the one against
    /// cycles among expressions, which a loaded file may break (FR-041).
    pub fn new(settings: Settings, scenes: Vec<Scene>) -> Result<Document, OpError> {
        if scenes.is_empty() {
            return Err(OpError::LastScene);
        }
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        for scene in &scenes {
            scene.validate_structure()?;
            if !ids.insert(scene.id.clone()) {
                return Err(OpError::DuplicateScene(scene.id.to_string()));
            }
            if !names.insert(scene.name.clone()) {
                return Err(OpError::NameCollision(scene.name.clone()));
            }
        }
        Ok(Document { settings, scenes })
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }
    pub fn scenes(&self) -> &[Scene] {
        &self.scenes
    }

    pub fn scene(&self, id: &SceneId) -> Option<&Scene> {
        self.scenes.iter().find(|s| &s.id == id)
    }

    /// Where `scene` sits in the presentation: its index, and the steps before and in all
    /// scenes, in manifest order (feature 022).
    pub fn place_of(&self, scene: &SceneId) -> Option<crate::eval::Place> {
        let scene_index = self.scenes.iter().position(|s| &s.id == scene)?;
        let steps = |s: &Scene| s.segments().len();
        Some(crate::eval::Place {
            scene_index,
            scene_count: self.scenes.len(),
            steps_before: self.scenes[..scene_index].iter().map(steps).sum(),
            deck_steps: self.scenes.iter().map(steps).sum(),
        })
    }

    /// `place_of` for a scene value, which may be a preview of a scene of this document; a scene
    /// that is not part of it counts as the only one.
    pub fn place_for(&self, scene: &Scene) -> crate::eval::Place {
        self.place_of(&scene.id)
            .unwrap_or_else(|| crate::eval::Place::alone(scene))
    }

    fn name_is_free(&self, name: &str) -> bool {
        self.scenes.iter().all(|s| s.name != name)
    }

    /// The first free name of the form `scene-N`.
    pub fn next_scene_name(&self) -> String {
        (1u32..)
            .map(|n| format!("scene-{n}"))
            .find(|name| self.name_is_free(name))
            .expect("some number is free")
    }

    /// A free name for a copy of the scene called `original`.
    pub fn copy_scene_name(&self, original: &str) -> String {
        let base: String = original.chars().take(58).collect();
        let first = format!("{base}-copy");
        if self.name_is_free(&first) {
            return first;
        }
        (2u32..)
            .map(|n| format!("{base}-copy{n}"))
            .find(|name| self.name_is_free(name))
            .expect("some number is free")
    }

    pub(crate) fn scene_index(&self, id: &SceneId) -> Result<usize, OpError> {
        self.scenes
            .iter()
            .position(|s| &s.id == id)
            .ok_or_else(|| OpError::UnknownScene(id.to_string()))
    }
}
