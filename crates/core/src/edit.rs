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
    /// A proportion, written with as many decimals as it has (a gradient stop's position).
    Ratio(Ratio),
    /// A tuple, such as a gradient stop `(0.3, "black")`.
    Tuple(Vec<CallValue>),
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

/// Adds `style="…"` for an element created with a style other than its built-in one.
fn with_style(mut args: Vec<CallArg>, style: Option<&str>) -> Vec<CallArg> {
    args.extend(style.map(|name| CallArg::Named("style", CallValue::Text(name.to_string()))));
    args
}

/// `Rect(x=…, y=…, w=…, h=…)`.
pub fn rect_call(x: Coord, y: Coord, w: Coord, h: Coord, style: Option<&str>) -> ConsoleCall {
    let args = vec![named("x", x), named("y", y), named("w", w), named("h", h)];
    ConsoleCall::function("Rect", with_style(args, style))
}

/// `Ellipse(x=…, y=…, w=…, h=…)`.
pub fn ellipse_call(x: Coord, y: Coord, w: Coord, h: Coord, style: Option<&str>) -> ConsoleCall {
    let args = vec![named("x", x), named("y", y), named("w", w), named("h", h)];
    ConsoleCall::function("Ellipse", with_style(args, style))
}

/// `Line(x=…, y=…, x2=…, y2=…)`, with the end on the slide as the console takes it.
pub fn line_call(x: Coord, y: Coord, dx: Coord, dy: Coord, style: Option<&str>) -> ConsoleCall {
    let args = vec![
        named("x", x),
        named("y", y),
        named("x2", x + dx),
        named("y2", y + dy),
    ];
    ConsoleCall::function("Line", with_style(args, style))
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
pub fn text_call(markup: &str, x: Coord, y: Coord, style: Option<&str>) -> ConsoleCall {
    let args = vec![
        CallArg::Positional(CallValue::Text(markup.to_string())),
        named("x", x),
        named("y", y),
    ];
    ConsoleCall::function("Text", with_style(args, style))
}

/// `Code("…", x=…, y=…)`, with `language=` unless it is `text`.
pub fn code_call(
    source: &str,
    language: &str,
    x: Coord,
    y: Coord,
    style: Option<&str>,
) -> ConsoleCall {
    let mut args = vec![CallArg::Positional(CallValue::Text(source.to_string()))];
    if language != "text" {
        args.push(CallArg::Named(
            "language",
            CallValue::Text(language.to_string()),
        ));
    }
    args.push(named("x", x));
    args.push(named("y", y));
    ConsoleCall::function("Code", with_style(args, style))
}

/// `Math("…", x=…, y=…)`.
pub fn math_call(source: &str, x: Coord, y: Coord, style: Option<&str>) -> ConsoleCall {
    let args = vec![
        CallArg::Positional(CallValue::Text(source.to_string())),
        named("x", x),
        named("y", y),
    ];
    ConsoleCall::function("Math", with_style(args, style))
}

// ---- Creating elements ------------------------------------------------------------------------

/// A new element with the style `style` (`None` for the built-in style of its kind) and nothing
/// set on it. The appearance fields of `kind` are replaced.
pub fn new_element(
    settings: &Settings,
    id: ElementId,
    placement: Placement,
    kind: ElementKind,
    style: Option<&str>,
) -> Element {
    let style = style.map(str::to_string);
    let element = Element::linked(id, placement, kind, style, StyleProps::default());
    crate::style::styled(settings, element)
}

/// A new rectangle at `(x, y)` and its console call (`Rect(x=…, y=…, w=…, h=…)`).
pub fn new_rect(
    settings: &Settings,
    style: Option<&str>,
    id_for: impl FnOnce(&str) -> ElementId,
    (x, y): (Coord, Coord),
    (w, h): (Coord, Coord),
) -> (Element, ConsoleCall) {
    let kind = ElementKind::Rect(Rect::new((w, h), None::<Paint>, None, Coord::ZERO));
    let id = id_for(kind.id_prefix());
    (
        new_element(settings, id, Placement::at(x, y), kind, style),
        rect_call(x, y, w, h, style),
    )
}

/// A new ellipse at `(x, y)` and its console call.
pub fn new_ellipse(
    settings: &Settings,
    style: Option<&str>,
    id_for: impl FnOnce(&str) -> ElementId,
    (x, y): (Coord, Coord),
    (w, h): (Coord, Coord),
) -> (Element, ConsoleCall) {
    let kind = ElementKind::Ellipse(Ellipse::new((w, h), None::<Paint>, None));
    let id = id_for(kind.id_prefix());
    (
        new_element(settings, id, Placement::at(x, y), kind, style),
        ellipse_call(x, y, w, h, style),
    )
}

/// A new straight line from `(x, y)` by `(dx, dy)`, and its console call, which names the end
/// on the slide as the console takes it.
pub fn new_line(
    settings: &Settings,
    style: Option<&str>,
    id_for: impl FnOnce(&str) -> ElementId,
    (x, y): (Coord, Coord),
    (dx, dy): (Coord, Coord),
) -> (Element, ConsoleCall) {
    let placeholder = Stroke::solid(UNKNOWN_COLOR, Coord::from_pixels(1));
    let kind = ElementKind::Path(Path::line((dx, dy), placeholder));
    let id = id_for(kind.id_prefix());
    (
        new_element(settings, id, Placement::at(x, y), kind, style),
        line_call(x, y, dx, dy, style),
    )
}

/// A new image at `(x, y)`, with the sides that were given, and its console call.
pub fn new_image(
    id_for: impl FnOnce(&str) -> ElementId,
    path: &str,
    (x, y): (Coord, Coord),
    (w, h): (Option<Coord>, Option<Coord>),
) -> (Element, ConsoleCall) {
    let kind = ElementKind::Image(Image::new(path, w, h));
    (
        Element::new(id_for(kind.id_prefix()), Placement::at(x, y), kind),
        image_call(path, x, y, w, h),
    )
}

// ---- Setting one member on several elements (feature 024, FR-013, R11) -----------------------

use crate::color::ColorRef;
use crate::coord::Ratio;
use crate::eval::ResolvedScene;
use crate::gradient::Gradient;
use crate::ids::ElementId;
use crate::ids::is_valid_element_name;
use crate::model::{ConstValue, Paint};
use crate::model::{
    Element, ElementKind, Ellipse, Group, Image, Path, Placement, Rect, Scene, Settings, Stroke,
    UNKNOWN_COLOR,
};
use crate::op::OpError;
use crate::style::{
    ChainProblem, ConstantKind, Style, StyleProps, builtin_style_for, chain, constant_problem,
    is_builtin,
};
use crate::timeline::{EditContext, edit_properties, value_at};
use crate::track::{Property, Value};
use serde_json::Value as Json;

/// A value typed or dragged into a member.
#[derive(Debug, Clone, PartialEq)]
pub enum MemberValue {
    Number(f64),
    Text(String),
    Bool(bool),
    Pair(f64, f64),
    /// A gradient fill (feature 033); any other color member refuses it.
    Gradient(Gradient),
    Null,
}

/// A color as the console writes it: a constant's name, `#rrggbb` when opaque, else
/// `#rrggbbaa`.
pub fn color_text(color: &ColorRef) -> String {
    match color {
        ColorRef::Named(name) => name.clone(),
        ColorRef::Literal(color) => {
            let [r, g, b, a] = color.rgba8();
            if a == 255 {
                format!("#{r:02x}{g:02x}{b:02x}")
            } else {
                format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
            }
        }
    }
}

/// `gradient(…)` as the console writes it (contracts/console-api.md): plain colors when the
/// stops are evenly spaced from 0 to 1, else `(position, color)` pairs; `angle=` unless 0.
pub fn gradient_call(gradient: &Gradient) -> ConsoleCall {
    let even = gradient.evenly_spaced();
    let mut args: Vec<CallArg> = gradient
        .stops
        .iter()
        .map(|stop| {
            let color = CallValue::Text(color_text(&stop.color));
            CallArg::Positional(if even {
                color
            } else {
                CallValue::Tuple(vec![CallValue::Ratio(stop.pos), color])
            })
        })
        .collect();
    if gradient.angle != Ratio::ZERO {
        args.push(CallArg::Named("angle", CallValue::Ratio(gradient.angle)));
    }
    ConsoleCall {
        target: CallTarget::Function { name: "gradient" },
        args,
    }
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
    pub settings: &'a Settings,
    pub resolved: Option<&'a ResolvedScene>,
    /// For showing the change while a value is dragged.
    pub preview: bool,
}

/// What setting a member does to a selection.
#[derive(Debug, Clone)]
pub struct SetOutcome {
    pub edit: Edit,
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
    colors: &[(String, ConstValue)],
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
        // `focus = None` goes back to the box centre: a plain field (`changed_kind`).
        "focus" if *value == MemberValue::Null => return Ok(None),
        "focus" => match value {
            MemberValue::Pair(x, y) => {
                let coord = |v: f64| Coord::from_f64(v).map_err(OpError::from);
                vec![(Property::Focus, Value::Point(coord(*x)?, coord(*y)?))]
            }
            _ => {
                return Err(OpError::InvalidValue {
                    member: "focus",
                    reason: "expected a point".to_string(),
                });
            }
        },
        "zoom" => {
            let zoom = value.number("zoom")?;
            if zoom <= 0.0 {
                return Err(OpError::InvalidValue {
                    member: "zoom",
                    reason: "must be greater than 0".to_string(),
                });
            }
            vec![(Property::Zoom, ratio(zoom)?)]
        }
        _ => {
            let Some(spec) = spec else {
                return Ok(None);
            };
            let Some(property) = spec.property else {
                return Ok(None);
            };
            match spec.ty {
                crate::member::MemberType::Color => {
                    if let MemberValue::Gradient(gradient) = value {
                        if property != Property::Fill {
                            return Err(OpError::InvalidValue {
                                member: spec.name,
                                reason: "expected a color, not a gradient".to_string(),
                            });
                        }
                        gradient.validate()?;
                        return Ok(Some(vec![(
                            property,
                            Value::Linear(std::sync::Arc::new(gradient.clone())),
                        )]));
                    }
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
        "padding" => match kind {
            ElementKind::Group(g) => {
                let padding = coord(value.number(member)?)?.max(Coord::ZERO);
                Some(ElementKind::Group(Group::clone(g).with_padding(padding)))
            }
            _ => None,
        },
        "focus" => match kind {
            ElementKind::Group(g) => Some(ElementKind::Group(Group::clone(g).with_focus(None))),
            _ => None,
        },
        "zoom_clip" => match (kind, value) {
            (ElementKind::Group(g), MemberValue::Bool(on)) => {
                Some(ElementKind::Group(Group::clone(g).with_zoom_clip(*on)))
            }
            (ElementKind::Group(_), _) => {
                return Err(OpError::InvalidValue {
                    member,
                    reason: "expected True or False".to_string(),
                });
            }
            _ => None,
        },
        "stretch" => match (kind, value) {
            (ElementKind::Image(image), MemberValue::Bool(on)) => {
                Some(ElementKind::Image(image.clone().with_stretch(*on)))
            }
            _ => None,
        },
        _ => None,
    })
}

/// The properties set on an element with an appearance member that cannot be keyed changed, or
/// `None` for any other member, or one the element's kind does not have.
fn changed_own(
    element: &Element,
    member: &'static str,
    value: &MemberValue,
) -> Result<Option<StyleProps>, OpError> {
    if crate::member::by_name(member).is_some_and(|m| m.property.is_some())
        || !StyleProps::applies_to(member, element.kind(), false)
    {
        return Ok(None);
    }
    let number = |v: f64| {
        Coord::from_f64(v)
            .map(|v| Json::from(v.to_f64()))
            .map_err(|_| OpError::InvalidValue {
                member,
                reason: "out of range".to_string(),
            })
    };
    let text = match value {
        MemberValue::Text(text) => Some(text.trim()),
        _ => None,
    };
    let json = match member {
        "corner_radius" => number(value.number(member)?.max(0.0))?,
        "size" | "start_head_size" | "end_head_size" => number(value.number(member)?)?,
        "weight" if matches!(text, Some("normal" | "bold")) => Json::from(text),
        "weight" => Json::from(crate::model::check_weight(value.number(member)?)?),
        "italic" => match value {
            MemberValue::Bool(on) => Json::from(*on),
            MemberValue::Null | MemberValue::Text(_) => {
                return Err(OpError::missing_value(member));
            }
            _ => {
                return Err(OpError::InvalidValue {
                    member,
                    reason: "not a value it can take".to_string(),
                });
            }
        },
        _ => match text {
            Some(text) if !text.is_empty() => Json::from(text),
            _ => return Err(OpError::missing_value(member)),
        },
    };
    let mut own = element.own().clone();
    own.set(member, json)?;
    let shows_head = matches!(member, "start_head" | "end_head") && text != Some("none");
    if shows_head && element.kind().stroke().is_none() {
        return Err(OpError::HeadsNeedStroke);
    }
    Ok(Some(own))
}

/// The members `set_member` takes besides the member table and the style properties: both
/// axes of the scale or a group's alignment together, and an image's stretch.
const COMBINED_MEMBERS: &[&str] = &["scale", "align", "stretch"];

/// `name` as `set_member` and the core's errors take it, or `None` for a member it does not
/// set.
pub fn member_name(name: &str) -> Option<&'static str> {
    crate::member::by_name(name)
        .map(|m| m.name)
        .or_else(|| crate::style::property_name(name))
        .or_else(|| COMBINED_MEMBERS.iter().copied().find(|m| *m == name))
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
            refused.push((*id, OpError::UnknownElement(id.to_string())));
            continue;
        };
        let attempt = (|| -> Result<bool, OpError> {
            if let Some(values) = tracked(
                scene,
                ctx.resolved,
                ctx.playhead,
                &ctx.settings.constants,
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
                edits.extend(values.into_iter().map(|(p, v)| (*id, p, v)));
                return Ok(true);
            }
            if let Some(own) = changed_own(element, member, value)? {
                kinds.push(Op::SetElementStyle {
                    scene: scene.id().clone(),
                    id: *id,
                    style: element.style().map(str::to_string),
                    own,
                });
                return Ok(true);
            }
            match changed_kind(element, member, value)? {
                Some(kind) => {
                    kinds.push(Op::SetElementKind {
                        scene: scene.id().clone(),
                        id: *id,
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
                *id,
                OpError::PropertyNotOnKind(member.to_string(), element.kind().name().to_string()),
            )),
            Err(error) => refused.push((*id, error)),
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
    if !edits.is_empty() {
        let context = EditContext {
            playhead: ctx.playhead,
            record: ctx.record,
            settings: ctx.settings,
            preview: ctx.preview,
            resolved: ctx.resolved,
        };
        ops.extend(edit_properties(scene, &edits, context)?.ops);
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
        MemberValue::Gradient(gradient) => CallValue::Call(Box::new(gradient_call(gradient))),
        MemberValue::Pair(a, b) => CallValue::Tuple(
            [a, b]
                .map(|v| CallValue::Number(Coord::from_f64(*v).unwrap_or(Coord::ZERO)))
                .into(),
        ),
        MemberValue::Null => CallValue::None,
    };
    Ok(SetOutcome {
        edit: Edit {
            ops,
            call: ConsoleCall {
                target: CallTarget::Member { path, name: member },
                args: vec![CallArg::Positional(argument)],
            },
        },
        refused,
    })
}

// ---- Styles (feature 028): each action is one transaction of ops ------------------------------

fn find_element<'a>(scene: &'a Scene, id: &ElementId) -> Result<&'a Element, OpError> {
    scene
        .element(id)
        .ok_or_else(|| OpError::UnknownElement(id.to_string()))
}

fn styled_element<'a>(scene: &'a Scene, id: &ElementId) -> Result<&'a Element, OpError> {
    let element = find_element(scene, id)?;
    if element.has_style() {
        Ok(element)
    } else {
        Err(OpError::PropertyNotOnKind(
            "style".to_string(),
            element.kind().name().to_string(),
        ))
    }
}

fn set_link(scene: &Scene, id: &ElementId, style: Option<String>, own: StyleProps) -> Op {
    Op::SetElementStyle {
        scene: scene.id().clone(),
        id: *id,
        style,
        own,
    }
}

fn settings_op(settings: Settings) -> Op {
    Op::SetProjectSettings { settings }
}

fn existing<'a>(settings: &'a Settings, name: &str) -> Result<&'a Style, OpError> {
    settings
        .style(name)
        .ok_or_else(|| OpError::UnknownStyle(name.to_string()))
}

fn style_mut<'a>(settings: &'a mut Settings, name: &str) -> Result<&'a mut Style, OpError> {
    settings
        .styles
        .iter_mut()
        .find(|(n, _)| n == name)
        .map(|(_, style)| style)
        .ok_or_else(|| OpError::UnknownStyle(name.to_string()))
}

/// Checks a name a new style can take: valid, and not another style's or a built-in one's.
fn free_style_name(settings: &Settings, name: &str) -> Result<(), OpError> {
    if !is_valid_element_name(name) {
        return Err(OpError::InvalidName(name.to_string()));
    }
    if is_builtin(name) || settings.style(name).is_some() {
        return Err(OpError::StyleInUse(name.to_string()));
    }
    Ok(())
}

/// Gives each of `ids` the style `style`, or with `None` the built-in style of its kind. What is
/// set on the elements stays.
pub fn set_element_style(
    scene: &Scene,
    ids: &[ElementId],
    style: Option<&str>,
    settings: &Settings,
) -> Result<Vec<Op>, OpError> {
    if let Some(name) = style
        && !is_builtin(name)
    {
        existing(settings, name)?;
    }
    let mut ops = Vec::new();
    for id in ids {
        let element = styled_element(scene, id)?;
        let wanted = style.filter(|s| Some(*s) != builtin_style_for(element.kind()));
        if element.style() != wanted {
            let wanted = wanted.map(str::to_string);
            ops.push(set_link(scene, id, wanted, element.own().clone()));
        }
    }
    Ok(ops)
}

/// Clears what is set on each of `ids` for `members`, or all of it when `members` is empty, so
/// the elements take it from their styles again. A keyed or bound member is refused.
pub fn inherit(scene: &Scene, ids: &[ElementId], members: &[&str]) -> Result<Vec<Op>, OpError> {
    let mut ops = Vec::new();
    for id in ids {
        let element = styled_element(scene, id)?;
        let mut own = element.own().clone();
        if members.is_empty() {
            own = StyleProps::default();
        }
        for member in members {
            if crate::style::property_name(member).is_none() {
                return Err(OpError::InvalidBinding(format!(
                    "inherit: {member} is not an appearance property"
                )));
            }
            if !StyleProps::applies_to(member, element.kind(), false) {
                return Err(OpError::PropertyNotOnKind(
                    member.to_string(),
                    element.kind().name().to_string(),
                ));
            }
            let spec = crate::member::by_name(member);
            let keyed = spec
                .and_then(|m| m.property)
                .is_some_and(|p| element.track(p).is_some());
            let bound = spec
                .and_then(|m| m.key)
                .is_some_and(|k| element.expr(k).is_some());
            if keyed || bound {
                let how = if keyed {
                    "keyed; remove its keys first"
                } else {
                    "bound to an expression; unbind it first"
                };
                return Err(OpError::InvalidBinding(format!(
                    "inherit: {member} is {how}"
                )));
            }
            own.clear(member);
        }
        if &own != element.own() {
            let style = element.style().map(str::to_string);
            ops.push(set_link(scene, id, style, own));
        }
    }
    Ok(ops)
}

/// "New style from selection": a style holding what is set on the element, based on the
/// element's style unless that is the built-in one of its kind. The element then uses it with
/// nothing set on itself, and looks the same.
pub fn new_style_from(
    scene: &Scene,
    id: &ElementId,
    name: &str,
    settings: &Settings,
) -> Result<Vec<Op>, OpError> {
    let element = styled_element(scene, id)?;
    free_style_name(settings, name)?;
    let base = element
        .style()
        .filter(|s| Some(*s) != builtin_style_for(element.kind()) && settings.style(s).is_some())
        .map(str::to_string);
    let mut changed = settings.clone();
    changed.styles.push((
        name.to_string(),
        Style {
            base,
            props: element.own().clone(),
        },
    ));
    Ok(vec![
        settings_op(changed),
        set_link(scene, id, Some(name.to_string()), StyleProps::default()),
    ])
}

/// "Update style from selection": what is set on the element moves into its style.
pub fn update_style_from(
    scene: &Scene,
    id: &ElementId,
    settings: &Settings,
) -> Result<Vec<Op>, OpError> {
    let element = styled_element(scene, id)?;
    let name = element
        .style()
        .or_else(|| builtin_style_for(element.kind()))
        .expect("an element with a style has a built-in one");
    if element.own().is_empty() {
        return Ok(Vec::new());
    }
    let mut changed = settings.clone();
    let style = style_mut(&mut changed, name)?;
    style.props = element.own().merge_over(&style.props);
    let link = element.style().map(str::to_string);
    Ok(vec![
        settings_op(changed),
        set_link(scene, id, link, StyleProps::default()),
    ])
}

/// Checks the constants a style's property names, as an edit must.
fn check_constants(settings: &Settings, props: &StyleProps) -> Result<(), OpError> {
    for member in props.set_names() {
        let Some(wanted) = crate::style::constant_kind(member) else {
            continue;
        };
        let Some(Json::String(name)) = props.get(member) else {
            continue;
        };
        // A color, or `none`, is no name.
        if wanted == ConstantKind::Color
            && (name == "none" || ColorRef::parse(&name).is_ok_and(|c| c.name().is_none()))
        {
            continue;
        }
        if let Some(reason) = constant_problem(settings, &name, wanted) {
            let member = crate::style::property_name(member).expect("a property");
            return Err(OpError::InvalidValue { member, reason });
        }
    }
    Ok(())
}

/// A new style called `name`.
pub fn new_style(
    settings: &Settings,
    name: &str,
    base: Option<&str>,
    props: &[(String, Json)],
) -> Result<Vec<Op>, OpError> {
    free_style_name(settings, name)?;
    if let Some(base) = base {
        existing(settings, base)?;
    }
    let mut style = Style {
        base: base.map(str::to_string),
        props: StyleProps::default(),
    };
    for (member, value) in props {
        style.props.set(member, value.clone())?;
    }
    check_constants(settings, &style.props)?;
    let mut changed = settings.clone();
    changed.styles.push((name.to_string(), style));
    Ok(vec![settings_op(changed)])
}

/// Sets a property of a style, or with `None` unsets it so it is inherited.
pub fn set_style_prop(
    settings: &Settings,
    name: &str,
    member: &str,
    value: Option<Json>,
) -> Result<Vec<Op>, OpError> {
    let mut changed = settings.clone();
    let style = style_mut(&mut changed, name)?;
    match value {
        Some(value) => {
            let mut one = StyleProps::default();
            one.set(member, value)?;
            check_constants(settings, &one)?;
            style.props = one.merge_over(&style.props);
        }
        None => {
            if crate::style::property_name(member).is_none() {
                return Err(OpError::InvalidBinding(format!(
                    "{member}: not a style property"
                )));
            }
            style.props.clear(member);
        }
    }
    Ok(if &changed == settings {
        Vec::new()
    } else {
        vec![settings_op(changed)]
    })
}

/// Sets or removes the style another takes its unset properties from.
pub fn set_style_base(
    settings: &Settings,
    name: &str,
    base: Option<&str>,
) -> Result<Vec<Op>, OpError> {
    existing(settings, name)?;
    let invalid = |reason: String| OpError::InvalidValue {
        member: "base",
        reason,
    };
    if let Some(base) = base {
        if is_builtin(name) {
            return Err(invalid("built-in styles have no base".to_string()));
        }
        existing(settings, base)?;
    }
    let mut changed = settings.clone();
    style_mut(&mut changed, name)?.base = base.map(str::to_string);
    if &changed == settings {
        return Ok(Vec::new());
    }
    if let (_, Some(ChainProblem::Cycle(mut cycle))) = chain(&changed, name) {
        // A cycle further down the chain was there before.
        if cycle.last().is_some_and(|last| last == name) {
            let text = std::mem::take(&mut cycle).join(" → ");
            return Err(invalid(format!("{text} is a cycle")));
        }
    }
    Ok(vec![settings_op(changed)])
}

/// Renames a style: the elements that use it and the styles based on it follow.
pub fn rename_style(
    scenes: &[Scene],
    settings: &Settings,
    old: &str,
    new: &str,
) -> Result<Vec<Op>, OpError> {
    existing(settings, old)?;
    if is_builtin(old) {
        return Err(OpError::InvalidValue {
            member: "rename",
            reason: format!("\"{old}\" is a built-in style"),
        });
    }
    if old == new {
        return Ok(Vec::new());
    }
    free_style_name(settings, new)?;
    let mut changed = settings.clone();
    for (name, style) in &mut changed.styles {
        if name == old {
            *name = new.to_string();
        }
        if style.base.as_deref() == Some(old) {
            style.base = Some(new.to_string());
        }
    }
    let mut ops = vec![settings_op(changed)];
    for scene in scenes {
        scene.walk(&mut |element| {
            if element.style() == Some(old) {
                let own = element.own().clone();
                ops.push(set_link(scene, element.id(), Some(new.to_string()), own));
            }
        });
    }
    Ok(ops)
}

/// Deletes a style. Nothing changes how it looks: its users get the built-in style of their kind
/// with its properties set on them, and the styles based on it take its properties and base.
/// Returns the ops and how many elements used it.
pub fn delete_style(
    scenes: &[Scene],
    settings: &Settings,
    name: &str,
) -> Result<(Vec<Op>, usize), OpError> {
    existing(settings, name)?;
    if is_builtin(name) {
        return Err(OpError::InvalidValue {
            member: "delete",
            reason: format!("\"{name}\" is a built-in style"),
        });
    }
    let mut changed = settings.clone();
    changed.styles.retain(|(n, _)| n != name);
    let kept = crate::palette::keep_looks(scenes, settings, &mut changed);
    let users = kept.styles.iter().map(|(_, count)| count).sum();
    let mut ops = kept.ops;
    ops.push(settings_op(changed));
    Ok((ops, users))
}
