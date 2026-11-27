//! Settings.

use super::*;
use crate::style::{Style, Theme};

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

/// Font folders and generic-family aliases (`[fonts]`).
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
    /// The slide background of scenes that set none.
    pub background: ColorRef,
    /// How long a recorded transition takes, in milliseconds.
    pub transition_ms: u32,
    pub transition_ease: Ease,
    pub fonts: FontSettings,
    /// The project constants (`[constants]`), in file order. Expressions read them by name, and
    /// the color constants are the project colors.
    pub constants: Vec<(String, ConstValue)>,
    /// The styles (`[styles.<name>]`), in file order (feature 028).
    pub styles: Vec<(String, Style)>,
    /// The program for each file extension, lower case without the dot, as a
    /// program and its arguments. Extensions not listed use the defaults.
    pub editors: std::collections::BTreeMap<String, Vec<String>>,
}

/// The background of a new dark project.
pub const BUILTIN_BACKGROUND: Color = Color::from_rgba8(0x14, 0x15, 0x1f, 0xff);

impl Default for Settings {
    fn default() -> Settings {
        Settings::themed(Theme::Dark)
    }
}

/// A value in `[constants]`: its type comes only from how it is written.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ConstValue {
    Number(Ratio),
    Color(Color),
    Bool(bool),
    Str(String),
    Point(Coord, Coord),
    /// A dash pattern: lengths of dashes and gaps in turn.
    Dash(Vec<Coord>),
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
            ConstValue::Dash(lengths) => Value::Dash(lengths.as_slice().into()),
        }
    }

    /// The color of a color constant.
    pub fn color(&self) -> Option<Color> {
        match self {
            ConstValue::Color(color) => Some(*color),
            _ => None,
        }
    }
}

/// Drawn for a color name the project does not define, so the mistake is visible.
pub const UNKNOWN_COLOR: Color = Color::from_rgba8(0xff, 0x00, 0xff, 0xff);

impl Settings {
    /// A new project's settings for a dark or a light look.
    pub fn themed(theme: Theme) -> Settings {
        let background = match theme {
            Theme::Dark => BUILTIN_BACKGROUND,
            Theme::Light => Color::from_rgba8(0xff, 0xff, 0xff, 0xff),
        };
        Settings {
            resolution: (1920, 1080),
            background: background.into(),
            transition_ms: 500,
            transition_ease: Ease::EaseInOut,
            fonts: FontSettings::default(),
            constants: Vec::new(),
            styles: crate::style::theme_styles(theme),
            editors: Default::default(),
        }
    }

    /// The constant called `name`.
    pub fn constant(&self, name: &str) -> Option<&ConstValue> {
        self.constants
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, value)| value)
    }

    /// The color constants, in file order.
    pub fn color_constants(&self) -> impl Iterator<Item = (&str, Color)> {
        self.constants
            .iter()
            .filter_map(|(name, value)| Some((name.as_str(), value.color()?)))
    }

    /// The style called `name`.
    pub fn style(&self, name: &str) -> Option<&Style> {
        self.styles
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, style)| style)
    }

    /// The concrete color of `color`; an undefined name gives [`UNKNOWN_COLOR`].
    pub fn resolve(&self, color: &ColorRef) -> Color {
        color.resolve(&self.constants).unwrap_or(UNKNOWN_COLOR)
    }

    /// Whether `color` is a literal or names a color constant.
    pub fn defines(&self, color: &ColorRef) -> bool {
        color.resolve(&self.constants).is_some()
    }

    /// The background's color name, if it names one that is no color constant.
    pub fn unknown_color(&self) -> Option<String> {
        (!self.defines(&self.background))
            .then(|| self.background.name().map(str::to_string))
            .flatten()
    }
}
