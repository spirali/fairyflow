//! Turns a resolved scene into pixels. Every output shares this path.

use crate::build::{self, RectStyle};
use crate::{Color, Node, RasterRenderer, Region, RenderContext, Scene};
use ff2_core::{ResolvedKind, ResolvedScene, Settings};
use tiny_skia::Pixmap;

fn color(value: ff2_core::Color) -> Color {
    let [r, g, b, a] = value.rgba8();
    Color::from_rgba8(r, g, b, a)
}

fn display_scene(resolved: &ResolvedScene, settings: &Settings) -> Scene {
    let nodes: Vec<Node> = resolved
        .elements
        .iter()
        .enumerate()
        .map(|(index, element)| {
            let ResolvedKind::Rect {
                fill,
                stroke,
                corner_radius,
            } = &element.kind;
            build::rect(
                index as u64 + 1,
                element.bounds.x,
                element.bounds.y,
                element.bounds.w,
                element.bounds.h,
                RectStyle {
                    fill: color(*fill),
                    stroke: stroke.map(|s| (color(s.color), s.width.to_f64())),
                    corner_radius: *corner_radius,
                },
            )
        })
        .collect();
    let (width, height) = settings.resolution;
    build::scene(
        f64::from(width),
        f64::from(height),
        color(settings.defaults.background),
        nodes,
    )
}

/// The size in device pixels of a slide rendered `target_width` wide.
pub fn frame_size(settings: &Settings, target_width: u32) -> (u32, u32) {
    let (width, height) = settings.resolution;
    let scale = f64::from(target_width) / f64::from(width);
    (
        target_width,
        (f64::from(height) * scale).round().max(1.0) as u32,
    )
}

/// Renders `resolved` `target_width` pixels wide. With a `region`, only that
/// part is rendered; the result equals the same area of a full render.
pub fn render(
    context: &RenderContext,
    resolved: &ResolvedScene,
    settings: &Settings,
    target_width: u32,
    region: Option<Region>,
) -> Pixmap {
    let scene = display_scene(resolved, settings);
    let scale = target_width as f32 / settings.resolution.0 as f32;
    let (width, height) = frame_size(settings, target_width);
    let region = region.unwrap_or(Region {
        x: 0,
        y: 0,
        width,
        height,
    });
    RasterRenderer { context }.render_region(&scene, scale, region)
}
