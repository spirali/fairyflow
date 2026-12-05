//! Rectangles, ellipses and paths, with the outlines, gradients and dashes the raster
//! renderer gives them.

use crate::{opacity, paint, transform, visible};
use fairyflow_raster::{
    AffineTransform, NodeBox, Paint, PathCommand, PathVerb, Style, build_cropped_path_verbs,
    build_ellipse_verbs, build_rounded_rect_verbs, gradient_line_endpoints, transform_node_box,
    verbs_bounds,
};
use krilla::color::rgb;
use krilla::geom::{Path, PathBuilder, Transform};
use krilla::num::NormalizedF32;
use krilla::paint::{
    Fill, FillRule, LineCap, LinearGradient, SpreadMethod, Stop, Stroke, StrokeDash,
};
use krilla::surface::Surface;

/// The raster renderer's miter limit.
const MITER_LIMIT: f32 = 4.0;
/// A box thinner than this is not filled, as in the raster renderer.
const NEARLY_ZERO: f32 = 1.0 / 4096.0;

/// How a path is painted.
#[derive(Default)]
pub(crate) struct Look {
    pub fill: Option<Fill>,
    pub stroke: Option<Stroke>,
}

impl Look {
    pub fn filled((color, opacity): (rgb::Color, NormalizedF32)) -> Look {
        Look {
            fill: Some(Fill {
                paint: color.into(),
                opacity,
                rule: FillRule::NonZero,
            }),
            stroke: None,
        }
    }
}

pub(crate) fn build(verbs: &[PathVerb]) -> Option<Path> {
    let mut path = PathBuilder::new();
    for verb in verbs {
        match *verb {
            PathVerb::MoveTo(x, y) => path.move_to(x, y),
            PathVerb::LineTo(x, y) => path.line_to(x, y),
            PathVerb::QuadTo(cx, cy, x, y) => path.quad_to(cx, cy, x, y),
            PathVerb::CubicTo(ax, ay, bx, by, x, y) => path.cubic_to(ax, ay, bx, by, x, y),
            PathVerb::Close => path.close(),
        }
    }
    path.finish()
}

pub(crate) fn draw(surface: &mut Surface<'_>, path: &Path, look: &Look) {
    // Without either, krilla would paint black.
    if look.fill.is_none() && look.stroke.is_none() {
        return;
    }
    surface.set_fill(look.fill.clone());
    surface.set_stroke(look.stroke.clone());
    surface.draw_path(path);
}

pub(crate) fn draw_rect(
    surface: &mut Surface<'_>,
    (x, y, w, h): (f32, f32, f32, f32),
    look: &Look,
) {
    let verbs = [
        PathVerb::MoveTo(x, y),
        PathVerb::LineTo(x + w, y),
        PathVerb::LineTo(x + w, y + h),
        PathVerb::LineTo(x, y + h),
        PathVerb::Close,
    ];
    if let Some(path) = build(&verbs) {
        draw(surface, &path, look);
    }
}

/// `bounds` is the drawn path's box, for the "too thin to fill" check the raster renderer
/// makes too. A gradient spans its own box, from the core (feature 033, R-07).
fn look_of(style: &Style, bounds: (f32, f32, f32, f32), parent_alpha: f32) -> Look {
    let alpha = parent_alpha * style.alpha as f32;
    let (_, _, w, h) = bounds;
    let filled = !style.fill_color.is_transparent() && w > NEARLY_ZERO && h > NEARLY_ZERO;
    let fill = filled
        .then(|| match &style.fill_color {
            Paint::Solid(color) => Look::filled(paint(color, alpha)).fill,
            Paint::LinearGradient {
                stops,
                angle,
                bounds,
            } => {
                let ((x1, y1), (x2, y2)) = gradient_line_endpoints(*angle, *bounds);
                let stops: Vec<Stop> = stops
                    .iter()
                    .map(|(offset, color)| {
                        let (color, opacity_of_stop) = paint(color, alpha);
                        Stop {
                            offset: opacity(*offset as f32),
                            color: color.into(),
                            opacity: opacity_of_stop,
                        }
                    })
                    .collect();
                let gradient = LinearGradient {
                    x1,
                    y1,
                    x2,
                    y2,
                    transform: Transform::identity(),
                    spread_method: SpreadMethod::Pad,
                    stops,
                    anti_alias: true,
                };
                Some(Fill {
                    paint: gradient.into(),
                    opacity: NormalizedF32::ONE,
                    rule: FillRule::NonZero,
                })
            }
        })
        .flatten();
    let stroke = (!style.stroke_color.is_transparent()).then(|| {
        let (color, opacity) = paint(&style.stroke_color, alpha);
        Stroke {
            paint: color.into(),
            width: style.stroke_width as f32,
            miter_limit: MITER_LIMIT,
            opacity,
            line_cap: match style.line_cap {
                fairyflow_core::LineCap::Flat => LineCap::Butt,
                fairyflow_core::LineCap::Round => LineCap::Round,
                fairyflow_core::LineCap::Square => LineCap::Square,
            },
            dash: dash_of(style),
            ..Stroke::default()
        }
    });
    Look { fill, stroke }
}

/// The style's dash pattern, if it has one.
fn dash_of(style: &Style) -> Option<StrokeDash> {
    let repeat: f64 = style.dash.iter().sum();
    (repeat > 0.0).then(|| StrokeDash {
        array: style.dash.iter().map(|d| *d as f32).collect(),
        // A PDF dash phase may not be negative, so it is brought into the first repeat.
        offset: style.dash_offset.rem_euclid(repeat) as f32,
    })
}

/// Draws `verbs`, given in the space `to_page` maps to the page.
fn shape(
    surface: &mut Surface<'_>,
    verbs: &[PathVerb],
    style: &Style,
    to_page: AffineTransform,
    alpha: f32,
) {
    if !visible(to_page) {
        return;
    }
    let (Some(path), Some(bounds)) = (build(verbs), verbs_bounds(verbs)) else {
        return;
    };
    let look = look_of(style, bounds, alpha);
    surface.push_transform(&transform(to_page));
    draw(surface, &path, &look);
    surface.pop();
}

pub(crate) fn rect(
    surface: &mut Surface<'_>,
    node_box: &NodeBox,
    style: &Style,
    radius: f64,
    parent: AffineTransform,
    alpha: f32,
) {
    let (w, h) = (node_box.size.width as f32, node_box.size.height as f32);
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let verbs = build_rounded_rect_verbs(w, h, radius as f32);
    shape(
        surface,
        &verbs,
        style,
        transform_node_box(node_box, parent),
        alpha,
    );
}

pub(crate) fn ellipse(
    surface: &mut Surface<'_>,
    node_box: &NodeBox,
    style: &Style,
    parent: AffineTransform,
    alpha: f32,
) {
    let (w, h) = (node_box.size.width as f32, node_box.size.height as f32);
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let verbs = build_ellipse_verbs(w, h);
    shape(
        surface,
        &verbs,
        style,
        transform_node_box(node_box, parent),
        alpha,
    );
}

pub(crate) fn path(
    surface: &mut Surface<'_>,
    style: &Style,
    commands: &[PathCommand],
    (from, to): (f64, f64),
    parent: AffineTransform,
    alpha: f32,
) {
    let verbs = build_cropped_path_verbs(commands, from, to);
    shape(surface, &verbs, style, parent, alpha);
}
