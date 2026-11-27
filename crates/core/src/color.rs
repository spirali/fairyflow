//! Colors, always written as lowercase `#rrggbbaa`.

use crate::model::ConstValue;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color([u8; 4]);

#[derive(Debug, Error, PartialEq, Eq)]
#[error("invalid color: {0}")]
pub struct ColorError(String);

impl Color {
    /// The color a fraction `u` of the way from `self` to `to`, each channel rounded (feature
    /// 024: the one formula for tracks, bakes and the `mix` function).
    pub fn mix(self, to: Color, u: f64) -> Color {
        let (from, to) = (self.rgba8(), to.rgba8());
        let channel = |i: usize| {
            (f64::from(from[i]) + (f64::from(to[i]) - f64::from(from[i])) * u).round() as u8
        };
        Color::from_rgba8(channel(0), channel(1), channel(2), channel(3))
    }

    pub const fn from_rgba8(r: u8, g: u8, b: u8, a: u8) -> Color {
        Color([r, g, b, a])
    }

    pub fn parse(text: &str) -> Result<Color, ColorError> {
        let parsed = csscolorparser::parse(text).map_err(|_| ColorError(text.to_string()))?;
        Ok(Color(parsed.to_rgba8()))
    }

    pub const fn rgba8(self) -> [u8; 4] {
        self.0
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b, a] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Color, D::Error> {
        let text = String::deserialize(deserializer)?;
        Color::parse(&text).map_err(serde::de::Error::custom)
    }
}

/// A color as stored in the document: a concrete color, or the name of a project color
/// (feature 015). Both are written as one string: `#rrggbbaa` or the bare name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ColorRef {
    Literal(Color),
    Named(String),
}

/// Whether `text` can name a project color: `[a-z_][a-z0-9_-]*`.
pub fn is_color_name(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

impl ColorRef {
    /// CSS color syntax gives a literal (so `red` is always red); otherwise a valid name gives a
    /// reference to a project color.
    pub fn parse(text: &str) -> Result<ColorRef, ColorError> {
        if let Ok(color) = Color::parse(text) {
            return Ok(ColorRef::Literal(color));
        }
        if is_color_name(text) || crate::ids::is_valid_element_name(text) {
            return Ok(ColorRef::Named(text.to_string()));
        }
        Err(ColorError(text.to_string()))
    }

    /// The concrete color, looking names up among the color constants. `None` for a name that
    /// is no color constant.
    pub fn resolve(&self, constants: &[(String, ConstValue)]) -> Option<Color> {
        match self {
            ColorRef::Literal(color) => Some(*color),
            ColorRef::Named(name) => constants
                .iter()
                .find(|(n, _)| n == name)
                .and_then(|(_, value)| value.color()),
        }
    }

    /// The project color this refers to, if any.
    pub fn name(&self) -> Option<&str> {
        match self {
            ColorRef::Literal(_) => None,
            ColorRef::Named(name) => Some(name),
        }
    }

    pub fn literal(&self) -> Option<Color> {
        match self {
            ColorRef::Literal(color) => Some(*color),
            ColorRef::Named(_) => None,
        }
    }
}

impl From<Color> for ColorRef {
    fn from(color: Color) -> ColorRef {
        ColorRef::Literal(color)
    }
}

impl From<Color> for Option<ColorRef> {
    fn from(color: Color) -> Option<ColorRef> {
        Some(ColorRef::Literal(color))
    }
}

impl fmt::Display for ColorRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ColorRef::Literal(color) => color.fmt(f),
            ColorRef::Named(name) => f.write_str(name),
        }
    }
}

impl Serialize for ColorRef {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for ColorRef {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<ColorRef, D::Error> {
        let text = String::deserialize(deserializer)?;
        ColorRef::parse(&text).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_to_lowercase_rrggbbaa() {
        assert_eq!(Color::parse("#ABC").unwrap().to_string(), "#aabbccff");
        assert_eq!(Color::parse("red").unwrap().to_string(), "#ff0000ff");
        assert_eq!(Color::parse("#968AE0FF").unwrap().to_string(), "#968ae0ff");
    }

    #[test]
    fn rejects_nonsense() {
        assert!(Color::parse("not a color").is_err());
    }

    #[test]
    fn color_refs_are_literals_or_names() {
        for (text, written) in [
            ("red", "#ff0000ff"),
            ("#f00", "#ff0000ff"),
            ("#968AE0FF", "#968ae0ff"),
        ] {
            let parsed = ColorRef::parse(text).unwrap();
            assert!(matches!(parsed, ColorRef::Literal(_)), "{text}");
            assert_eq!(parsed.to_string(), written);
        }
        for name in ["accent", "brand_2", "a-b", "_x", "Accent"] {
            let parsed = ColorRef::parse(name).unwrap();
            assert_eq!(parsed, ColorRef::Named(name.to_string()));
            assert_eq!(
                serde_json::to_string(&parsed).unwrap(),
                format!("\"{name}\"")
            );
        }
        for bad in ["2nd", "", "a b"] {
            assert!(ColorRef::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn color_refs_resolve_through_the_palette() {
        let orange = Color::from_rgba8(255, 165, 0, 255);
        let palette = vec![("accent".to_string(), ConstValue::Color(orange))];
        assert_eq!(
            ColorRef::parse("accent").unwrap().resolve(&palette),
            Some(orange)
        );
        assert_eq!(ColorRef::parse("nosuch").unwrap().resolve(&palette), None);
        let red = Color::from_rgba8(255, 0, 0, 255);
        assert_eq!(ColorRef::from(red).resolve(&palette), Some(red));
    }
}
