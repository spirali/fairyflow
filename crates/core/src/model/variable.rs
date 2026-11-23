//! Variable.

use super::*;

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
pub(super) struct VariableOut<'a> {
    #[serde(rename = "type")]
    pub(super) ty: VarType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) value: Option<&'a Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) keys: Option<&'a Track>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) expr: Option<&'a Expr>,
}

#[derive(Deserialize)]
pub(super) struct KeyIn {
    pub(super) seg: SegmentId,
    pub(super) at: u32,
    pub(super) v: serde_json::Value,
    pub(super) ease: Ease,
}

#[derive(Deserialize)]
pub(super) struct ExprIn {
    #[serde(rename = "=")]
    pub(super) text: String,
    pub(super) fallback: serde_json::Value,
}

#[derive(Deserialize)]
pub(super) struct VariableIn {
    #[serde(rename = "type")]
    pub(super) ty: VarType,
    #[serde(default)]
    pub(super) value: Option<serde_json::Value>,
    #[serde(default)]
    pub(super) keys: Option<Vec<KeyIn>>,
    #[serde(default)]
    pub(super) expr: Option<ExprIn>,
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
