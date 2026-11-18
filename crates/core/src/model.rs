//! The persistent document. Fields are private to this crate, so the op layer
//! is the only way to change a document.

use crate::color::{Color, ColorRef};
use crate::coord::{Coord, Ratio};
use crate::eval;
use crate::ids::{ElementId, SceneId, SegmentId, is_valid_element_name, is_valid_scene_name};
use crate::markup;
use crate::op::OpError;
use crate::path_end::{Head, PathEnd};
use crate::shape::Shape;
use crate::track::{self, Ease, Key, Property, Track};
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
            editors: Default::default(),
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

/// A width or height: slide pixels, or a fraction of the parent's content box plus pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Length {
    Px(Coord),
    Rel { fraction: Ratio, offset: Coord },
}

impl Length {
    /// The whole content box of the parent: `"fill"` in the console.
    pub const FILL: Length = Length::Rel {
        fraction: Ratio::ONE,
        offset: Coord::ZERO,
    };

    /// The pixel value, or `None` for a relative length.
    pub fn px(self) -> Option<Coord> {
        match self {
            Length::Px(value) => Some(value),
            Length::Rel { .. } => None,
        }
    }

    pub fn is_relative(self) -> bool {
        matches!(self, Length::Rel { .. })
    }

    /// The length in pixels, given the size it is relative to.
    pub fn resolve(self, parent: f64) -> f64 {
        match self {
            Length::Px(value) => value.to_f64(),
            Length::Rel { fraction, offset } => fraction.to_f64() * parent + offset.to_f64(),
        }
    }

    fn is_valid(self) -> bool {
        match self {
            Length::Px(value) => value > Coord::ZERO,
            Length::Rel { .. } => true,
        }
    }
}

impl From<Coord> for Length {
    fn from(value: Coord) -> Length {
        Length::Px(value)
    }
}

impl std::fmt::Display for Length {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Length::Px(value) => write!(f, "{value}"),
            Length::Rel { fraction, offset } if *offset == Coord::ZERO => {
                write!(
                    f,
                    "rel({})",
                    serde_json::to_string(fraction).unwrap_or_default()
                )
            }
            Length::Rel { fraction, offset } => write!(
                f,
                "rel({}, {offset})",
                serde_json::to_string(fraction).unwrap_or_default()
            ),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum LengthFile {
    Px(Coord),
    Rel {
        rel: Ratio,
        #[serde(default, skip_serializing_if = "is_zero_coord")]
        offset: Coord,
    },
}

fn is_zero_coord(value: &Coord) -> bool {
    *value == Coord::ZERO
}

impl Serialize for Length {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match *self {
            Length::Px(value) => LengthFile::Px(value),
            Length::Rel { fraction, offset } => LengthFile::Rel {
                rel: fraction,
                offset,
            },
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Length {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Length, D::Error> {
        Ok(match LengthFile::deserialize(deserializer)? {
            LengthFile::Px(value) => Length::Px(value),
            LengthFile::Rel { rel, offset } => Length::Rel {
                fraction: rel,
                offset,
            },
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub(crate) w: Length,
    pub(crate) h: Length,
    /// Absent means no fill, as for ellipses (feature 012, FR-022).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) fill: Option<ColorRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) stroke: Option<Stroke>,
    pub(crate) corner_radius: Coord,
}

getters!(Rect {
    w: Length,
    h: Length,
    corner_radius: Coord
});

impl Rect {
    pub fn fill(&self) -> Option<&ColorRef> {
        self.fill.as_ref()
    }
    pub fn stroke(&self) -> Option<&Stroke> {
        self.stroke.as_ref()
    }
}

impl Rect {
    pub fn new(
        (w, h): (impl Into<Length>, impl Into<Length>),
        fill: impl Into<Option<ColorRef>>,
        stroke: Option<Stroke>,
        corner_radius: Coord,
    ) -> Rect {
        Rect {
            w: w.into(),
            h: h.into(),
            fill: fill.into(),
            stroke,
            corner_radius,
        }
    }

    pub(crate) fn validate(&self) -> Result<(), OpError> {
        check(
            self.w.is_valid()
                && self.h.is_valid()
                && self.corner_radius >= Coord::ZERO
                && stroke_is_valid(self.stroke.as_ref()),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ellipse {
    pub(crate) w: Length,
    pub(crate) h: Length,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) fill: Option<ColorRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) stroke: Option<Stroke>,
}

getters!(Ellipse {
    w: Length,
    h: Length
});

impl Ellipse {
    pub fn new(
        (w, h): (impl Into<Length>, impl Into<Length>),
        fill: impl Into<Option<ColorRef>>,
        stroke: Option<Stroke>,
    ) -> Ellipse {
        Ellipse {
            w: w.into(),
            h: h.into(),
            fill: fill.into(),
            stroke,
        }
    }

    pub fn fill(&self) -> Option<&ColorRef> {
        self.fill.as_ref()
    }
    pub fn stroke(&self) -> Option<&Stroke> {
        self.stroke.as_ref()
    }

    fn validate(&self) -> Result<(), OpError> {
        check(self.w.is_valid() && self.h.is_valid() && stroke_is_valid(self.stroke.as_ref()))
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
        Text::new(markup, self.style())
    }

    fn validate(&self) -> Result<(), OpError> {
        self.style().validate()?;
        markup::parse_text(&self.markup)
            .map(|_| ())
            .map_err(OpError::InvalidMarkup)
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
        }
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
    }

    fn validate(&self) -> Result<(), OpError> {
        self.style().validate()?;
        check(!self.theme.trim().is_empty())?;
        markup::parse_code(&self.source)
            .map(|_| ())
            .map_err(OpError::InvalidMarkup)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Image {
    pub(crate) path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) w: Option<Length>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) h: Option<Length>,
}

getters!(Image { w: Option<Length>, h: Option<Length> });

impl Image {
    pub fn new(path: impl Into<String>, w: Option<Coord>, h: Option<Coord>) -> Image {
        Image {
            path: path.into(),
            w: w.map(Length::Px),
            h: h.map(Length::Px),
        }
    }

    /// The image with lengths that may be relative.
    pub fn sized(mut self, w: Option<Length>, h: Option<Length>) -> Image {
        self.w = w;
        self.h = h;
        self
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    fn validate(&self) -> Result<(), OpError> {
        check(
            self.w.is_none_or(Length::is_valid)
                && self.h.is_none_or(Length::is_valid)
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
    pub(crate) w: Option<Length>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) h: Option<Length>,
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
    w: Option<Length>,
    h: Option<Length>,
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

    pub fn with_size(mut self, w: Option<Length>, h: Option<Length>) -> Group {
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
                && self.w.is_none_or(Length::is_valid)
                && self.h.is_none_or(Length::is_valid),
        )
    }
}

/// How an element is scaled, turned and faded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transform {
    pub(crate) scale_x: Ratio,
    pub(crate) scale_y: Ratio,
    /// In degrees, to two decimals.
    pub(crate) rotation: Coord,
    pub(crate) opacity: Ratio,
    /// The point scale and rotation turn about, in the element's coordinates.
    /// When absent, the center of its contents is used. Storing it keeps a
    /// child's move from shifting everything else in a group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) pivot_x: Option<Coord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) pivot_y: Option<Coord>,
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
            pivot_x: None,
            pivot_y: None,
        }
    }

    pub fn with_pivot(mut self, x: Coord, y: Coord) -> Transform {
        self.pivot_x = Some(x);
        self.pivot_y = Some(y);
        self
    }

    pub fn pivot(&self) -> Option<(Coord, Coord)> {
        self.pivot_x.zip(self.pivot_y)
    }

    /// The transform with a stored pivot, or none (the contents' center).
    pub fn with_pivot_option(mut self, pivot: Option<(Coord, Coord)>) -> Transform {
        self.pivot_x = pivot.map(|p| p.0);
        self.pivot_y = pivot.map(|p| p.1);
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
    #[serde(
        default = "crate::path_end::default_gap",
        skip_serializing_if = "crate::path_end::is_default_gap"
    )]
    pub(crate) start_gap: Coord,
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
            start_gap: crate::path_end::DEFAULT_GAP,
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

    pub fn with_start_gap(mut self, gap: Coord) -> Path {
        self.start_gap = gap;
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
    pub fn start_gap(&self) -> Coord {
        self.start_gap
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
                && self.end_head.size > Coord::ZERO
                && self.start_gap >= Coord::ZERO,
        )?;
        let heads = self.start_head.is_shown() || self.end_head.is_shown();
        if heads && self.stroke.is_none() {
            return Err(OpError::HeadsNeedStroke);
        }
        if let Some(end) = &self.end {
            let nodes = self.shape.nodes();
            let (first, last) = (&nodes[0], &nodes[nodes.len() - 1]);
            if self.shape.is_closed() || (first.x(), first.y()) == (last.x(), last.y()) {
                return Err(OpError::InvalidGeometry);
            }
            end.validate()?;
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
        matches!(self, ElementKind::Group(_))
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
        }
    }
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

/// What a relation is measured from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Reference {
    Slide,
    Element { id: ElementId, part: Option<Part> },
}

impl Reference {
    pub fn element_id(&self) -> Option<&ElementId> {
        match self {
            Reference::Slide => None,
            Reference::Element { id, .. } => Some(id),
        }
    }
}

const SLIDE_REFERENCE: &str = "$slide";

/// A position defined by another element or by the slide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "RelativeFile", into = "RelativeFile")]
pub struct Relative {
    pub own_anchor: Anchor,
    pub reference: Reference,
    pub anchor: Anchor,
    pub dx: Coord,
    pub dy: Coord,
    /// Where the element stays while the tag it refers to is missing.
    pub held: Option<(Coord, Coord)>,
}

#[derive(Clone, Serialize, Deserialize)]
struct RelativeFile {
    own_anchor: Anchor,
    #[serde(rename = "ref")]
    reference: ReferenceText,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lines: Option<(u32, u32)>,
    anchor: Anchor,
    #[serde(default)]
    dx: Coord,
    #[serde(default)]
    dy: Coord,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    held: Option<(Coord, Coord)>,
}

/// The slide marker, or an element ID.
#[derive(Clone)]
struct ReferenceText(Option<ElementId>);

impl Serialize for ReferenceText {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match &self.0 {
            None => serializer.serialize_str(SLIDE_REFERENCE),
            Some(id) => id.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for ReferenceText {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<ReferenceText, D::Error> {
        let text = String::deserialize(deserializer)?;
        if text == SLIDE_REFERENCE {
            return Ok(ReferenceText(None));
        }
        ElementId::parse(&text)
            .map(|id| ReferenceText(Some(id)))
            .map_err(serde::de::Error::custom)
    }
}

impl From<RelativeFile> for Relative {
    fn from(file: RelativeFile) -> Relative {
        let part = match (file.tag, file.lines) {
            (Some(tag), _) => Some(Part::Tag(tag)),
            (None, Some((first, last))) => Some(Part::Lines(first, last)),
            (None, None) => None,
        };
        Relative {
            own_anchor: file.own_anchor,
            reference: match file.reference.0 {
                None => Reference::Slide,
                Some(id) => Reference::Element { id, part },
            },
            anchor: file.anchor,
            dx: file.dx,
            dy: file.dy,
            held: file.held,
        }
    }
}

impl From<Relative> for RelativeFile {
    fn from(relative: Relative) -> RelativeFile {
        let (reference, tag, lines) = match relative.reference {
            Reference::Slide => (None, None, None),
            Reference::Element { id, part } => match part {
                None => (Some(id), None, None),
                Some(Part::Tag(tag)) => (Some(id), Some(tag), None),
                Some(Part::Lines(first, last)) => (Some(id), None, Some((first, last))),
            },
        };
        RelativeFile {
            own_anchor: relative.own_anchor,
            reference: ReferenceText(reference),
            tag,
            lines,
            anchor: relative.anchor,
            dx: relative.dx,
            dy: relative.dy,
            held: relative.held,
        }
    }
}

impl Relative {
    pub(crate) fn validate(&self) -> Result<(), OpError> {
        let is_tag = matches!(
            self.reference,
            Reference::Element {
                part: Some(Part::Tag(_)),
                ..
            }
        );
        if self.own_anchor == Anchor::Baseline || (self.anchor == Anchor::Baseline && !is_tag) {
            return Err(OpError::InvalidRelation(
                "only a tag has a baseline".to_string(),
            ));
        }
        if let Reference::Element {
            part: Some(Part::Lines(first, last)),
            ..
        } = &self.reference
            && (*first == 0 || last < first)
        {
            return Err(OpError::InvalidRelation(format!(
                "lines {first} to {last} is not a valid range"
            )));
        }
        Ok(())
    }
}

/// Where an element is, in its parent's coordinates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "PlacementFile", into = "PlacementFile")]
pub enum Placement {
    Absolute {
        x: Coord,
        y: Coord,
    },
    Relative(Relative),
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

    pub fn is_relative(&self) -> bool {
        matches!(self, Placement::Relative(_))
    }

    pub(crate) fn validate(&self) -> Result<(), OpError> {
        match self {
            Placement::Absolute { .. } | Placement::Auto { .. } => Ok(()),
            Placement::Relative(relative) => relative.validate(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum PlacementFile {
    Absolute { x: Coord, y: Coord },
    Relative { at: Relative },
    AutoAligned { align_self: (Ratio, Ratio) },
    // Matches anything, so it must stay last: no position keys means automatic.
    Auto {},
}

impl From<PlacementFile> for Placement {
    fn from(file: PlacementFile) -> Placement {
        match file {
            PlacementFile::Absolute { x, y } => Placement::Absolute { x, y },
            PlacementFile::Relative { at } => Placement::Relative(at),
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
            Placement::Relative(at) => PlacementFile::Relative { at },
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
    pub(crate) name: Option<String>,
    pub(crate) placement: Placement,
    pub(crate) kind: ElementKind,
    pub(crate) transform: Transform,
    pub(crate) lifetime: Lifetime,
    pub(crate) tracks: BTreeMap<Property, Track>,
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
}

#[derive(Serialize)]
struct ElementOut<'a> {
    id: &'a ElementId,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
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
    pivot_x: Option<Coord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pivot_y: Option<Coord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    life: Option<&'a Lifetime>,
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
    pivot_x: Option<Coord>,
    #[serde(default)]
    pivot_y: Option<Coord>,
    #[serde(default)]
    life: Lifetime,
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
        };
        // Free groups have always written these. Other kinds, rows and columns write what is
        // not the default.
        let always = matches!(self.kind, ElementKind::Group(_)) && !self.kind.lays_out();
        let transform = self.transform;
        ElementOut {
            id: &self.id,
            name: self.name.as_deref(),
            kind: self.kind.name(),
            placement: self.placement.clone().into(),
            fields,
            scale_x: (always || transform.scale_x != Ratio::ONE).then_some(transform.scale_x),
            scale_y: (always || transform.scale_y != Ratio::ONE).then_some(transform.scale_y),
            rotation: (always || transform.rotation != Coord::ZERO).then_some(transform.rotation),
            opacity: (always || transform.opacity != Ratio::ONE).then_some(transform.opacity),
            pivot_x: transform.pivot_x,
            pivot_y: transform.pivot_y,
            life: (!self.lifetime.is_always()).then_some(&self.lifetime),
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
            id: file.id,
            name: file.name,
            placement: file.placement.into(),
            kind: file.kind,
            transform: Transform {
                scale_x: file.scale_x,
                scale_y: file.scale_y,
                rotation: file.rotation,
                opacity: file.opacity,
                pivot_x: file.pivot_x,
                pivot_y: file.pivot_y,
            },
            lifetime: file.life,
            tracks: file.tracks,
            children: file.children,
        })
    }
}

impl Element {
    pub fn new(id: ElementId, placement: Placement, kind: ElementKind) -> Element {
        Element {
            id,
            name: None,
            placement,
            kind,
            transform: Transform::identity(),
            lifetime: Lifetime::default(),
            tracks: BTreeMap::new(),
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

    pub fn with_name(mut self, name: Option<String>) -> Element {
        self.name = name;
        self
    }

    pub fn with_children(mut self, children: Vec<Element>) -> Element {
        self.children = children;
        self
    }

    pub fn id(&self) -> &ElementId {
        &self.id
    }
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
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

    /// Every relation of this element: its placement's, and a pinned path end's.
    pub fn relations(&self) -> Vec<&Relative> {
        let mut found = Vec::new();
        if let Placement::Relative(relative) = &self.placement {
            found.push(relative);
        }
        if let ElementKind::Path(path) = &self.kind
            && let Some(end) = &path.end
            && let Placement::Relative(relative) = &end.placement
        {
            found.push(relative);
        }
        found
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
        if let Some(name) = &self.name
            && !is_valid_element_name(name)
        {
            return Err(OpError::InvalidName(name.clone()));
        }
        if !self.children.is_empty() && !self.kind.can_have_children() {
            return Err(OpError::CannotHaveChildren(self.kind.name().to_string()));
        }

        if self.kind.lays_out() && self.children.iter().any(|c| c.placement.is_relative()) {
            return Err(OpError::PlacementInStack);
        }
        if self.kind.lays_out()
            && self
                .children
                .iter()
                .any(|c| c.tracks.contains_key(&Property::X) || c.tracks.contains_key(&Property::Y))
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
        check_own_anchor(&self.kind, &self.placement)?;
        self.placement.validate()?;
        self.transform.validate()?;
        self.kind.validate()
    }
}

/// Checks that a relation places what an element of this kind has: an open
/// path's start, or a box's anchor (research R-04).
pub(crate) fn check_own_anchor(kind: &ElementKind, placement: &Placement) -> Result<(), OpError> {
    let pinned = matches!(kind, ElementKind::Path(path) if path.is_pinned());
    // A pinned path's start is its placement, so it cannot be left to its parent.
    if pinned && matches!(placement, Placement::Auto { .. }) {
        return Err(OpError::InvalidRelation(
            "a pinned path's start needs a position".to_string(),
        ));
    }
    let Placement::Relative(relative) = placement else {
        return Ok(());
    };
    let open_path = matches!(kind, ElementKind::Path(path) if !path.shape().is_closed());
    let own = relative.own_anchor;
    let ok = match own {
        Anchor::End => false,
        Anchor::Start => open_path,
        _ => !pinned,
    };
    if ok {
        return Ok(());
    }
    Err(OpError::InvalidRelation(if pinned {
        "a pinned path's relation must place its start".to_string()
    } else if own == Anchor::End {
        "a relation places a path's start; its end has its own relation".to_string()
    } else {
        "only an open path has a start and an end".to_string()
    }))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    pub(crate) id: SceneId,
    pub(crate) name: String,
    pub(crate) elements: Vec<Element>,
    pub(crate) segments: Vec<Segment>,
    /// This scene's own background, or `None` for the project's.
    pub(crate) background: Option<ColorRef>,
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
                && let Ok(parsed) = markup::parse_text(t.markup())
            {
                for run in &parsed.runs {
                    color(run.style.color.as_ref());
                }
            }
        }
        ElementKind::Code(c) => color(Some(c.color())),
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
        }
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
        self.walk(&mut |e| {
            for key in e.tracks.values().flatten() {
                if let Some(&index) = order.get(&key.seg) {
                    durations[index] = durations[index].max(key.at);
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

    /// Whether `name` is an element ID, or the name of an element other than `except`.
    pub(crate) fn name_taken(&self, name: &str, except: Option<&ElementId>) -> bool {
        let mut taken = false;
        self.walk(&mut |e| {
            taken |=
                e.id.as_str() == name || (Some(&e.id) != except && e.name.as_deref() == Some(name));
        });
        taken
    }

    /// Checks that every relation has a target and that relations form no cycle.
    pub(crate) fn validate_relations(&self) -> Result<(), OpError> {
        let mut any_relation = false;
        let mut missing = None;
        let mut not_arrow = None;
        let mut needs_size = None;
        self.walk(&mut |e| {
            for relative in e.relations() {
                any_relation = true;
                let Some(id) = relative.reference.element_id() else {
                    continue;
                };
                match self.element(id) {
                    None => missing = Some(id.clone()),
                    Some(target) => {
                        let arrow_point = matches!(relative.anchor, Anchor::Start | Anchor::End);
                        let open_path = matches!(
                            &target.kind,
                            ElementKind::Path(path) if !path.shape().is_closed()
                        );
                        if arrow_point && !open_path {
                            not_arrow = Some(id.clone());
                        }
                        // A group without a fixed size is made from its children, so none of
                        // them can be placed relative to it.
                        let not_sized = matches!(
                            &target.kind,
                            ElementKind::Group(group) if group.w.is_none() || group.h.is_none()
                        );
                        if not_sized && id != &e.id && target.contains(&e.id) {
                            needs_size = Some(id.clone());
                        }
                    }
                }
            }
        });
        // A relative length along a row or column needs that run to have a fixed length: the run
        // is measured by adding its children up (FR-021a).
        self.walk(&mut |e| {
            let ElementKind::Group(group) = &e.kind else {
                return;
            };
            let Some(direction) = group.direction else {
                return;
            };
            let row = direction == Direction::Row;
            if (if row { group.w } else { group.h }).is_some() {
                return;
            }
            let along = |kind: &ElementKind| -> Option<Length> {
                match kind {
                    ElementKind::Rect(r) => Some(if row { r.w } else { r.h }),
                    ElementKind::Ellipse(el) => Some(if row { el.w } else { el.h }),
                    ElementKind::Image(image) => {
                        if row {
                            image.w
                        } else {
                            image.h
                        }
                    }
                    ElementKind::Group(g) => {
                        if row {
                            g.w
                        } else {
                            g.h
                        }
                    }
                    _ => None,
                }
            };
            if e.children
                .iter()
                .any(|c| along(&c.kind).is_some_and(Length::is_relative))
            {
                needs_size = Some(e.id.clone());
            }
        });
        if let Some(id) = needs_size {
            return Err(OpError::NeedsFixedSize(id.to_string()));
        }
        if let Some(id) = missing {
            return Err(OpError::UnknownElement(id.to_string()));
        }
        if let Some(id) = not_arrow {
            return Err(OpError::InvalidRelation(format!(
                "{id} is not an open path, so it has no start or end"
            )));
        }
        if !any_relation {
            return Ok(());
        }
        match eval::find_cycle(self) {
            None => Ok(()),
            Some(path) => Err(OpError::ReferenceCycle(
                path.iter()
                    .map(ElementId::as_str)
                    .collect::<Vec<_>>()
                    .join(", "),
            )),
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
        if !is_valid_scene_name(&self.name) {
            return Err(OpError::InvalidName(self.name.clone()));
        }
        let mut seen = HashSet::new();
        let mut names = Vec::new();
        let mut problem = Ok(());
        self.walk(&mut |e| {
            if problem.is_err() {
                return;
            }
            problem = e.validate_own();
            if problem.is_ok() && !seen.insert(e.id.as_str().to_string()) {
                problem = Err(OpError::NameCollision(e.id.to_string()));
            }
            if let Some(name) = &e.name {
                names.push(name.clone());
            }
        });
        problem?;
        self.validate_segments()?;
        self.validate_timing()?;
        for name in names {
            if !seen.insert(name.clone()) {
                return Err(OpError::NameCollision(name));
            }
        }
        self.validate_relations()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub(crate) settings: Settings,
    pub(crate) scenes: Vec<Scene>,
}

impl Document {
    /// Builds a document, checking every rule the op layer maintains.
    pub fn new(settings: Settings, scenes: Vec<Scene>) -> Result<Document, OpError> {
        if scenes.is_empty() {
            return Err(OpError::LastScene);
        }
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        for scene in &scenes {
            scene.validate()?;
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
