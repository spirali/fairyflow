//! Linear gradient fills (feature 033): an angle and a list of `(position, color)` stops.
//!
//! Written as `{"linear": {"angle": <n>, "stops": [[<pos>, "<color>"], ...]}}`, so a later
//! radial gradient can be `{"radial": …}` without changing this form.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::color::ColorRef;
use crate::coord::Ratio;
use crate::op::OpError;

/// One color stop: a position along the gradient line, from 0 to 1, and its color.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Stop {
    pub pos: Ratio,
    pub color: ColorRef,
}

/// A linear gradient. The angle is in degrees, CSS convention: 0° runs bottom to top, and
/// angles go clockwise. It is stored as typed; the evaluator takes it modulo 360.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Gradient {
    pub angle: Ratio,
    pub stops: Vec<Stop>,
}

fn invalid(reason: String) -> OpError {
    OpError::InvalidValue {
        member: "fill",
        reason,
    }
}

fn number(value: Ratio) -> String {
    let v = value.to_f64();
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

impl Gradient {
    /// Checks the document rules: at least one stop, every position from 0 to 1, positions
    /// non-decreasing (equal positions give a sharp edge). A `Ratio` angle is always finite.
    pub fn validate(&self) -> Result<(), OpError> {
        if self.stops.is_empty() {
            return Err(invalid("needs at least one stop".to_string()));
        }
        for (i, stop) in self.stops.iter().enumerate() {
            if stop.pos < Ratio::ZERO || stop.pos > Ratio::ONE {
                return Err(invalid(format!(
                    "stop {} position must be from 0 to 1, got {}",
                    i + 1,
                    number(stop.pos)
                )));
            }
        }
        for pair in self.stops.windows(2) {
            if pair[1].pos < pair[0].pos {
                return Err(invalid(format!(
                    "stop positions must not decrease ({} after {})",
                    number(pair[1].pos),
                    number(pair[0].pos)
                )));
            }
        }
        Ok(())
    }

    /// Reads the wire form (`{"linear": {...}}`), reporting problems as `fill` errors with the
    /// validation reasons, so every edit surface shows the same message.
    pub fn from_json(value: &serde_json::Value) -> Result<Gradient, OpError> {
        let wire: Wire = serde_json::from_value(value.clone())
            .map_err(|e| invalid(format!("not a gradient: {e}")))?;
        let mut stops = Vec::with_capacity(wire.linear.stops.len());
        for (i, (pos, color)) in wire.linear.stops.into_iter().enumerate() {
            let color = ColorRef::parse(&color).map_err(|_| {
                invalid(format!(
                    "stop {} color: not a color or constant: '{color}'",
                    i + 1
                ))
            })?;
            stops.push(Stop { pos, color });
        }
        let gradient = Gradient {
            angle: wire.linear.angle,
            stops,
        };
        gradient.validate()?;
        Ok(gradient)
    }

    pub fn colors(&self) -> impl Iterator<Item = &ColorRef> {
        self.stops.iter().map(|s| &s.color)
    }

    pub fn colors_mut(&mut self) -> impl Iterator<Item = &mut ColorRef> {
        self.stops.iter_mut().map(|s| &mut s.color)
    }

    /// Whether the stops sit evenly from 0 to 1 (a single stop at 0 counts), which lets the
    /// echo leave the positions out.
    pub fn evenly_spaced(&self) -> bool {
        let n = self.stops.len();
        match n {
            0 => false,
            1 => self.stops[0].pos == Ratio::ZERO,
            _ => {
                self.stops.iter().enumerate().all(|(i, s)| {
                    (s.pos.to_f64() - i as f64 / (n - 1) as f64).abs() <= 1e-9 + 0.5e-4
                })
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireLinear {
    angle: Ratio,
    stops: Vec<(Ratio, String)>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    linear: WireLinear,
}

impl Serialize for Gradient {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Wire {
            linear: WireLinear {
                angle: self.angle,
                stops: self
                    .stops
                    .iter()
                    .map(|s| (s.pos, s.color.to_string()))
                    .collect(),
            },
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Gradient {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Gradient, D::Error> {
        let wire = Wire::deserialize(deserializer)?;
        let mut stops = Vec::with_capacity(wire.linear.stops.len());
        for (pos, color) in wire.linear.stops {
            let color = ColorRef::parse(&color).map_err(serde::de::Error::custom)?;
            stops.push(Stop { pos, color });
        }
        let gradient = Gradient {
            angle: wire.linear.angle,
            stops,
        };
        gradient
            .validate()
            .map_err(|e| serde::de::Error::custom(e.to_string()))?;
        Ok(gradient)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stops(positions: &[f64]) -> Gradient {
        Gradient {
            angle: Ratio::ZERO,
            stops: positions
                .iter()
                .map(|&p| Stop {
                    pos: Ratio::from_f64(p).unwrap(),
                    color: ColorRef::parse("red").unwrap(),
                })
                .collect(),
        }
    }

    fn reason(g: &Gradient) -> String {
        match g.validate() {
            Err(OpError::InvalidValue { member, reason }) => {
                assert_eq!(member, "fill");
                reason
            }
            other => panic!("expected InvalidValue, got {other:?}"),
        }
    }

    #[test]
    fn round_trips_the_exact_json() {
        let text =
            r##"{"linear":{"angle":90,"stops":[[0,"accent"],[0.3,"#ff6347ff"],[1,"#ffd70080"]]}}"##;
        let g: Gradient = serde_json::from_str(text).unwrap();
        assert_eq!(g.stops[0].color, ColorRef::Named("accent".into()));
        assert_eq!(serde_json::to_string(&g).unwrap(), text);
    }

    #[test]
    fn validate_failures() {
        assert_eq!(reason(&stops(&[])), "needs at least one stop");
        assert_eq!(
            reason(&stops(&[0.0, 1.5])),
            "stop 2 position must be from 0 to 1, got 1.5"
        );
        assert_eq!(
            reason(&stops(&[0.8, 0.6])),
            "stop positions must not decrease (0.6 after 0.8)"
        );
        assert!(stops(&[0.0, 0.3, 0.3, 1.0]).validate().is_ok());
        assert!(serde_json::from_str::<Gradient>(r#"{"linear":{"angle":0,"stops":[]}}"#).is_err());
        assert!(
            serde_json::from_str::<Gradient>(r##"{"linear":{"angle":0,"stops":[[0,"#"]]}}"##)
                .is_err()
        );
    }

    #[test]
    fn evenly_spaced() {
        assert!(stops(&[0.0, 1.0]).evenly_spaced());
        assert!(stops(&[0.0, 0.5, 1.0]).evenly_spaced());
        assert!(!stops(&[0.0, 0.3, 1.0]).evenly_spaced());
    }
}
