//! Content.

use super::*;

/// The style of a whole text or code element, beneath any markup spans. Every field is concrete:
/// the document derives it from the element's style link (feature 028). The default is the
/// built-in style of text.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TextStyle {
    pub font: String,
    pub size: Coord,
    /// 1 to 1000, as markup's `weight`.
    pub weight: u16,
    pub italic: bool,
    pub color: ColorRef,
}

impl TextStyle {
    pub(super) fn validate(&self) -> Result<(), OpError> {
        if self.font.trim().is_empty() {
            return Err(OpError::missing_value("font"));
        }
        if self.size <= Coord::ZERO {
            return Err(OpError::InvalidValue {
                member: "size",
                reason: "must be greater than 0".to_string(),
            });
        }
        check_weight(f64::from(self.weight)).map(|_| ())
    }
}

impl Default for TextStyle {
    fn default() -> TextStyle {
        TextStyle {
            font: BUILTIN_TEXT_FONT.to_string(),
            size: coord(BUILTIN_TEXT_SIZE),
            weight: BUILTIN_WEIGHT,
            italic: false,
            color: BUILTIN_TEXT_COLOR.into(),
        }
    }
}

fn coord(value: f64) -> Coord {
    Coord::from_f64(value).expect("built-in sizes are valid coordinates")
}

fn builtin_theme() -> String {
    BUILTIN_THEME.to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Text {
    pub(crate) markup: String,
    /// Derived from the element's style link, so not part of the file.
    #[serde(skip)]
    pub(crate) style: TextStyle,
    /// Whether `<text …>` runs are read (the default). Off, the markup is plain text with
    /// `«name:…»` tags only. Stored only when `false` (feature 022).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub(crate) rich: bool,
}

impl Text {
    pub fn new(markup: impl Into<String>, style: TextStyle) -> Text {
        Text {
            markup: markup.into(),
            style,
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
        &self.style.font
    }
    pub fn size(&self) -> Coord {
        self.style.size
    }
    pub fn weight(&self) -> u16 {
        self.style.weight
    }
    pub fn italic(&self) -> bool {
        self.style.italic
    }
    pub fn color(&self) -> &ColorRef {
        &self.style.color
    }
    pub fn style(&self) -> TextStyle {
        self.style.clone()
    }

    /// The same text with other markup and the same style.
    pub fn with_markup(&self, markup: impl Into<String>) -> Text {
        Text::new(markup, self.style()).with_rich(self.rich)
    }

    pub(super) fn validate(&self) -> Result<(), OpError> {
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
    /// Derived from the element's style link, as `style` is.
    #[serde(skip, default = "builtin_theme")]
    pub(crate) theme: String,
    #[serde(skip)]
    pub(crate) style: TextStyle,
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
            style,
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
        &self.style.font
    }
    pub fn size(&self) -> Coord {
        self.style.size
    }
    pub fn weight(&self) -> u16 {
        self.style.weight
    }
    pub fn italic(&self) -> bool {
        self.style.italic
    }
    pub fn color(&self) -> &ColorRef {
        &self.style.color
    }
    pub fn style(&self) -> TextStyle {
        self.style.clone()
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

    pub(super) fn validate(&self) -> Result<(), OpError> {
        self.style().validate()?;
        check(!self.theme.trim().is_empty())?;
        self.parsed().map(|_| ()).map_err(OpError::InvalidMarkup)
    }
}

/// A formula in Typst math syntax, what goes between `$…$` in a Typst document (feature 031).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Math {
    /// May be empty. Core cannot typeset, so any text is kept as written; the hosts refuse
    /// source that does not typeset.
    pub source: String,
    /// Derived from the element's style link. Only the color and size are read.
    #[serde(skip)]
    pub style: TextStyle,
}

impl Math {
    pub fn new(source: impl Into<String>, style: TextStyle) -> Math {
        Math {
            source: source.into(),
            style,
        }
    }

    /// The same formula element with other source and the same style.
    pub fn with_source(&self, source: impl Into<String>) -> Math {
        Math::new(source, self.style.clone())
    }

    pub(super) fn validate(&self) -> Result<(), OpError> {
        self.style.validate()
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

    pub(super) fn validate(&self) -> Result<(), OpError> {
        check(
            self.w.is_none_or(size_is_valid)
                && self.h.is_none_or(size_is_valid)
                && !self.path.is_empty(),
        )
    }
}
