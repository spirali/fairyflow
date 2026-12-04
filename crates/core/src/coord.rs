//! Fixed-point coordinates: an `i32` count of hundredths of a logical pixel.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::ops::{Add, Neg, Sub};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Coord(i32);

#[derive(Debug, Error, PartialEq, Eq)]
#[error("coordinate is not a finite number within range")]
pub struct CoordError;

impl Coord {
    pub const ZERO: Coord = Coord(0);

    pub const fn from_hundredths(hundredths: i32) -> Coord {
        Coord(hundredths)
    }

    pub const fn from_pixels(pixels: i32) -> Coord {
        Coord(pixels * 100)
    }

    pub const fn hundredths(self) -> i32 {
        self.0
    }

    /// Rounds to the nearest hundredth, refusing NaN, infinity and out-of-range values.
    pub fn from_f64(value: f64) -> Result<Coord, CoordError> {
        let scaled = (value * 100.0).round();
        if scaled.is_finite() && scaled >= f64::from(i32::MIN) && scaled <= f64::from(i32::MAX) {
            Ok(Coord(scaled as i32))
        } else {
            Err(CoordError)
        }
    }

    pub fn to_f64(self) -> f64 {
        f64::from(self.0) / 100.0
    }

    pub fn checked_add(self, other: Coord) -> Option<Coord> {
        self.0.checked_add(other.0).map(Coord)
    }
}

impl Add for Coord {
    type Output = Coord;
    fn add(self, other: Coord) -> Coord {
        Coord(self.0.saturating_add(other.0))
    }
}

impl Sub for Coord {
    type Output = Coord;
    fn sub(self, other: Coord) -> Coord {
        Coord(self.0.saturating_sub(other.0))
    }
}

impl Neg for Coord {
    type Output = Coord;
    fn neg(self) -> Coord {
        Coord(self.0.saturating_neg())
    }
}

impl fmt::Display for Coord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_f64())
    }
}

impl Serialize for Coord {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0 % 100 == 0 {
            serializer.serialize_i32(self.0 / 100)
        } else {
            serializer.serialize_f64(self.to_f64())
        }
    }
}

impl<'de> Deserialize<'de> for Coord {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Coord, D::Error> {
        let value = f64::deserialize(deserializer)?;
        Coord::from_f64(value).map_err(serde::de::Error::custom)
    }
}

/// A proportion such as a scale or an opacity, stored in ten-thousandths so
/// that written files stay deterministic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Ratio(i32);

impl Ratio {
    pub const ONE: Ratio = Ratio(10_000);
    pub const ZERO: Ratio = Ratio(0);

    pub const fn from_ten_thousandths(value: i32) -> Ratio {
        Ratio(value)
    }

    pub const fn ten_thousandths(self) -> i32 {
        self.0
    }

    pub fn from_f64(value: f64) -> Result<Ratio, CoordError> {
        let scaled = (value * 10_000.0).round();
        if scaled.is_finite() && scaled >= f64::from(i32::MIN) && scaled <= f64::from(i32::MAX) {
            Ok(Ratio(scaled as i32))
        } else {
            Err(CoordError)
        }
    }

    pub fn to_f64(self) -> f64 {
        f64::from(self.0) / 10_000.0
    }
}

impl Serialize for Ratio {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0 % 10_000 == 0 {
            serializer.serialize_i32(self.0 / 10_000)
        } else {
            serializer.serialize_f64(self.to_f64())
        }
    }
}

impl<'de> Deserialize<'de> for Ratio {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Ratio, D::Error> {
        let value = f64::deserialize(deserializer)?;
        Ratio::from_f64(value).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(hundredths: i32) -> String {
        serde_json::to_string(&Coord::from_hundredths(hundredths)).unwrap()
    }

    #[test]
    fn writes_at_most_two_decimals_and_no_trailing_zeros() {
        assert_eq!(written(8000), "80");
        assert_eq!(written(12050), "120.5");
        assert_eq!(written(12345), "123.45");
        assert_eq!(written(-5), "-0.05");
    }

    #[test]
    fn every_value_survives_a_round_trip() {
        for h in [0, 1, 7, 29, 57, 99, 101, 1_000_001, -33, i32::MAX, i32::MIN] {
            let c = Coord::from_hundredths(h);
            let back: Coord = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
            assert_eq!(c, back);
        }
    }

    #[test]
    fn rejects_values_that_cannot_be_stored() {
        assert!(Coord::from_f64(f64::NAN).is_err());
        assert!(Coord::from_f64(f64::INFINITY).is_err());
        assert!(Coord::from_f64(1e12).is_err());
    }

    #[test]
    fn rounds_to_the_nearest_hundredth() {
        assert_eq!(Coord::from_f64(1.234).unwrap().hundredths(), 123);
        assert_eq!(Coord::from_f64(1.236).unwrap().hundredths(), 124);
    }
}
