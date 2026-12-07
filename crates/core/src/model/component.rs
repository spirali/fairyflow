//! Component.

use super::*;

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
    /// The values the generator reported with its output, sorted by name (feature 035).
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "output_values")]
    pub outputs: Vec<OutputValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bake: Option<ComponentBake>,
}

/// A named value a generator reports next to its children: `c.output("theta", 90)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputValue {
    pub name: String,
    pub value: Value,
}

impl OutputValue {
    pub fn new(name: impl Into<String>, value: Value) -> OutputValue {
        OutputValue {
            name: name.into(),
            value,
        }
    }

    /// Whether `value` can be an output: a number, bool, string or color.
    pub fn accepts(value: &Value) -> bool {
        matches!(
            value,
            Value::Number(_) | Value::Bool(_) | Value::Str(_) | Value::Color(_)
        )
    }
}

/// Checks a list of output values: sorted by name, valid unique names (not `previous` or
/// `at_end`), and values of a type an output can hold.
pub fn validate_output_values(values: &[OutputValue]) -> Result<(), OpError> {
    for pair in values.windows(2) {
        if pair[0].name >= pair[1].name {
            return Err(OpError::InvalidName(pair[1].name.clone()));
        }
    }
    for item in values {
        if !is_valid_member_name(&item.name) || matches!(item.name.as_str(), "previous" | "at_end")
        {
            return Err(OpError::InvalidName(item.name.clone()));
        }
        if !OutputValue::accepts(&item.value) {
            return Err(OpError::InvalidBinding(format!(
                "output {} must be a number, bool, string or color",
                item.name
            )));
        }
    }
    Ok(())
}

/// Output values are written as an object, in name order, and read back in that order. A string
/// stays a string (it is never read as a color); a color is written `{"color": "#rrggbbaa"}`.
pub mod output_values {
    use super::OutputValue;
    use crate::color::ColorRef;
    use crate::coord::Ratio;
    use crate::track::Value;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    #[derive(Serialize, Deserialize)]
    #[serde(untagged)]
    enum Wire {
        Number(Ratio),
        Bool(bool),
        Text(String),
        Color { color: ColorRef },
    }

    pub fn serialize<S: Serializer>(values: &[OutputValue], s: S) -> Result<S::Ok, S::Error> {
        let map: BTreeMap<&str, Wire> = values
            .iter()
            .filter_map(|v| {
                let wire = match &v.value {
                    Value::Number(n) => Wire::Number(*n),
                    Value::Bool(b) => Wire::Bool(*b),
                    Value::Str(t) => Wire::Text(t.clone()),
                    Value::Color(c) => Wire::Color { color: c.clone() },
                    _ => return None,
                };
                Some((v.name.as_str(), wire))
            })
            .collect();
        map.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<OutputValue>, D::Error> {
        let map = BTreeMap::<String, Wire>::deserialize(d)?;
        Ok(map
            .into_iter()
            .map(|(name, wire)| OutputValue {
                name,
                value: match wire {
                    Wire::Number(n) => Value::Number(n),
                    Wire::Bool(b) => Value::Bool(b),
                    Wire::Text(t) => Value::Str(t),
                    Wire::Color { color } => Value::Color(color),
                },
            })
            .collect())
    }
}

impl Component {
    pub(super) fn validate(&self) -> Result<(), OpError> {
        if !is_valid_element_name(&self.generator) {
            return Err(OpError::InvalidName(self.generator.clone()));
        }
        check(self.w > Coord::ZERO && self.h > Coord::ZERO)
    }

    /// The rules that need the component's own element: names, nesting and ports.
    pub(super) fn validate_inside(&self, element: &Element) -> Result<(), OpError> {
        let mut names = HashSet::new();
        for param in &self.params {
            if !is_valid_member_name(&param.name)
                || !names.insert(param.name.as_str())
                || element
                    .children
                    .iter()
                    .any(|c| c.name() == Some(param.name.as_str()))
            {
                return Err(OpError::InvalidName(param.name.clone()));
            }
        }
        // Outputs have their own namespace (`s.outputs.theta`), so one may share a parameter's
        // name: `theta` is both what a segment starts from and what it ends at.
        validate_output_values(&self.outputs)?;
        for port in &self.ports {
            if !is_valid_member_name(&port.name) || !names.insert(port.name.as_str()) {
                return Err(OpError::InvalidName(port.name.clone()));
            }
            if let PortAt::Anchor { child, .. } = &port.at {
                let mut level: &[Element] = &element.children;
                let mut found = !child.is_empty();
                for step in child {
                    match level.iter().find(|c| c.name() == Some(step.as_str())) {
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
            outputs: Vec::new(),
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
    /// The allowed values of a choice parameter, in declaration order. Empty for a plain one.
    pub choices: Vec<String>,
    /// Read from an earlier segment's outputs (`outputs.previous.x`); it wins over `value`
    /// wherever it has something to read, and `value` stands elsewhere (feature 035).
    pub carry: Option<Expr>,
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
            choices: Vec::new(),
            carry: None,
        }
    }

    pub fn list(name: impl Into<String>, item: VarType, values: Vec<Value>) -> Param {
        Param {
            name: name.into(),
            ty: ParamType::List(item),
            value: ParamValue::List(values),
            choices: Vec::new(),
            carry: None,
        }
    }

    /// The message for a value outside the choices.
    pub fn not_a_choice(&self, value: &str) -> String {
        format!(
            "parameter {}: '{}' is not one of {}",
            self.name,
            value,
            self.choices.join(", ")
        )
    }

    fn validate_choices(&self) -> Result<(), OpError> {
        if self.choices.is_empty() {
            return Ok(());
        }
        if self.ty != ParamType::Str {
            return Err(OpError::InvalidKey(format!(
                "parameter {}: choices need a string parameter",
                self.name
            )));
        }
        let mut seen = HashSet::new();
        if !self.choices.iter().all(|c| seen.insert(c.as_str())) {
            return Err(OpError::InvalidKey(format!(
                "parameter {}: choices must be distinct",
                self.name
            )));
        }
        let bad = |v: &Value| match v {
            Value::Str(s) => (!self.choices.contains(s)).then(|| s.clone()),
            _ => Some(String::new()),
        };
        if let ParamValue::Scalar(var) = &self.value {
            let mut found = None;
            match var {
                VarValue::Const(v) => found = bad(v),
                VarValue::Keys(keys) => {
                    for key in keys {
                        if let Some(b) = bad(&key.v) {
                            found = Some(b);
                            break;
                        }
                    }
                }
                VarValue::Expr(_) => {}
            }
            if let Some(b) = found {
                return Err(OpError::InvalidKey(self.not_a_choice(&b)));
            }
        }
        Ok(())
    }

    fn validate_carry(&self) -> Result<(), OpError> {
        let Some(carry) = &self.carry else {
            return Ok(());
        };
        if matches!(self.ty, ParamType::List(_)) {
            return Err(OpError::InvalidBinding(
                "list parameters are set as a whole, not keyed or bound".to_string(),
            ));
        }
        if !reads_earlier_segment(carry.ast()) {
            return Err(OpError::InvalidBinding(format!(
                "a carry reads an earlier segment (outputs.previous or outputs.at_end(...)); use q.params.{0} = expr(...) for a plain binding",
                self.name
            )));
        }
        Ok(())
    }

    pub(crate) fn validate(&self, order: &track::SegmentOrder<'_>) -> Result<(), OpError> {
        self.validate_choices()?;
        self.validate_carry()?;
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

/// Whether an expression reads `outputs.previous` or `outputs.at_end(..)`.
fn reads_earlier_segment(ast: &crate::expr::ast::Ast) -> bool {
    use crate::expr::ast::Node;
    let mut found = false;
    ast.walk(&mut |node| {
        if let Node::Member(inner, name, _) = &node.node
            && matches!(name.as_str(), "previous" | "at_end")
            && matches!(&inner.node, Node::Member(_, outputs, _) if outputs == "outputs")
        {
            found = true;
        }
    });
    found
}

#[derive(Serialize)]
#[serde(untagged)]
pub(super) enum ParamValueOut<'a> {
    One(&'a Value),
    Many(&'a [Value]),
}

#[derive(Serialize)]
pub(super) struct ParamOut<'a> {
    pub(super) name: &'a str,
    #[serde(rename = "type")]
    pub(super) ty: ParamType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) value: Option<ParamValueOut<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) keys: Option<&'a Track>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) expr: Option<&'a Expr>,
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    pub(super) choices: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) carry: Option<&'a Expr>,
}

impl Serialize for Param {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut out = ParamOut {
            name: &self.name,
            ty: self.ty,
            value: None,
            keys: None,
            expr: None,
            choices: &self.choices,
            carry: self.carry.as_ref(),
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
        let choices: Vec<String> = match file.remove("choices") {
            None | Some(serde_json::Value::Null) => Vec::new(),
            Some(v) => serde_json::from_value(v).map_err(D::Error::custom)?,
        };
        let carry: Option<Expr> = match file.remove("carry") {
            None | Some(serde_json::Value::Null) => None,
            Some(v) => Some(serde_json::from_value(v).map_err(D::Error::custom)?),
        };
        match ty {
            ParamType::List(item) => {
                if carry.is_some() {
                    return Err(D::Error::custom("a list parameter has no `carry`"));
                }
                if !choices.is_empty() {
                    return Err(D::Error::custom("a list parameter has no `choices`"));
                }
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
                    choices,
                    carry: None,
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
                    choices,
                    carry,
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
