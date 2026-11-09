//! Colors, always written as lowercase `#rrggbbaa`.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color([u8; 4]);

#[derive(Debug, Error, PartialEq, Eq)]
#[error("invalid color: {0}")]
pub struct ColorError(String);

impl Color {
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
}
