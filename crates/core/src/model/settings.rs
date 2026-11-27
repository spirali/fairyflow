//! Settings.

use super::*;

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
    /// The dash pattern of a new outline or line; empty is solid (feature 027).
    pub dash: Vec<Coord>,
    /// The line ends of a new outline or line.
    pub line_cap: LineCap,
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
            dash: Vec::new(),
            line_cap: LineCap::Flat,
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

    /// The outline a new shape gets: the default stroke color at the default width, or none.
    pub fn outline(&self) -> Option<Stroke> {
        self.stroke
            .clone()
            .filter(|_| self.stroke_width > Coord::ZERO)
            .map(|color| self.dressed(color, self.stroke_width))
    }

    /// The stroke of a new line or arrow: the stroke color (the fill without one), and the
    /// default width, 2 px when that is 0.
    pub fn line_stroke(&self) -> Stroke {
        let width = if self.stroke_width > Coord::ZERO {
            self.stroke_width
        } else {
            Coord::from_pixels(2)
        };
        self.dressed(
            self.stroke.clone().unwrap_or_else(|| self.fill.clone()),
            width,
        )
    }

    /// A new stroke with the default dashes and line ends.
    fn dressed(&self, color: ColorRef, width: Coord) -> Stroke {
        Stroke {
            dash: self.dash.clone(),
            line_cap: self.line_cap,
            ..Stroke::solid(color, width)
        }
    }

    /// A new rectangle at `(x, y)` and its console call (`Rect(x=…, y=…, w=…, h=…)`).
    pub fn new_rect(
        &self,
        id_for: impl FnOnce(&str) -> ElementId,
        (x, y): (Coord, Coord),
        (w, h): (Coord, Coord),
    ) -> (Element, ConsoleCall) {
        let kind = ElementKind::Rect(Rect::new(
            (w, h),
            Some(self.fill.clone()),
            self.outline(),
            self.corner_radius,
        ));
        (
            Element::new(id_for(kind.id_prefix()), Placement::at(x, y), kind),
            edit::rect_call(x, y, w, h),
        )
    }

    /// A new ellipse at `(x, y)` and its console call.
    pub fn new_ellipse(
        &self,
        id_for: impl FnOnce(&str) -> ElementId,
        (x, y): (Coord, Coord),
        (w, h): (Coord, Coord),
    ) -> (Element, ConsoleCall) {
        let kind = ElementKind::Ellipse(Ellipse::new(
            (w, h),
            Some(self.fill.clone()),
            self.outline(),
        ));
        (
            Element::new(id_for(kind.id_prefix()), Placement::at(x, y), kind),
            edit::ellipse_call(x, y, w, h),
        )
    }

    /// A new straight line from `(x, y)` by `(dx, dy)`, and its console call, which names the end
    /// on the slide as the console takes it.
    pub fn new_line(
        &self,
        id_for: impl FnOnce(&str) -> ElementId,
        (x, y): (Coord, Coord),
        (dx, dy): (Coord, Coord),
    ) -> (Element, ConsoleCall) {
        let kind = ElementKind::Path(Path::line((dx, dy), self.line_stroke()));
        (
            Element::new(id_for(kind.id_prefix()), Placement::at(x, y), kind),
            edit::line_call(x, y, dx, dy),
        )
    }

    /// A new image at `(x, y)`, with the sides that were given, and its console call.
    pub fn new_image(
        &self,
        id_for: impl FnOnce(&str) -> ElementId,
        path: &str,
        (x, y): (Coord, Coord),
        (w, h): (Option<Coord>, Option<Coord>),
    ) -> (Element, ConsoleCall) {
        let kind = ElementKind::Image(Image::new(path, w, h));
        (
            Element::new(id_for(kind.id_prefix()), Placement::at(x, y), kind),
            edit::image_call(path, x, y, w, h),
        )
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

pub(super) fn coord(value: f64) -> Coord {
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
