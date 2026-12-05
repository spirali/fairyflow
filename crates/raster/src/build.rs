//! Constructors for display-tree nodes, so callers need not fill every field.

use crate::{
    Camera, Color, Inheritable, Node, NodeBox, NodeKind, Paint, Position, RenderContext, Scene,
    Size, Style, TextAlign, TextChild, TextSpan, TextStyle, measure_text,
};
use fairyflow_core::LineCap;
use std::sync::Arc;

fn node_box(x: f64, y: f64, width: f64, height: f64) -> NodeBox {
    NodeBox {
        position: Position::new(x, y),
        size: Size { width, height },
        z_level: Inheritable::Own(0.0),
        scale_x: 1.0,
        scale_y: 1.0,
        rotation: 0.0,
        pivot_x: 0.5,
        pivot_y: 0.5,
    }
}

/// A scene whose camera shows it unzoomed.
pub fn scene(width: f64, height: f64, background: Color, children: Vec<Node>) -> Scene {
    Scene {
        width,
        height,
        fill_color: background,
        camera: Camera {
            camera_zoom: 1.0,
            camera_x: width * 0.5,
            camera_y: height * 0.5,
        },
        children,
    }
}

pub struct RectStyle {
    pub fill: Color,
    pub stroke: Option<StrokeStyle>,
    pub corner_radius: f64,
}

/// An outline, with the dashes and ends of [`Style`].
pub struct StrokeStyle {
    pub color: Color,
    pub width: f64,
    pub dash: Arc<[f64]>,
    pub dash_offset: f64,
    pub line_cap: LineCap,
}

impl StrokeStyle {
    /// A solid outline with flat ends.
    pub fn solid(color: Color, width: f64) -> StrokeStyle {
        StrokeStyle {
            color,
            width,
            ..StrokeStyle::none()
        }
    }

    /// No outline at all.
    pub(crate) fn none() -> StrokeStyle {
        StrokeStyle {
            color: Color::from_rgba8(0, 0, 0, 0),
            width: 0.0,
            dash: Arc::from([]),
            dash_offset: 0.0,
            line_cap: LineCap::Flat,
        }
    }

    /// A shape's painting style with this outline.
    pub(crate) fn with_fill(self, fill: impl Into<Paint>) -> Style {
        Style {
            fill_color: fill.into(),
            stroke_color: self.color,
            stroke_width: self.width,
            alpha: 1.0,
            dash: self.dash,
            dash_offset: self.dash_offset,
            line_cap: self.line_cap,
        }
    }
}

pub fn rect(id: u64, x: f64, y: f64, width: f64, height: f64, style: RectStyle) -> Node {
    let stroke = style.stroke.unwrap_or_else(StrokeStyle::none);
    Node {
        id,
        kind: NodeKind::Rect {
            node_box: node_box(x, y, width, height),
            style: stroke.with_fill(style.fill),
            radius: style.corner_radius,
        },
    }
}

pub fn image(
    id: u64,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    path: &str,
    keep_aspect: bool,
) -> Node {
    Node {
        id,
        kind: NodeKind::Image {
            node_box: node_box(x, y, width, height),
            alpha: 1.0,
            path: Arc::new(path.to_string()),
            keep_aspect,
            layers: Vec::new(),
            hidden_layers: Vec::new(),
            all_svg_layers: Arc::new(Vec::new()),
        },
    }
}

pub struct TextOptions<'a> {
    pub family: &'a str,
    pub size: f64,
    pub color: Color,
}

/// One line of text at its natural size.
pub fn text(
    context: &RenderContext,
    id: u64,
    x: f64,
    y: f64,
    content: &str,
    options: TextOptions<'_>,
) -> Node {
    let text_style = TextStyle {
        fill_color: Inheritable::Own(Paint::Solid(options.color)),
        stroke_color: Inheritable::Own(Color::from_rgba8(0, 0, 0, 0)),
        stroke_width: Inheritable::Own(0.0),
        alpha: Inheritable::Own(1.0),
        font_family: Inheritable::Own(Arc::new(options.family.to_string())),
        font_size: Inheritable::Own(options.size),
        font_weight: Inheritable::Own(400.0),
        italic: Inheritable::Own(false),
        underline: Inheritable::Own(0.0),
        strike: Inheritable::Own(0.0),
    };
    let lines = vec![TextChild::Span(TextSpan {
        id: id + 1,
        text: Arc::new(content.to_string()),
        text_style: text_style.clone(),
        underline_color: None,
        underline_width: None,
        underline_offset: None,
        strike_color: None,
        strike_width: None,
        strike_offset: None,
        override_offset: None,
        override_transform: None,
    })];
    let (width, height) = measure_text(context, &lines, None, TextAlign::Left);
    Node {
        id,
        kind: NodeKind::Text {
            node_box: node_box(x, y, f64::from(width), f64::from(height)),
            keep_aspect: false,
            wrap: None,
            text_align: TextAlign::Left,
            text_style,
            sh_language: None,
            sh_theme: None,
            uncommon: None,
            lines: lines.into(),
        },
    }
}
