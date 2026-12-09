//! Static edit.

use super::*;
use crate::gradient::Gradient;
use crate::style::{DashRef, Fill, NumberRef, StyleProps};

pub(super) fn number(value: f64) -> Value {
    Value::Number(Ratio::from_f64(value).unwrap_or(Ratio::ZERO))
}

pub(super) fn point(x: f64, y: f64) -> Value {
    let coord = |v: f64| Coord::from_f64(v).unwrap_or(Coord::ZERO);
    Value::Point(coord(x), coord(y))
}

/// A property's value when it has no keys. For a position, the numbers the
/// placement stores: `x` and `y`. An unset focus has no stored value: it reads as the origin
/// here, and callers that know the current view use `static_value_with`.
pub fn static_value(element: &Element, property: Property) -> Value {
    static_value_with(element, property, None)
}

/// `static_value`, where an unset focus is `current_focus`: the focus the group or slide shows
/// now (its box centre), from the resolved scene's `played_camera`.
pub fn static_value_with(
    element: &Element,
    property: Property,
    current_focus: Option<(f64, f64)>,
) -> Value {
    let transform = element.transform();
    let placement = match element.placement() {
        Placement::Absolute { x, y } => (*x, *y),
        Placement::Auto { .. } => (Coord::ZERO, Coord::ZERO),
    };
    let transparent = Value::Color(Color::from_rgba8(0, 0, 0, 0).into());
    match property {
        Property::Zoom => match element.kind() {
            ElementKind::Group(group) => Value::Number(group.zoom()),
            _ => Value::Number(Ratio::ONE),
        },
        Property::Focus => {
            let stored = match element.kind() {
                ElementKind::Group(group) => group.focus(),
                _ => None,
            };
            match (stored, current_focus) {
                (Some((x, y)), _) => Value::Point(x, y),
                (None, Some((x, y))) => point(x, y),
                (None, None) => Value::Point(Coord::ZERO, Coord::ZERO),
            }
        }
        Property::X => number(placement.0.to_f64()),
        Property::Y => number(placement.1.to_f64()),
        Property::ScaleX => Value::Number(transform.scale_x()),
        Property::ScaleY => Value::Number(transform.scale_y()),
        Property::Rotation => number(transform.rotation().to_f64()),
        Property::Opacity => Value::Number(transform.opacity()),
        Property::ClipLeft => Value::Number(transform.clip_left()),
        Property::ClipTop => Value::Number(transform.clip_top()),
        Property::ClipRight => Value::Number(transform.clip_right()),
        Property::ClipBottom => Value::Number(transform.clip_bottom()),
        Property::Fill => match element.kind().fill() {
            None => transparent,
            Some(crate::model::Paint::Color(c)) => Value::Color(c.clone()),
            Some(crate::model::Paint::Linear(g)) => Value::Linear(std::sync::Arc::new(g.clone())),
        },
        Property::StrokeColor => element
            .kind()
            .stroke()
            .map_or(transparent, |s| Value::Color(s.color.clone())),
        Property::StrokeWidth => number(element.kind().stroke().map_or(0.0, |s| s.width.to_f64())),
        Property::Dash => Value::Dash(
            element
                .kind()
                .stroke()
                .map_or_else(|| Arc::from([]), |s| s.dash.as_slice().into()),
        ),
        Property::DashOffset => number(
            element
                .kind()
                .stroke()
                .map_or(0.0, |s| s.dash_offset.to_f64()),
        ),
        Property::Shape => match element.kind() {
            ElementKind::Path(path) => Value::Shape(Arc::new(path.shape().clone())),
            _ => number(0.0),
        },
        Property::W | Property::H => {
            let Some((w, h)) = element.kind().size() else {
                return number(0.0);
            };
            let length = if property == Property::W { w } else { h };
            number(length.map_or(0.0, Coord::to_f64))
        }
        Property::AlignX | Property::AlignY => {
            let ElementKind::Group(group) = element.kind() else {
                return number(0.5);
            };
            let (fx, fy) = group.align();
            Value::Number(if property == Property::AlignX { fx } else { fy })
        }
        Property::EndX | Property::EndY => {
            let ElementKind::Path(path) = element.kind() else {
                return number(0.0);
            };
            let Some(end) = path.end() else {
                return number(0.0);
            };
            number(
                if property == Property::EndX {
                    end.x
                } else {
                    end.y
                }
                .to_f64(),
            )
        }
    }
}

/// A property's value at a moment.
pub fn value_at(
    scene: &Scene,
    element: &Element,
    property: Property,
    at: (usize, f64),
    colors: &[(String, ConstValue)],
) -> Value {
    value_at_with(scene, element, property, at, colors, None)
}

/// `value_at`, where an unset, unkeyed focus is `current_focus` (see `static_value_with`).
/// A keyed zoom and focus are read as playback shows them (research R-04, R-05).
pub fn value_at_with(
    scene: &Scene,
    element: &Element,
    property: Property,
    at: (usize, f64),
    colors: &[(String, ConstValue)],
    current_focus: Option<(f64, f64)>,
) -> Value {
    if matches!(property, Property::Zoom | Property::Focus) && element.track(property).is_some() {
        let (zoom, focus) = crate::eval::camera_values(
            element.track(Property::Zoom),
            element.track(Property::Focus),
            scene,
            at,
            colors,
        );
        match (property, zoom, focus) {
            (Property::Zoom, Some(z), _) => return number(z),
            (Property::Focus, _, Some((x, y))) => return point(x, y),
            _ => {}
        }
    }
    element
        .track(property)
        .and_then(|track| sample(track, &scene.segment_order(), at.0, at.1, colors))
        .unwrap_or_else(|| static_value_with(element, property, current_focus))
}

pub(super) fn coord_of(value: &Value) -> Result<Coord, OpError> {
    let number = value.as_number().ok_or(OpError::InvalidGeometry)?;
    Coord::from_f64(number).map_err(OpError::from)
}

/// The op that sets a property's static value, the one it has when it has no keys.
pub fn static_op(
    scene: &Scene,
    element: &Element,
    property: Property,
    value: Value,
) -> Result<Op, OpError> {
    static_op_with(
        scene,
        element,
        property,
        value,
        crate::style::BUILTIN_LINE_WIDTH,
    )
}

/// `static_op`, where an element without a stroke that gets a stroke color or dashes also gets
/// a width of `line_width` (the project's, so the preview and the commit agree). Appearance is
/// set on the element itself.
pub fn static_op_with(
    scene: &Scene,
    element: &Element,
    property: Property,
    value: Value,
    line_width: Coord,
) -> Result<Op, OpError> {
    let (scene_id, id) = (scene.id().clone(), *element.id());
    let color = || value.as_color().cloned().ok_or(OpError::InvalidGeometry);
    let set_kind = |kind| {
        Ok(Op::SetElementKind {
            scene: scene_id.clone(),
            id,
            kind,
        })
    };
    let set_transform = |change: &dyn Fn(&mut Transform)| {
        let mut transform = *element.transform();
        change(&mut transform);
        Ok(Op::SetTransform {
            scene: scene_id.clone(),
            id,
            transform,
        })
    };
    let ratio = || match &value {
        Value::Number(n) => Ok(*n),
        _ => Err(OpError::InvalidGeometry),
    };
    let not_on_kind = |kind: &ElementKind| {
        Err(OpError::PropertyNotOnKind(
            property.name().to_string(),
            kind.name().to_string(),
        ))
    };
    match property {
        Property::Zoom | Property::Focus => {
            let ElementKind::Group(group) = element.kind() else {
                return not_on_kind(element.kind());
            };
            let group = crate::model::Group::clone(group);
            let group = if property == Property::Zoom {
                let zoom = ratio()?;
                if zoom <= Ratio::ZERO {
                    return Err(OpError::InvalidValue {
                        member: "zoom",
                        reason: "must be greater than 0".into(),
                    });
                }
                group.with_zoom(zoom)
            } else {
                let Value::Point(x, y) = value else {
                    return Err(OpError::InvalidValue {
                        member: "focus",
                        reason: "expected a point".into(),
                    });
                };
                group.with_focus(Some((x, y)))
            };
            set_kind(ElementKind::Group(group))
        }
        Property::W | Property::H => {
            let Some((w, h)) = element.kind().size() else {
                return not_on_kind(element.kind());
            };
            let size = Some(coord_of(&value)?);
            let (w, h) = if property == Property::W {
                (size, h)
            } else {
                (w, size)
            };
            match element.kind().with_size(w, h) {
                Some(kind) => set_kind(kind),
                None => not_on_kind(element.kind()),
            }
        }
        Property::AlignX | Property::AlignY => {
            let ElementKind::Group(group) = element.kind() else {
                return not_on_kind(element.kind());
            };
            let (fx, fy) = group.align();
            let n = ratio()?;
            let align = if property == Property::AlignX {
                (n, fy)
            } else {
                (fx, n)
            };
            set_kind(ElementKind::Group(group.clone().with_align(align)))
        }
        Property::Shape => {
            let shape = value.as_shape().ok_or(OpError::InvalidGeometry)?;
            match element.kind() {
                ElementKind::Path(p) => {
                    let mut path = p.clone();
                    path.shape = (**shape).clone();
                    set_kind(ElementKind::Path(path))
                }
                other => not_on_kind(other),
            }
        }
        Property::EndX | Property::EndY => {
            let ElementKind::Path(a) = element.kind() else {
                return not_on_kind(element.kind());
            };
            if a.end().is_none() {
                return not_on_kind(element.kind());
            }
            let number = coord_of(&value)?;
            let mut arrow = a.clone();
            let is_x = property == Property::EndX;
            let Some(end) = &mut arrow.end else {
                return not_on_kind(element.kind());
            };
            *(if is_x { &mut end.x } else { &mut end.y }) = number;
            set_kind(ElementKind::Path(arrow))
        }
        Property::X | Property::Y => {
            let number = coord_of(&value)?;
            let placement = match element.placement().clone() {
                Placement::Absolute { x, y } => {
                    if property == Property::X {
                        Placement::at(number, y)
                    } else {
                        Placement::at(x, number)
                    }
                }
                Placement::Auto { .. } => {
                    if property == Property::X {
                        Placement::at(number, Coord::ZERO)
                    } else {
                        Placement::at(Coord::ZERO, number)
                    }
                }
            };
            Ok(Op::SetPlacement {
                scene: scene_id,
                id,
                placement,
            })
        }
        Property::ScaleX => {
            let n = ratio()?;
            set_transform(&|t| t.scale_x = n)
        }
        Property::ScaleY => {
            let n = ratio()?;
            set_transform(&|t| t.scale_y = n)
        }
        Property::Rotation => {
            let n = coord_of(&value)?;
            set_transform(&|t| t.rotation = n)
        }
        Property::Opacity => {
            let n = ratio()?;
            set_transform(&|t| t.opacity = n)
        }
        Property::ClipLeft => {
            let n = ratio()?;
            set_transform(&|t| t.clip_left = n)
        }
        Property::ClipTop => {
            let n = ratio()?;
            set_transform(&|t| t.clip_top = n)
        }
        Property::ClipRight => {
            let n = ratio()?;
            set_transform(&|t| t.clip_right = n)
        }
        Property::ClipBottom => {
            let n = ratio()?;
            set_transform(&|t| t.clip_bottom = n)
        }
        Property::Fill
        | Property::StrokeColor
        | Property::StrokeWidth
        | Property::Dash
        | Property::DashOffset => {
            if !StyleProps::applies_to(property.name(), element.kind(), false) {
                return not_on_kind(element.kind());
            }
            let mut own = element.own().clone();
            let number = || coord_of(&value).map(NumberRef::Literal);
            match property {
                Property::Fill => {
                    own.fill = Some(match value.as_gradient() {
                        Some(gradient) => Fill::Linear(Gradient::clone(gradient)),
                        None => Fill::Color(color()?),
                    })
                }
                Property::StrokeColor => own.stroke_color = Some(color()?),
                Property::StrokeWidth => own.stroke_width = Some(number()?),
                Property::DashOffset => own.dash_offset = Some(number()?),
                _ => {
                    let lengths = value.as_dash().ok_or(OpError::InvalidGeometry)?;
                    own.dash = Some(DashRef::Literal(lengths.to_vec()));
                }
            }
            let strokeless = element.kind().stroke().is_none();
            if strokeless && !matches!(property, Property::Fill | Property::StrokeWidth) {
                own.stroke_width = Some(NumberRef::Literal(line_width));
            }
            Ok(Op::SetElementStyle {
                scene: scene_id,
                id,
                style: element.style().map(str::to_string),
                own,
            })
        }
    }
}
