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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bake: Option<ComponentBake>,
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
        }
    }

    pub fn list(name: impl Into<String>, item: VarType, values: Vec<Value>) -> Param {
        Param {
            name: name.into(),
            ty: ParamType::List(item),
            value: ParamValue::List(values),
        }
    }

    pub(crate) fn validate(&self, order: &track::SegmentOrder<'_>) -> Result<(), OpError> {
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
}

impl Serialize for Param {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut out = ParamOut {
            name: &self.name,
            ty: self.ty,
            value: None,
            keys: None,
            expr: None,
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
        match ty {
            ParamType::List(item) => {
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
