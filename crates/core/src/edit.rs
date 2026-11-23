//! One description of an edit (feature 024, FR-014): the ops that make it and the console call
//! that does the same. Both come from the same values, so the echo of a gesture can never
//! differ from what the gesture did. The call is plain data; rendering it to Python text is the
//! server's job.

use crate::coord::Coord;
use crate::op::Op;

/// A value in a console call.
#[derive(Debug, Clone, PartialEq)]
pub enum CallValue {
    Number(Coord),
    Text(String),
    Bool(bool),
    None,
    /// A call used as a value, such as the `Rect(w=…, h=…)` in `column1.add(Rect(…), 1)`.
    Call(Box<ConsoleCall>),
}

/// One argument: by position, or `name=value`.
#[derive(Debug, Clone, PartialEq)]
pub enum CallArg {
    Positional(CallValue),
    Named(&'static str, CallValue),
}

/// What a console call is made on.
#[derive(Debug, Clone, PartialEq)]
pub enum CallTarget {
    /// `path.name = value`: the call has the one value as its argument.
    Member { path: String, name: &'static str },
    /// `Name(args)`.
    Function { name: &'static str },
    /// `path.name(args)`.
    Method { path: String, name: &'static str },
}

/// A console command, as data.
#[derive(Debug, Clone, PartialEq)]
pub struct ConsoleCall {
    pub target: CallTarget,
    pub args: Vec<CallArg>,
}

impl ConsoleCall {
    pub fn function(name: &'static str, args: Vec<CallArg>) -> ConsoleCall {
        ConsoleCall {
            target: CallTarget::Function { name },
            args,
        }
    }
}

impl ConsoleCall {
    /// The call without its named arguments `names`: a shape made inside a row or column is
    /// placed by the run, so its call has no position.
    pub fn without(mut self, names: &[&str]) -> ConsoleCall {
        self.args
            .retain(|arg| !matches!(arg, CallArg::Named(name, _) if names.contains(name)));
        self
    }
}

/// The ops of an edit and the console call that echoes it.
#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    pub ops: Vec<Op>,
    pub call: ConsoleCall,
}

fn named(name: &'static str, value: Coord) -> CallArg {
    CallArg::Named(name, CallValue::Number(value))
}

/// `Rect(x=…, y=…, w=…, h=…)`.
pub fn rect_call(x: Coord, y: Coord, w: Coord, h: Coord) -> ConsoleCall {
    ConsoleCall::function(
        "Rect",
        vec![named("x", x), named("y", y), named("w", w), named("h", h)],
    )
}

/// `Ellipse(x=…, y=…, w=…, h=…)`.
pub fn ellipse_call(x: Coord, y: Coord, w: Coord, h: Coord) -> ConsoleCall {
    ConsoleCall::function(
        "Ellipse",
        vec![named("x", x), named("y", y), named("w", w), named("h", h)],
    )
}

/// `Line(x=…, y=…, x2=…, y2=…)`, with the end on the slide as the console takes it.
pub fn line_call(x: Coord, y: Coord, dx: Coord, dy: Coord) -> ConsoleCall {
    ConsoleCall::function(
        "Line",
        vec![
            named("x", x),
            named("y", y),
            named("x2", x + dx),
            named("y2", y + dy),
        ],
    )
}

/// `Image("path", x=…, y=…, w=…, h=…)`, with the sides that were given.
pub fn image_call(
    path: &str,
    x: Coord,
    y: Coord,
    w: Option<Coord>,
    h: Option<Coord>,
) -> ConsoleCall {
    let mut args = vec![
        CallArg::Positional(CallValue::Text(path.to_string())),
        named("x", x),
        named("y", y),
    ];
    args.extend(w.map(|w| named("w", w)));
    args.extend(h.map(|h| named("h", h)));
    ConsoleCall::function("Image", args)
}

/// `group.add(inner, index)`: what a shape drawn inside a row or column echoes.
pub fn add_call(group: &str, inner: ConsoleCall, index: usize) -> ConsoleCall {
    ConsoleCall {
        target: CallTarget::Method {
            path: group.to_string(),
            name: "add",
        },
        args: vec![
            CallArg::Positional(CallValue::Call(Box::new(inner))),
            CallArg::Positional(CallValue::Number(Coord::from_pixels(index as i32))),
        ],
    }
}

/// `Text("…", x=…, y=…)`.
pub fn text_call(markup: &str, x: Coord, y: Coord) -> ConsoleCall {
    ConsoleCall::function(
        "Text",
        vec![
            CallArg::Positional(CallValue::Text(markup.to_string())),
            named("x", x),
            named("y", y),
        ],
    )
}

/// `Code("…", x=…, y=…)`, with `language=` unless it is `text`.
pub fn code_call(source: &str, language: &str, x: Coord, y: Coord) -> ConsoleCall {
    let mut args = vec![CallArg::Positional(CallValue::Text(source.to_string()))];
    if language != "text" {
        args.push(CallArg::Named(
            "language",
            CallValue::Text(language.to_string()),
        ));
    }
    args.push(named("x", x));
    args.push(named("y", y));
    ConsoleCall::function("Code", args)
}

// ---- Setting one member on several elements (feature 024, FR-013, R11) -----------------------

use crate::color::{Color, ColorRef};
use crate::coord::Ratio;
use crate::eval::ResolvedScene;
use crate::ids::ElementId;
use crate::model::{Defaults, Element, ElementKind, Group, Scene};
use crate::op::OpError;
use crate::timeline::{EditContext, edit_properties, value_at};
use crate::track::{Property, Value};

/// A value typed or dragged into a member.
#[derive(Debug, Clone, PartialEq)]
pub enum MemberValue {
    Number(f64),
    Text(String),
    Bool(bool),
    Pair(f64, f64),
    Null,
}

impl MemberValue {
    fn number(&self, member: &'static str) -> Result<f64, OpError> {
        let wrong = || OpError::InvalidValue {
            member,
            reason: "expected a number".to_string(),
        };
        match self {
            MemberValue::Number(v) if v.is_finite() => Ok(*v),
            MemberValue::Text(text) => text
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(wrong),
            _ => Err(wrong()),
        }
    }
}

/// Where and how a member is set.
#[derive(Clone, Copy)]
pub struct SetContext<'a> {
    /// The segment's position and the milliseconds into it.
    pub playhead: (usize, f64),
    pub record: bool,
    pub defaults: &'a Defaults,
    pub colors: &'a [(String, Color)],
    pub resolved: Option<&'a ResolvedScene>,
    /// For showing the change while a value is dragged.
    pub preview: bool,
}

/// What setting a member does to a selection.
#[derive(Debug, Clone)]
pub struct SetOutcome {
    pub edit: Edit,
    /// A hint about what the edit does beyond what was asked ("Moving all keyframes of y …").
    pub hint: Option<String>,
    /// Targets that cannot take the value. They are skipped; the others are still changed.
    pub refused: Vec<(ElementId, OpError)>,
}

fn color_of(member: &'static str, text: &str) -> Result<ColorRef, OpError> {
    ColorRef::parse(text.trim()).map_err(|_| OpError::InvalidValue {
        member,
        reason: format!("{} is not a color", text.trim()),
    })
}

fn ratio(value: f64) -> Result<Value, OpError> {
    Ok(Value::Number(Ratio::from_f64(value)?))
}

fn tracked(
    scene: &Scene,
    resolved: Option<&ResolvedScene>,
    at: (usize, f64),
    colors: &[(String, Color)],
    element: &Element,
    member: &'static str,
    value: &MemberValue,
) -> Result<Option<Vec<(Property, Value)>>, OpError> {
    let id = element.id();
    let spec = crate::member::by_name(member);
    Ok(Some(match member {
        "x" | "y" => {
            let target = value.number(member)?;
            let resolved = resolved.ok_or(OpError::InvalidGeometry)?;
            let now = resolved
                .get(id)
                .ok_or(OpError::InvalidGeometry)?
                .slide_position();
            let (dx, dy) = if member == "x" {
                (target - now.0, 0.0)
            } else {
                (0.0, target - now.1)
            };
            let (local_dx, local_dy) = resolved.delta_to_parent(id, dx, dy);
            let stored = |p| {
                value_at(scene, element, p, at, colors)
                    .as_number()
                    .unwrap_or_default()
            };
            let mut edits = Vec::new();
            if local_dx != 0.0 || member == "x" {
                edits.push((Property::X, ratio(stored(Property::X) + local_dx)?));
            }
            if local_dy != 0.0 || member == "y" {
                edits.push((Property::Y, ratio(stored(Property::Y) + local_dy)?));
            }
            edits
        }
        "scale" => {
            let (sx, sy) = match value {
                MemberValue::Pair(a, b) => (*a, *b),
                other => {
                    let v = other.number("scale")?;
                    (v, v)
                }
            };
            vec![
                (Property::ScaleX, ratio(sx)?),
                (Property::ScaleY, ratio(sy)?),
            ]
        }
        "align" => match value {
            MemberValue::Pair(fx, fy) => vec![
                (Property::AlignX, ratio(*fx)?),
                (Property::AlignY, ratio(*fy)?),
            ],
            _ => return Ok(None),
        },
        _ => {
            let Some(spec) = spec else {
                return Ok(None);
            };
            let Some(property) = spec.property else {
                return Ok(None);
            };
            match spec.ty {
                crate::member::MemberType::Color => {
                    let MemberValue::Text(text) = value else {
                        return Err(OpError::InvalidValue {
                            member: spec.name,
                            reason: "expected a color".to_string(),
                        });
                    };
                    vec![(property, Value::Color(color_of(spec.name, text)?))]
                }
                crate::member::MemberType::Length => {
                    if !property.applies_to(element.kind()) {
                        return Ok(None);
                    }
                    vec![(property, ratio(value.number(spec.name)?.max(1.0))?)]
                }
                crate::member::MemberType::Number => {
                    vec![(property, ratio(value.number(spec.name)?)?)]
                }
                _ => return Ok(None),
            }
        }
    }))
}

/// A kind with one plain (not animatable) field changed.
fn changed_kind(
    element: &Element,
    member: &'static str,
    value: &MemberValue,
) -> Result<Option<ElementKind>, OpError> {
    let kind = element.kind();
    let coord = |v: f64| {
        Coord::from_f64(v).map_err(|_| OpError::InvalidValue {
            member,
            reason: "out of range".to_string(),
        })
    };
    Ok(match member {
        "w" | "h" => {
            let px = coord(value.number(member)?.max(0.01))?;
            let Some((w, h)) = kind.size() else {
                return Ok(None);
            };
            if member == "w" {
                kind.with_size(Some(px), h)
            } else {
                kind.with_size(w, Some(px))
            }
        }
        "corner_radius" => match kind {
            ElementKind::Rect(r) => {
                let radius = coord(value.number(member)?)?.max(Coord::ZERO);
                Some(ElementKind::Rect(crate::model::Rect::new(
                    (r.w(), r.h()),
                    r.fill().cloned(),
                    r.stroke().cloned(),
                    radius,
                )))
            }
            _ => None,
        },
        "padding" => match kind {
            ElementKind::Group(g) => {
                let padding = coord(value.number(member)?)?.max(Coord::ZERO);
                Some(ElementKind::Group(Group::clone(g).with_padding(padding)))
            }
            _ => None,
        },
        "font" | "color" | "size" | "weight" | "italic" => {
            let Some(style) = kind.text_style() else {
                return Ok(None);
            };
            let mut style = style.clone();
            match (member, value) {
                ("font", MemberValue::Text(text)) if !text.trim().is_empty() => {
                    style.font = text.trim().to_string();
                }
                ("color", MemberValue::Text(text)) if !text.trim().is_empty() => {
                    style.color = color_of(member, text)?;
                }
                ("size", v) => style.size = coord(v.number(member)?)?,
                ("weight", MemberValue::Text(text)) if text.trim() == "normal" => {
                    style.weight = 400
                }
                ("weight", MemberValue::Text(text)) if text.trim() == "bold" => style.weight = 700,
                ("weight", v) => style.weight = crate::model::check_weight(v.number(member)?)?,
                ("italic", MemberValue::Bool(on)) => style.italic = *on,
                (_, MemberValue::Null) | (_, MemberValue::Text(_)) => {
                    return Err(OpError::missing_value(member));
                }
                _ => {
                    return Err(OpError::InvalidValue {
                        member,
                        reason: "not a value it can take".to_string(),
                    });
                }
            }
            kind.with_text_style(style)
        }
        "stretch" => match (kind, value) {
            (ElementKind::Image(image), MemberValue::Bool(on)) => {
                Some(ElementKind::Image(image.clone().with_stretch(*on)))
            }
            _ => None,
        },
        _ => None,
    })
}

/// The ops that set `member` of each of `ids` to `value`, by the editing rules (a keyed member
/// edits its track, with record on a key is made at the playhead). A target that cannot take the
/// value is skipped and reported, and the others are still changed (FR-013). The call is the
/// console assignment that does the same.
pub fn set_member(
    scene: &Scene,
    ids: &[ElementId],
    member: &'static str,
    value: &MemberValue,
    ctx: &SetContext<'_>,
) -> Result<SetOutcome, OpError> {
    let mut edits = Vec::new();
    let mut kinds = Vec::new();
    let mut refused = Vec::new();
    for id in ids {
        let Some(element) = scene.element(id) else {
            refused.push((id.clone(), OpError::UnknownElement(id.to_string())));
            continue;
        };
        let attempt = (|| -> Result<bool, OpError> {
            if let Some(values) = tracked(
                scene,
                ctx.resolved,
                ctx.playhead,
                ctx.colors,
                element,
                member,
                value,
            )? {
                // A member this kind does not have is refused for this target alone.
                if let Some((property, _)) = values
                    .iter()
                    .find(|(property, _)| !property.applies_to(element.kind()))
                {
                    return Err(OpError::PropertyNotOnKind(
                        property.name().to_string(),
                        element.kind().name().to_string(),
                    ));
                }
                edits.extend(values.into_iter().map(|(p, v)| (id.clone(), p, v)));
                return Ok(true);
            }
            match changed_kind(element, member, value)? {
                Some(kind) => {
                    kinds.push(Op::SetElementKind {
                        scene: scene.id().clone(),
                        id: id.clone(),
                        kind,
                    });
                    Ok(true)
                }
                None => Ok(false),
            }
        })();
        match attempt {
            Ok(true) => {}
            Ok(false) => refused.push((
                id.clone(),
                OpError::PropertyNotOnKind(member.to_string(), element.kind().name().to_string()),
            )),
            Err(error) => refused.push((id.clone(), error)),
        }
    }
    if edits.is_empty() && kinds.is_empty() {
        return Err(refused
            .into_iter()
            .next()
            .map(|(_, error)| error)
            .unwrap_or(OpError::InvalidGeometry));
    }
    let mut ops = kinds;
    let mut hint = None;
    if !edits.is_empty() {
        let context = EditContext {
            playhead: ctx.playhead,
            record: ctx.record,
            defaults: ctx.defaults,
            colors: ctx.colors,
            preview: ctx.preview,
            resolved: ctx.resolved,
        };
        let edit = edit_properties(scene, &edits, context)?;
        hint = edit.hint;
        ops.extend(edit.ops);
    }
    let path = match ids {
        [one] => one.to_string(),
        many => format!(
            "scene.pick({})",
            many.iter()
                .map(|id| format!("\"{id}\""))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    let argument = match value {
        MemberValue::Number(v) => CallValue::Number(Coord::from_f64(*v).unwrap_or(Coord::ZERO)),
        MemberValue::Text(text) => CallValue::Text(text.clone()),
        MemberValue::Bool(on) => CallValue::Bool(*on),
        MemberValue::Null | MemberValue::Pair(..) => CallValue::None,
    };
    Ok(SetOutcome {
        edit: Edit {
            ops,
            call: ConsoleCall {
                target: CallTarget::Member { path, name: member },
                args: vec![CallArg::Positional(argument)],
            },
        },
        hint,
        refused,
    })
}
