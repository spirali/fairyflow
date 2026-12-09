//! Turns a resolved scene into pixels. Every output shares this path.

use crate::build::{self, RectStyle, StrokeStyle};
use crate::{
    Camera, ClipRect, Color, Inheritable, Node, NodeBox, NodeKind, Paint, PathCommand, Position,
    RasterRenderer, Region, RenderContext, Scene, Size, Style, TextAlign,
};
use fairyflow_core::eval::ResolvedStroke as Stroke;
use fairyflow_core::eval::{Bounds, GroupCamera, ResolvedElement};
use fairyflow_core::path_end::HeadShape;
use fairyflow_core::{ResolvedFill, ResolvedKind, ResolvedScene, Settings};
use std::sync::Arc;
use tiny_skia::{Pixmap, PixmapMut};

fn transparent() -> Color {
    Color::from_rgba8(0, 0, 0, 0)
}
/// The stripes of a missing image, per the design addendum.
fn placeholder_background() -> Color {
    Color::from_rgba8(0x29, 0x2b, 0x31, 0xff)
}
fn placeholder_stripe() -> Color {
    Color::from_rgba8(0x75, 0x79, 0x8c, 0xff)
}
fn placeholder_icon() -> Color {
    Color::from_rgba8(0xcf, 0xd3, 0xe5, 0xff)
}
const PLACEHOLDER_STRIPE_SPACING: f64 = 24.0;

fn color(value: fairyflow_core::Color) -> Color {
    let [r, g, b, a] = value.rgba8();
    Color::from_rgba8(r, g, b, a)
}

fn shape_box((x, y): (f64, f64), size: Bounds) -> NodeBox {
    NodeBox {
        position: Position::new(x + size.x, y + size.y),
        size: Size {
            width: size.w,
            height: size.h,
        },
        z_level: Inheritable::Own(0.0),
        scale_x: 1.0,
        scale_y: 1.0,
        rotation: 0.0,
        pivot_x: 0.0,
        pivot_y: 0.0,
    }
}

fn stroke_style(stroke: &Stroke) -> StrokeStyle {
    StrokeStyle {
        color: color(stroke.color),
        width: stroke.width.to_f64(),
        dash: stroke.dash.clone(),
        dash_offset: stroke.dash_offset,
        line_cap: stroke.line_cap,
    }
}

/// A resolved fill as paint. `offset` moves the gradient box from the element's own
/// coordinates into the drawn path's.
fn paint(fill: &ResolvedFill, (dx, dy): (f64, f64)) -> Paint {
    match fill {
        ResolvedFill::Solid(c) => Paint::Solid(color(*c)),
        ResolvedFill::Linear {
            angle,
            stops,
            bounds: (x, y, w, h),
        } => Paint::LinearGradient {
            stops: stops.iter().map(|(pos, c)| (*pos, color(*c))).collect(),
            angle: *angle,
            bounds: ((x + dx) as f32, (y + dy) as f32, *w as f32, *h as f32),
        },
    }
}

fn shape_style(fill: Option<Paint>, stroke: Option<&Stroke>) -> Style {
    stroke
        .map_or_else(StrokeStyle::none, stroke_style)
        .with_fill(fill.unwrap_or_else(|| transparent().into()))
}

fn path_node(id: u64, style: Style, commands: Vec<PathCommand>) -> Node {
    Node {
        id,
        kind: NodeKind::Path {
            style,
            z_level: Inheritable::Own(0.0),
            crop_start: 0.0,
            crop_end: 1.0,
            children: commands,
        },
    }
}

fn line_commands(start: (f64, f64), end: (f64, f64)) -> Vec<PathCommand> {
    vec![
        PathCommand::Move {
            id: 0,
            position: Position::new(start.0, start.1),
        },
        PathCommand::Line {
            id: 0,
            position: Position::new(end.0, end.1),
        },
    ]
}

/// Cubic segments as path commands, offset by `origin`.
fn cubic_commands(
    (ox, oy): (f64, f64),
    segments: &[fairyflow_core::shape::CubicSegment],
    closed: bool,
) -> Vec<PathCommand> {
    let mut commands = Vec::with_capacity(segments.len() + 2);
    let Some(first) = segments.first() else {
        return commands;
    };
    commands.push(PathCommand::Move {
        id: 0,
        position: Position::new(first.p0.x + ox, first.p0.y + oy),
    });
    for s in segments {
        // Control points are relative: the first to the segment's start, the
        // second to its end.
        commands.push(PathCommand::Cubic {
            id: 0,
            position: Position::new(s.p3.x + ox, s.p3.y + oy),
            c1_x: s.p1.x - s.p0.x,
            c1_y: s.p1.y - s.p0.y,
            c2_x: s.p2.x - s.p3.x,
            c2_y: s.p2.y - s.p3.y,
        });
    }
    if closed {
        commands.push(PathCommand::Close { id: 0 });
    }
    commands
}

/// The commands of a polygon or polyline, offset by `origin`.
fn poly_commands((ox, oy): (f64, f64), points: &[(f64, f64)], closed: bool) -> Vec<PathCommand> {
    let mut commands: Vec<PathCommand> = points
        .iter()
        .enumerate()
        .map(|(i, (x, y))| {
            let position = Position::new(x + ox, y + oy);
            if i == 0 {
                PathCommand::Move { id: 0, position }
            } else {
                PathCommand::Line { id: 0, position }
            }
        })
        .collect();
    if closed && !commands.is_empty() {
        commands.push(PathCommand::Close { id: 0 });
    }
    commands
}

/// A circle as four cubic arcs, offset by `origin`.
fn circle_commands(origin: (f64, f64), (cx, cy): (f64, f64), r: f64) -> Vec<PathCommand> {
    let segments = fairyflow_core::shape::circle_segments((cx, cy), r);
    cubic_commands(origin, &segments, true)
}

/// The paths drawing an arrow's heads.
fn head_nodes(id: u64, origin: (f64, f64), heads: &[HeadShape], stroke: &Stroke) -> Vec<Node> {
    // Heads are solid with flat ends, whatever the body's pattern (feature 027, FR-005).
    let solid = Stroke {
        dash: std::sync::Arc::from([]),
        dash_offset: 0.0,
        line_cap: fairyflow_core::LineCap::Flat,
        ..stroke.clone()
    };
    heads
        .iter()
        .enumerate()
        .map(|(i, head)| {
            let id = id + 1 + i as u64;
            match head {
                HeadShape::Polygon { points, filled } => {
                    let fill = filled.then(|| Paint::Solid(color(solid.color)));
                    let outline = (!filled).then_some(&solid);
                    path_node(
                        id,
                        shape_style(fill, outline),
                        poly_commands(origin, points, true),
                    )
                }
                HeadShape::Polyline { points } => path_node(
                    id,
                    shape_style(None, Some(&solid)),
                    poly_commands(origin, points, false),
                ),
                HeadShape::Circle { center, radius } => path_node(
                    id,
                    shape_style(Some(color(solid.color).into()), None),
                    circle_commands(origin, *center, *radius),
                ),
            }
        })
        .collect()
}

/// How far a side that is not cut reaches, so clip rectangles stay finite.
const UNBOUNDED: f32 = 1.0e6;

fn clip_rect(window: fairyflow_core::eval::ClipWindow) -> ClipRect {
    let left = window.left.map_or(-UNBOUNDED, |v| v as f32);
    let top = window.top.map_or(-UNBOUNDED, |v| v as f32);
    let right = window.right.map_or(UNBOUNDED, |v| v as f32);
    let bottom = window.bottom.map_or(UNBOUNDED, |v| v as f32);
    ClipRect {
        x: left,
        y: top,
        w: right - left,
        h: bottom - top,
    }
}

/// The renderer's camera for a box whose centre is `box_center` and whose content is zoomed by
/// `camera` about `content_center` (feature 036, research R-01). The renderer maps the camera
/// point to the box centre; the core maps the focus to the content centre, so the camera point
/// is shifted by the difference, scaled back by the zoom.
fn camera_for(
    camera: Option<GroupCamera>,
    box_center: (f64, f64),
    content_center: (f64, f64),
) -> Camera {
    match camera {
        None => Camera {
            camera_zoom: 1.0,
            camera_x: box_center.0,
            camera_y: box_center.1,
        },
        Some(GroupCamera { zoom, focus }) => Camera {
            camera_zoom: zoom,
            camera_x: focus.0 + (box_center.0 - content_center.0) / zoom,
            camera_y: focus.1 + (box_center.1 - content_center.1) / zoom,
        },
    }
}

/// A group of `children`, drawn in the box's own coordinates; `camera` zooms them.
fn group_node(
    id: u64,
    node_box: NodeBox,
    alpha: f64,
    clip: Option<ClipRect>,
    children: Vec<Node>,
) -> Node {
    let box_center = (node_box.size.width * 0.5, node_box.size.height * 0.5);
    zoomed_group_node(
        id,
        node_box,
        alpha,
        clip,
        children,
        camera_for(None, box_center, box_center),
    )
}

fn zoomed_group_node(
    id: u64,
    node_box: NodeBox,
    alpha: f64,
    clip: Option<ClipRect>,
    children: Vec<Node>,
    camera: Camera,
) -> Node {
    Node {
        id,
        kind: NodeKind::Group {
            node_box,
            alpha,
            clip,
            camera,
            children,
        },
    }
}

/// The hatched area drawn in place of an image that cannot be read.
fn placeholder(id: u64, element: &ResolvedElement, origin: (f64, f64)) -> Node {
    let size = element.local_bounds;
    let (w, h) = (size.w, size.h);
    let mut children = vec![build::rect(
        id + 1,
        0.0,
        0.0,
        w,
        h,
        RectStyle {
            fill: placeholder_background(),
            stroke: None,
            corner_radius: 0.0,
        },
    )];
    let stripe = StrokeStyle::solid(placeholder_stripe(), 3.0).with_fill(transparent());
    let mut offset = PLACEHOLDER_STRIPE_SPACING;
    let mut stripe_id = id + 2;
    while offset < w + h {
        children.push(path_node(
            stripe_id,
            stripe.clone(),
            line_commands((offset, 0.0), (offset - h, h)),
        ));
        offset += PLACEHOLDER_STRIPE_SPACING;
        stripe_id += 1;
    }
    let icon = (w.min(h) * 0.2).clamp(12.0, 64.0);
    let (cx, cy) = (w / 2.0, h / 2.0);
    let triangle = vec![
        PathCommand::Move {
            id: 0,
            position: Position::new(cx, cy - icon / 2.0),
        },
        PathCommand::Line {
            id: 0,
            position: Position::new(cx + icon / 2.0, cy + icon / 2.0),
        },
        PathCommand::Line {
            id: 0,
            position: Position::new(cx - icon / 2.0, cy + icon / 2.0),
        },
        PathCommand::Line {
            id: 0,
            position: Position::new(cx, cy - icon / 2.0),
        },
    ];
    children.push(path_node(
        stripe_id,
        shape_style(Some(placeholder_icon().into()), None),
        triangle,
    ));
    children.push(build::rect(
        stripe_id + 1,
        cx - icon * 0.05,
        cy - icon * 0.12,
        icon * 0.1,
        icon * 0.32,
        RectStyle {
            fill: placeholder_background(),
            stroke: None,
            corner_radius: 0.0,
        },
    ));
    children.push(build::rect(
        stripe_id + 2,
        cx - icon * 0.05,
        cy + icon * 0.26,
        icon * 0.1,
        icon * 0.1,
        RectStyle {
            fill: placeholder_background(),
            stroke: None,
            corner_radius: 0.0,
        },
    ));
    let clip = ClipRect {
        x: 0.0,
        y: 0.0,
        w: w as f32,
        h: h as f32,
    };
    group_node(id, shape_box(origin, size), 1.0, Some(clip), children)
}

struct Builder<'a> {
    context: &'a RenderContext,
    resolved: &'a ResolvedScene,
    settings: &'a Settings,
    children: Vec<Vec<usize>>,
}

impl Builder<'_> {
    fn text_node(
        &self,
        id: u64,
        element: &ResolvedElement,
        origin: (f64, f64),
        lines: Arc<[crate::TextChild]>,
    ) -> Node {
        let size = element.local_bounds;
        let text_style = match lines.first() {
            Some(crate::TextChild::Group(group)) => group.text_style.clone(),
            Some(crate::TextChild::Span(span)) => span.text_style.clone(),
            None => unreachable!("empty text is not drawn"),
        };
        Node {
            id,
            kind: NodeKind::Text {
                node_box: shape_box(origin, size),
                keep_aspect: false,
                wrap: None,
                text_align: TextAlign::Left,
                text_style,
                sh_language: None,
                sh_theme: None,
                uncommon: None,
                lines,
            },
        }
    }

    fn node(&self, index: usize) -> Option<Node> {
        let element = &self.resolved.elements[index];
        if !element.alive {
            return None;
        }
        let local = element.local;
        let clip = match element.clip {
            Some(window) if window.is_empty() => return None,
            Some(window) => Some(clip_rect(window)),
            None => None,
        };
        let plain = local.scale_x == 1.0
            && local.scale_y == 1.0
            && local.rotation == 0.0
            && local.opacity == 1.0;
        if element.kind.is_container() {
            return self.content(index, (local.x, local.y));
        }
        if plain && clip.is_none() {
            return self.content(index, (local.x, local.y));
        }
        // Any kind can be scaled, turned and faded, by wrapping it in a group.
        let content = self.content(index, (0.0, 0.0))?;
        let node_box = NodeBox {
            position: Position::new(local.x, local.y),
            size: Size {
                width: element.local_bounds.w + element.local_bounds.x,
                height: element.local_bounds.h + element.local_bounds.y,
            },
            z_level: Inheritable::Own(0.0),
            scale_x: local.scale_x,
            scale_y: local.scale_y,
            rotation: local.rotation,
            pivot_x: local.pivot_x,
            pivot_y: local.pivot_y,
        };
        Some(group_node(
            index as u64 * 100_000 + 99_999,
            node_box,
            local.opacity,
            clip,
            vec![content],
        ))
    }

    /// An element's own drawing, with its origin at `origin` in its parent.
    fn content(&self, index: usize, (origin_x, origin_y): (f64, f64)) -> Option<Node> {
        let element = &self.resolved.elements[index];
        let id = index as u64 * 100_000 + 1;
        let size = element.local_bounds;
        let nested = |builder: &Self| -> Vec<Node> {
            builder.children[index]
                .iter()
                .filter_map(|child| builder.node(*child))
                .collect()
        };
        match &element.kind {
            ResolvedKind::Rect {
                fill,
                stroke,
                corner_radius,
            } => {
                let mut node = build::rect(
                    id,
                    origin_x,
                    origin_y,
                    size.w,
                    size.h,
                    RectStyle {
                        // A rectangle without fill draws only its stroke (feature 012, FR-022).
                        fill: Color::from_rgba8(0, 0, 0, 0),
                        stroke: stroke.as_ref().map(stroke_style),
                        corner_radius: *corner_radius,
                    },
                );
                if let (Some(fill), NodeKind::Rect { style, .. }) = (fill, &mut node.kind) {
                    // A rectangle is drawn in its own box, so the gradient box needs no offset.
                    style.fill_color = paint(fill, (0.0, 0.0));
                }
                Some(node)
            }
            ResolvedKind::Ellipse { fill, stroke } => Some(Node {
                id,
                kind: NodeKind::Ellipse {
                    node_box: shape_box((origin_x, origin_y), size),
                    style: shape_style(
                        fill.as_ref().map(|f| paint(f, (-size.x, -size.y))),
                        stroke.as_ref(),
                    ),
                },
            }),
            ResolvedKind::Path {
                segments,
                closed,
                fill,
                stroke,
                heads,
                ..
            } => {
                let origin = (origin_x, origin_y);
                let mut children = Vec::new();
                if !segments.is_empty() {
                    // A straight two-node path is drawn as a line, as lines always were, so
                    // lines from before feature 012 keep every pixel.
                    let commands = match segments.as_slice() {
                        [s] if !*closed && s.p1 == s.p0 && s.p2 == s.p3 => line_commands(
                            (origin.0 + s.p0.x, origin.1 + s.p0.y),
                            (origin.0 + s.p3.x, origin.1 + s.p3.y),
                        ),
                        _ => cubic_commands(origin, segments, *closed),
                    };
                    children.push(path_node(
                        id,
                        shape_style(fill.as_ref().map(|f| paint(f, origin)), stroke.as_ref()),
                        commands,
                    ));
                }
                if let Some(stroke) = stroke {
                    children.extend(head_nodes(id, origin, heads, stroke));
                }
                match children.len() {
                    0 => None,
                    1 => children.pop(),
                    _ => Some(group_node(
                        id + 50,
                        shape_box((0.0, 0.0), Bounds::default()),
                        1.0,
                        None,
                        children,
                    )),
                }
            }
            ResolvedKind::Text { text } => {
                let prepared = self.context.prepared_text(text, self.settings);
                (!prepared.lines.is_empty()).then(|| {
                    self.text_node(id, element, (origin_x, origin_y), prepared.lines.clone())
                })
            }
            ResolvedKind::Code { code } => {
                let prepared = self.context.prepared_code(code, self.settings);
                (!prepared.lines.is_empty()).then(|| {
                    self.text_node(id, element, (origin_x, origin_y), prepared.lines.clone())
                })
            }
            ResolvedKind::Math { math, failed, .. } => {
                let formula = self.context.formula(&math.source);
                match &*formula {
                    Ok(formula) if !failed => (!formula.drawing.paths.is_empty()).then(|| Node {
                        id,
                        kind: NodeKind::Formula {
                            node_box: shape_box((origin_x, origin_y), size),
                            color: Paint::Solid(color(self.settings.resolve(&math.style.color))),
                            drawing: formula.drawing.clone(),
                            scale: math.style.size.to_f64(),
                        },
                    }),
                    _ => Some(placeholder(id, element, (origin_x, origin_y))),
                }
            }
            ResolvedKind::Image {
                path,
                found,
                stretch,
            } => Some(if *found {
                build::image(id, origin_x, origin_y, size.w, size.h, path, !*stretch)
            } else {
                placeholder(id, element, (origin_x, origin_y))
            }),
            ResolvedKind::Group => {
                let local = element.local;
                let node_box = NodeBox {
                    position: Position::new(local.x, local.y),
                    size: Size {
                        width: size.w + size.x,
                        height: size.h + size.y,
                    },
                    z_level: Inheritable::Own(0.0),
                    scale_x: local.scale_x,
                    scale_y: local.scale_y,
                    rotation: local.rotation,
                    pivot_x: local.pivot_x,
                    pivot_y: local.pivot_y,
                };
                let clip = element.clip.map(clip_rect);
                let box_center = (node_box.size.width * 0.5, node_box.size.height * 0.5);
                let camera = camera_for(element.camera, box_center, size.center());
                Some(zoomed_group_node(
                    id,
                    node_box,
                    local.opacity,
                    clip,
                    nested(self),
                    camera,
                ))
            }
        }
    }
}

/// What is drawn for a resolved scene: the display tree every output renders.
pub fn display_scene(
    context: &RenderContext,
    resolved: &ResolvedScene,
    settings: &Settings,
) -> Scene {
    let mut children = vec![Vec::new(); resolved.elements.len()];
    let mut roots = Vec::new();
    for (index, element) in resolved.elements.iter().enumerate() {
        match element.parent {
            Some(parent) => children[parent].push(index),
            None => roots.push(index),
        }
    }
    let builder = Builder {
        context,
        resolved,
        settings,
        children,
    };
    let nodes: Vec<Node> = roots.iter().filter_map(|r| builder.node(*r)).collect();
    let (width, height) = settings.resolution;
    let mut scene = build::scene(
        f64::from(width),
        f64::from(height),
        color(
            resolved
                .background
                .unwrap_or_else(|| settings.resolve(&settings.background)),
        ),
        nodes,
    );
    // The slide camera (feature 036): the slide is both the box and the content box.
    if resolved.slide_camera.is_some() {
        let center = (scene.width * 0.5, scene.height * 0.5);
        scene.camera = camera_for(resolved.slide_camera, center, center);
    }
    scene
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
    let scene = display_scene(context, resolved, settings);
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

/// Renders several regions of one frame, preparing the scene once for all of them (feature
/// 024, FR-009). `None` is the whole frame.
pub fn render_regions(
    context: &RenderContext,
    resolved: &ResolvedScene,
    settings: &Settings,
    target_width: u32,
    regions: &[Option<Region>],
) -> Vec<Pixmap> {
    let mut pixmaps: Vec<Pixmap> = regions
        .iter()
        .map(|region| {
            let r = region_or_frame(settings, target_width, *region);
            Pixmap::new(r.width.max(1), r.height.max(1)).expect("invalid region size")
        })
        .collect();
    let mut targets: Vec<&mut [u8]> = pixmaps.iter_mut().map(|p| p.data_mut()).collect();
    render_regions_into(
        context,
        resolved,
        settings,
        target_width,
        regions,
        &mut targets,
    );
    pixmaps
}

/// The area `region` stands for: itself, or the whole frame for `None`.
pub fn region_or_frame(settings: &Settings, target_width: u32, region: Option<Region>) -> Region {
    let (width, height) = frame_size(settings, target_width);
    region.unwrap_or(Region {
        x: 0,
        y: 0,
        width,
        height,
    })
}

/// `render_regions` into pixels the caller holds: `targets[i]` is RGBA for `regions[i]`,
/// `width * height * 4` bytes of `region_or_frame`, so a frame is drawn straight into the
/// messages that carry it.
pub fn render_regions_into(
    context: &RenderContext,
    resolved: &ResolvedScene,
    settings: &Settings,
    target_width: u32,
    regions: &[Option<Region>],
    targets: &mut [&mut [u8]],
) {
    assert_eq!(regions.len(), targets.len(), "one target for each region");
    let scene = display_scene(context, resolved, settings);
    let scale = target_width as f32 / settings.resolution.0 as f32;
    let jobs = regions
        .iter()
        .zip(targets.iter_mut())
        .map(|(region, bytes)| {
            let region = region_or_frame(settings, target_width, *region);
            let target = PixmapMut::from_bytes(bytes, region.width.max(1), region.height.max(1))
                .expect("a target of the region's size");
            (region, target)
        });
    // On every core: the regions side by side, and each in bands, when there are enough pixels
    // to be worth it.
    #[cfg(feature = "native")]
    {
        use rayon::prelude::*;
        let mut jobs: Vec<(Region, PixmapMut<'_>)> = jobs.collect();
        let pixels: u32 = jobs
            .iter()
            .map(|(r, _)| r.width.saturating_mul(r.height))
            .fold(0, u32::saturating_add);
        if pixels < crate::render::PARALLEL_PIXELS {
            let renderer = RasterRenderer { context };
            for (region, target) in &mut jobs {
                renderer.render_region_into(&scene, scale, *region, target);
            }
            return;
        }
        jobs.par_iter_mut().for_each(|(region, target)| {
            crate::render::render_region_parallel_into(context, &scene, scale, *region, target)
        });
    }
    #[cfg(not(feature = "native"))]
    {
        let renderer = RasterRenderer { context };
        for (region, mut target) in jobs {
            renderer.render_region_into(&scene, scale, region, &mut target);
        }
    }
}
