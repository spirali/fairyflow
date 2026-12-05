use crate::flatten::{FlatScene, flatten_scene};
use crate::glyph_cache::{PathVerb, VectorPath};
use crate::image_cache::{self, CachedImageKind, RawPixmap};
use crate::path_utils::{
    build_cropped_path_verbs, build_ellipse_verbs, build_rounded_rect_verbs, offset_verbs,
};
use crate::resources::RenderContext;
use crate::text_decorations::{DecorationKind, DecorationRect, decoration_rects};
use crate::text_layout::{build_span_text, collect_spans};
use crate::transform::{
    AffineTransform, gradient_line_endpoints, positional_transform, transform_node_box,
};
use crate::{
    Color, FormulaPaint, ImageLayer, Node, NodeKind, Paint as RcPaint, PathCommand, Position,
    Scene, Size, Style, TextChild, TextSpan,
};
use crate::{NodeBox, highlight};
use resvg::usvg;
use std::sync::Arc;
use tiny_skia::{
    FillRule, FilterQuality, GradientStop, LinearGradient, Mask, Paint, PathBuilder, Pixmap,
    PixmapMut, PixmapPaint, PixmapRef, Point, Rect, Shader, SpreadMode, Stroke, Transform,
};

// ── Color conversion ──────────────────────────────────────────────────────────

fn color_to_skia(c: &Color) -> tiny_skia::Color {
    let (r, g, b, a) = c.to_rgba_f32();
    tiny_skia::Color::from_rgba(r, g, b, a).unwrap_or(tiny_skia::Color::BLACK)
}

// ── RawPixmap → tiny-skia ────────────────────────────────────────────────────

/// The cached pixels as tiny-skia draws from them, without copying them: a frame drawn in
/// bands draws each image once for every band.
fn raw_as_pixmap(raw: &RawPixmap) -> Option<PixmapRef<'_>> {
    PixmapRef::from_bytes(&raw.data, raw.width, raw.height)
}

/// Whether a `width` by `height` picture placed by `transform` can reach a pixel of `target`,
/// which may be one band of a frame.
fn reaches(target: &PixmapMut<'_>, width: f32, height: f32, transform: Transform) -> bool {
    reaches_area(target, (0.0, 0.0), (width, height), transform)
}

/// `reaches` for the area from `(x0, y0)` to `(x1, y1)` in the coordinates `transform` places.
fn reaches_area(
    target: &PixmapMut<'_>,
    (x0, y0): (f32, f32),
    (x1, y1): (f32, f32),
    transform: Transform,
) -> bool {
    let mut corners =
        [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].map(|(x, y)| tiny_skia::Point::from_xy(x, y));
    transform.map_points(&mut corners);
    // A pixel to spare, for the soft edge of a resampled picture.
    let spans = |values: [f32; 4], size: u32| {
        values.iter().any(|v| *v > -1.0) && values.iter().any(|v| *v < size as f32 + 1.0)
    };
    spans(corners.map(|p| p.x), target.width()) && spans(corners.map(|p| p.y), target.height())
}

// ── RasterRenderer ───────────────────────────────────────────────────────────

/// A rectangle of device pixels within a full render.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

pub struct RasterRenderer<'a> {
    pub context: &'a RenderContext,
}

impl RasterRenderer<'_> {
    pub fn render_scene(&self, scene: &Scene, scale: f32) -> Pixmap {
        let width = (scene.width as f32 * scale).round() as u32;
        let height = (scene.height as f32 * scale).round() as u32;
        self.render_region(
            scene,
            scale,
            Region {
                x: 0,
                y: 0,
                width,
                height,
            },
        )
    }

    /// Renders only `region` of the scene at `scale`. The result has the
    /// region's size and matches the same area of a full render.
    pub fn render_region(&self, scene: &Scene, scale: f32, region: Region) -> Pixmap {
        let mut pixmap = Pixmap::new(region.width.max(1), region.height.max(1))
            .expect("invalid scene dimensions");
        self.render_region_into(scene, scale, region, &mut pixmap.as_mut());
        pixmap
    }

    /// `render_region` into pixels the caller holds, which have the region's size: a frame
    /// is drawn straight into the message that carries it.
    pub fn render_region_into(
        &self,
        scene: &Scene,
        scale: f32,
        region: Region,
        pixmap: &mut PixmapMut<'_>,
    ) {
        let (width, height) = (pixmap.width(), pixmap.height());
        pixmap.fill(color_to_skia(&scene.fill_color));
        let box_center = Position::new(scene.width * 0.5, scene.height * 0.5);
        let content_transform =
            skia_from_affine(crate::camera_transform(&scene.camera, box_center).concat(
                affine_from_skia(Transform::from_row(
                    scale,
                    0.0,
                    0.0,
                    scale,
                    -(region.x as f32),
                    -(region.y as f32),
                )),
            ));
        // `z` is global: the whole tree collapses into one ordered draw list,
        // with each item carrying its ancestors' transform, alpha and clip.
        let flat = flatten_scene(scene, affine_from_skia(content_transform));
        let masks = build_clip_masks(&flat, width.max(1), height.max(1));
        for item in &flat.items {
            let mask = match item.clip {
                // A clip window that collapsed to nothing hides its subtree.
                Some(i) => match &masks[i] {
                    Some(m) => Some(m),
                    None => continue,
                },
                None => None,
            };
            self.render_leaf(
                item.node,
                pixmap,
                skia_from_affine(item.transform),
                item.alpha,
                mask,
            );
        }
    }

    fn render_leaf(
        &self,
        node: &Node,
        pixmap: &mut PixmapMut<'_>,
        parent_transform: Transform,
        parent_alpha: f32,
        mask: Option<&Mask>,
    ) {
        match &node.kind {
            // Groups never paint: `flatten_scene` dissolves them into the
            // global draw list before we get here.
            NodeKind::Group { .. } => {}
            NodeKind::Rect {
                node_box,
                style,
                radius,
            } => {
                let transform = transform_nodebox(node_box, parent_transform);
                let w = node_box.size.width as f32;
                let h = node_box.size.height as f32;
                let path = if *radius > 0.0 {
                    verbs_to_skia_path(&build_rounded_rect_verbs(w, h, *radius as f32))
                } else {
                    Rect::from_xywh(0.0, 0.0, w, h).map(PathBuilder::from_rect)
                };
                let Some(path) = path else {
                    return;
                };
                fill_and_stroke(&path, style, pixmap, transform, parent_alpha, mask);
            }
            NodeKind::Ellipse { node_box, style } => {
                let transform = transform_nodebox(node_box, parent_transform);
                let (w, h) = (node_box.size.width as f32, node_box.size.height as f32);
                let Some(oval) = Rect::from_xywh(0.0, 0.0, w, h) else {
                    return;
                };
                // A dashed outline is measured along the curve every output shares, so its
                // dashes land alike. A solid one keeps tiny-skia's conics, which are drawn
                // the same whichever region is rendered (feature 027, research R-08).
                let path = if style.dash.is_empty() {
                    PathBuilder::from_oval(oval)
                } else {
                    verbs_to_skia_path(&build_ellipse_verbs(w, h))
                };
                let Some(path) = path else {
                    return;
                };
                fill_and_stroke(&path, style, pixmap, transform, parent_alpha, mask);
            }
            NodeKind::Path {
                style,
                children,
                z_level: _,
                crop_start,
                crop_end,
                ..
            } => {
                if let Some(path) = build_cropped_path(children, *crop_start, *crop_end) {
                    fill_and_stroke(&path, style, pixmap, parent_transform, parent_alpha, mask);
                }
            }
            NodeKind::Text {
                node_box,
                keep_aspect,
                wrap,
                text_align,
                lines,
                sh_language,
                sh_theme,
                uncommon,
                ..
            } => {
                let box_transform = transform_nodebox(node_box, parent_transform);
                // The lines are fitted into the box. Glyphs, outlines and decorations may reach
                // past it, but not by the box's height, so a text that far from this region (a
                // band of a frame, say) is not laid out or drawn here.
                let (w, h) = (node_box.size.width as f32, node_box.size.height as f32);
                if !reaches_area(pixmap, (-h, -h), (w + h, 2.0 * h), box_transform) {
                    return;
                }
                let laid_out =
                    crate::layout_text(self.context, lines, wrap.map(|w| w as f32), *text_align);
                let (sx, sy, off_x, off_y) = text_fit_scale(
                    node_box.size.width as f32,
                    node_box.size.height as f32,
                    laid_out.width,
                    laid_out.height,
                    *keep_aspect,
                );
                let content_transform = skia_from_affine(positional_transform(
                    Position {
                        x: off_x as f64,
                        y: off_y as f64,
                    },
                    Size {
                        width: sx as f64,
                        height: sy as f64,
                    },
                    0.0,
                    0.0,
                    0.0,
                    affine_from_skia(box_transform),
                ));
                let sh = sh_language.as_ref().map(|lang| {
                    let theme = sh_theme
                        .as_ref()
                        .map(|s| s.as_str())
                        .unwrap_or("InspiredGitHub");
                    (lang.as_str(), theme)
                });
                let reveal = uncommon.as_ref().map(|u| u.reveal as f32).unwrap_or(1.0);
                self.render_text_lines(
                    lines,
                    &laid_out.lines,
                    pixmap,
                    content_transform,
                    parent_alpha,
                    sh,
                    (sx, sy),
                    reveal,
                    mask,
                );
            }
            NodeKind::Formula {
                node_box,
                color,
                drawing,
                scale,
            } => {
                let transform = transform_nodebox(node_box, parent_transform)
                    .pre_scale(*scale as f32, *scale as f32);
                // A band of a frame skips a formula that cannot reach it. Accents may reach
                // past the box, but not by its height.
                let (w, h) = (drawing.width as f32, drawing.height as f32);
                if !reaches_area(pixmap, (-h, -h), (w + h, 2.0 * h), transform) {
                    return;
                }
                let inherited = color.solid_or_first_stop();
                for part in &drawing.paths {
                    let color = match &part.paint {
                        FormulaPaint::Inherit => inherited,
                        FormulaPaint::Fixed(color) => color,
                    };
                    let mut color = color_to_skia(color);
                    color.set_alpha(color.alpha() * parent_alpha);
                    let Some(path) = verbs_to_skia_path(&part.verbs) else {
                        continue;
                    };
                    let paint = Paint {
                        shader: Shader::SolidColor(color),
                        anti_alias: true,
                        ..Default::default()
                    };
                    pixmap.fill_path(&path, &paint, part.fill_rule, transform, mask);
                }
            }
            NodeKind::Image {
                node_box,
                alpha,
                path,
                keep_aspect,
                layers,
                hidden_layers,
                ..
            } => {
                let effective_alpha = parent_alpha * *alpha as f32;
                render_image(
                    self.context,
                    &ImageSpec {
                        path,
                        size: node_box.size,
                        keep_aspect: *keep_aspect,
                        layers,
                        hidden_layers,
                    },
                    pixmap,
                    parent_transform,
                    node_box,
                    effective_alpha,
                    mask,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_text_lines(
        &self,
        lines: &[TextChild],
        cached_lines: &[Arc<crate::glyph_cache::CachedLine>],
        pixmap: &mut PixmapMut<'_>,
        parent_transform: Transform,
        parent_alpha: f32,
        sh: Option<(&str, &str)>,
        fit_scale: (f32, f32),
        reveal: f32,
        mask: Option<&Mask>,
    ) {
        // Typewriter reveal: a hard per-glyph cutoff over the
        // already-laid-out glyphs, in reading order across all lines — never
        // a reflow. At `reveal >= 1.0` every glyph's index is below the
        // cutoff, so this is a no-op for the common (never called `type_on`)
        // case.
        let total_glyphs: usize = cached_lines.iter().map(|l| l.glyphs.len()).sum();
        let reveal_count = (reveal as f64 * total_glyphs as f64).floor() as usize;
        let mut glyph_index = 0usize;

        let raw_local_transform = |span: &TextSpan| span_transform(span, fit_scale);
        let sh_ctx: Option<(Vec<Vec<usize>>, highlight::SyntaxColors)> = sh.map(|(lang, theme)| {
            let mut full_text = String::new();
            let span_starts: Vec<Vec<usize>> = lines
                .iter()
                .enumerate()
                .map(|(i, line)| {
                    if i > 0 {
                        full_text.push('\n');
                    }
                    let mut spans: Vec<&TextSpan> = Vec::new();
                    collect_spans(line, &mut spans);
                    spans
                        .iter()
                        .map(|s| {
                            let start = full_text.len();
                            full_text.push_str(s.text.as_str());
                            start
                        })
                        .collect()
                })
                .collect();

            let resources = self.context;
            let colors = highlight::highlight_text(
                &full_text,
                lang,
                theme,
                &resources.syntax_set,
                &resources.theme_set,
            );
            (span_starts, colors)
        });

        let mut y_cursor = 0.0f32;
        for (line_idx, (line, cached)) in lines.iter().zip(cached_lines.iter()).enumerate() {
            let mut spans: Vec<&TextSpan> = Vec::new();
            collect_spans(line, &mut spans);
            if spans.is_empty() {
                continue;
            }

            let zwnj_ranges: Vec<(std::ops::Range<usize>, usize)> = if sh_ctx.is_some() {
                let (_, r) = build_span_text(&spans);
                r
            } else {
                Vec::new()
            };

            for glyph in &cached.glyphs {
                let should_draw = glyph_index < reveal_count;
                glyph_index += 1;
                if !should_draw {
                    continue;
                }

                let span = spans[glyph.span_idx];
                let alpha = parent_alpha * *span.text_style.alpha.value() as f32;

                let fill_color = if let Some((ref span_starts, ref sh_colors)) = sh_ctx {
                    if span.text_style.fill_color.is_inherited() {
                        let zwnj_start = zwnj_ranges
                            .get(glyph.span_idx)
                            .map(|(r, _)| r.start)
                            .unwrap_or(0);
                        let offset_in_span = (glyph.cluster as usize)
                            .saturating_sub(zwnj_start)
                            .min(span.text.len());
                        let span_start_in_full = span_starts[line_idx]
                            .get(glyph.span_idx)
                            .copied()
                            .unwrap_or(0);
                        let byte_in_full = span_start_in_full + offset_in_span;

                        // Gradients aren't supported on text fill — degrade to the
                        // first stop as a solid color (`Paint::solid_or_first_stop`).
                        let fallback = span.text_style.fill_color.value().solid_or_first_stop();
                        sh_colors
                            .color_at(byte_in_full)
                            .map(|c| color_to_skia(&c))
                            .or_else(|| {
                                if !fallback.is_transparent() {
                                    Some(color_to_skia(fallback))
                                } else {
                                    None
                                }
                            })
                    } else {
                        let c = span.text_style.fill_color.value().solid_or_first_stop();
                        if !c.is_transparent() {
                            Some(color_to_skia(c))
                        } else {
                            None
                        }
                    }
                } else {
                    let c = span.text_style.fill_color.value().solid_or_first_stop();
                    if !c.is_transparent() {
                        Some(color_to_skia(c))
                    } else {
                        None
                    }
                };

                let local = raw_local_transform(span)
                    .concat(AffineTransform::from_translate(0.0, y_cursor));
                let Some(path) = vector_path_to_skia(&glyph.path, &local) else {
                    continue;
                };

                if let Some(mut color) = fill_color {
                    let b = path.bounds();
                    if b.width() > (1.0 / 4096.0) && b.height() > (1.0 / 4096.0) {
                        color.set_alpha(color.alpha() * alpha);
                        let mut paint = Paint::default();
                        paint.set_color(color);
                        paint.anti_alias = true;
                        pixmap.fill_path(&path, &paint, FillRule::Winding, parent_transform, mask);
                    }
                }
                if !span.text_style.stroke_color.value().is_transparent() {
                    let sc = span.text_style.stroke_color.value();
                    let mut color = color_to_skia(sc);
                    color.set_alpha(color.alpha() * alpha);
                    let mut paint = Paint::default();
                    paint.set_color(color);
                    paint.anti_alias = true;
                    let stroke = Stroke {
                        width: *span.text_style.stroke_width.value() as f32,
                        ..Default::default()
                    };
                    pixmap.stroke_path(&path, &paint, &stroke, parent_transform, mask);
                }
            }

            let local = |span: &TextSpan| -> AffineTransform {
                raw_local_transform(span).concat(AffineTransform::from_translate(0.0, y_cursor))
            };
            for kind in [DecorationKind::Underline, DecorationKind::Strike] {
                for rect in decoration_rects(cached, &spans, kind) {
                    let span = spans[rect.span_idx];
                    let alpha = parent_alpha * *span.text_style.alpha.value() as f32;
                    draw_decoration_rect(
                        &rect,
                        &local(span),
                        alpha,
                        pixmap,
                        parent_transform,
                        mask,
                    );
                }
            }

            y_cursor += cached.height;
        }
    }
}

/// Paint one underline/strike rect — reuses the exact same row-local ->
/// screen transform pipeline glyph painting already goes through
/// (`vector_path_to_skia`/`local`), so a decoration correctly follows the
/// same per-run rotate/scale/pivot/position override and `y_cursor` row
/// stacking a glyph would. `rect`'s x/y/width/thickness are already in that
/// same raw, row-local coordinate space (see `DecorationRect`'s own docs).
fn draw_decoration_rect(
    rect: &DecorationRect,
    local: &AffineTransform,
    alpha: f32,
    pixmap: &mut PixmapMut<'_>,
    parent_transform: Transform,
    mask: Option<&Mask>,
) {
    let verbs = offset_verbs(
        &build_rounded_rect_verbs(rect.width, rect.thickness, 0.0),
        rect.x,
        rect.y,
    );
    let vp = VectorPath { verbs };
    let Some(path) = vector_path_to_skia(&vp, local) else {
        return;
    };
    let mut color = color_to_skia(&rect.color);
    color.set_alpha(color.alpha() * alpha);
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    pixmap.fill_path(&path, &paint, FillRule::Winding, parent_transform, mask);
}

/// Rasterize every clip frame into a full-canvas `Mask`, each intersected with
/// its parent's. `None` means the window collapsed to nothing and every item
/// under that frame must be skipped — the same result the old
/// render-to-offscreen-then-discard path produced. Frames are ordered
/// parents-first, so a parent's mask is always already built.
fn build_clip_masks(flat: &FlatScene<'_>, width: u32, height: u32) -> Vec<Option<Mask>> {
    let mut masks: Vec<Option<Mask>> = Vec::with_capacity(flat.clips.len());
    for frame in &flat.clips {
        let parent_mask = match frame.parent {
            Some(i) => match &masks[i] {
                Some(m) => Some(m.clone()),
                // Nothing survives an already-empty parent window.
                None => {
                    masks.push(None);
                    continue;
                }
            },
            None => None,
        };

        let (x, y, w, h) = frame.rect;
        // Pre-transform to screen space so `fill_path` runs with identity —
        // avoids tiny-skia's degenerate-path warning when the transform
        // squashes one axis to nearly zero.
        let screen_clip = Rect::from_xywh(x, y, w, h)
            .and_then(|r| PathBuilder::from_rect(r).transform(skia_from_affine(frame.transform)));
        let empty = screen_clip.as_ref().is_none_or(|p| {
            let b = p.bounds();
            // SCALAR_NEARLY_ZERO = 1/4096; mirror tiny-skia's own check.
            b.width() <= (1.0 / 4096.0) || b.height() <= (1.0 / 4096.0)
        });
        if empty {
            masks.push(None);
            continue;
        }
        let screen_clip = screen_clip.expect("checked above");

        masks.push(match parent_mask {
            Some(mut m) => {
                m.intersect_path(&screen_clip, FillRule::Winding, true, Transform::identity());
                Some(m)
            }
            None => Mask::new(width, height).map(|mut m| {
                m.fill_path(&screen_clip, FillRule::Winding, true, Transform::identity());
                m
            }),
        });
    }
    masks
}

// ── Public free functions ─────────────────────────────────────────────────────

pub fn render_scene(context: &RenderContext, scene: &Scene, scale: f32) -> Pixmap {
    RasterRenderer { context }.render_scene(scene, scale)
}

/// Render `scene` fitted into `target_w × target_h`, preserving aspect ratio.
pub fn render_scene_fitted(
    context: &RenderContext,
    scene: &Scene,
    target_w: u32,
    target_h: u32,
) -> Pixmap {
    let scale = (target_w as f32 / scene.width as f32).min(target_h as f32 / scene.height as f32);
    let rendered = render_scene(context, scene, scale);
    let rw = rendered.width();
    let rh = rendered.height();
    if rw == target_w && rh == target_h {
        return rendered;
    }
    let mut canvas = Pixmap::new(target_w, target_h).expect("invalid target resolution");
    canvas.fill(tiny_skia::Color::BLACK);
    let x = (target_w - rw) / 2;
    let y = (target_h - rh) / 2;
    if scene.fill_color.to_rgba_f32().3 >= 1.0 {
        // An opaque slide hides what is under it, and copying it is much faster than blending.
        copy_pixels(&mut canvas, &rendered, x, y);
    } else {
        canvas.draw_pixmap(
            x as i32,
            y as i32,
            rendered.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    canvas
}

/// Replaces the pixels of `canvas` with those of `image`, placed at `(x, y)`, row by row. What
/// reaches past the canvas is left out.
pub fn copy_pixels(canvas: &mut Pixmap, image: &Pixmap, x: u32, y: u32) {
    let width = image.width().min(canvas.width().saturating_sub(x)) as usize * 4;
    let rows = image.height().min(canvas.height().saturating_sub(y)) as usize;
    let (from, to) = (image.width() as usize * 4, canvas.width() as usize * 4);
    let start = y as usize * to + x as usize * 4;
    for row in 0..rows {
        canvas.data_mut()[start + row * to..][..width]
            .copy_from_slice(&image.data()[row * from..][..width]);
    }
}

/// The least height of a band, below which splitting costs more than it saves.
#[cfg(feature = "native")]
const MIN_BAND: u32 = 32;

/// The fewest pixels worth splitting over the thread pool: below this, preparing the scene for
/// each band and waking the pool costs more than the bands save, as a small dirty region of a
/// drag shows.
#[cfg(feature = "native")]
pub const PARALLEL_PIXELS: u32 = 256 * 1024;

/// `RasterRenderer::render_region_into` on every core: the region is drawn in horizontal bands
/// on a thread pool, each straight into its rows of `target`. Each band is the same area of a
/// full render, so the result is too. A region under `PARALLEL_PIXELS` is drawn on this thread.
#[cfg(feature = "native")]
pub fn render_region_parallel_into(
    context: &RenderContext,
    scene: &Scene,
    scale: f32,
    region: Region,
    target: &mut PixmapMut<'_>,
) {
    use rayon::prelude::*;
    let renderer = RasterRenderer { context };
    let bands = (rayon::current_num_threads() as u32 * 3).max(1);
    let height = target.height();
    let width = target.width();
    let band = height.div_ceil(bands).max(MIN_BAND);
    if band >= height || width.saturating_mul(height) < PARALLEL_PIXELS {
        renderer.render_region_into(scene, scale, region, target);
        return;
    }
    let row = width as usize * 4;
    target
        .data_mut()
        .par_chunks_mut(band as usize * row)
        .enumerate()
        .for_each(|(index, rows)| {
            let rows_high = (rows.len() / row) as u32;
            let part = Region {
                x: region.x,
                y: region.y + index as u32 * band,
                width: region.width,
                height: rows_high,
            };
            let mut target =
                PixmapMut::from_bytes(rows, width, rows_high).expect("a band of the region");
            renderer.render_region_into(scene, scale, part, &mut target);
        });
}

/// `render_scene_fitted` on every core: the slide is drawn in horizontal bands on a thread
/// pool, and `background` fills the area around it.
#[cfg(feature = "native")]
pub fn render_scene_fitted_parallel(
    context: &RenderContext,
    scene: &Scene,
    target_w: u32,
    target_h: u32,
    background: &Color,
) -> Pixmap {
    use rayon::prelude::*;
    let scale = (target_w as f32 / scene.width as f32).min(target_h as f32 / scene.height as f32);
    let width = ((scene.width as f32 * scale).round() as u32).clamp(1, target_w.max(1));
    let height = ((scene.height as f32 * scale).round() as u32).clamp(1, target_h.max(1));
    let mut canvas = Pixmap::new(target_w.max(1), target_h.max(1)).expect("invalid target size");
    canvas.fill(color_to_skia(background));
    let x = (target_w.max(1) - width) / 2;
    let y = (target_h.max(1) - height) / 2;
    // A few bands for each thread, so one busy part of the slide does not hold up the frame.
    let bands = (rayon::current_num_threads() as u32 * 3).max(1);
    let band = height.div_ceil(bands).max(MIN_BAND);
    let row = canvas.width() as usize * 4;
    let canvas_width = canvas.width();
    let slide_rows = &mut canvas.data_mut()[y as usize * row..(y + height) as usize * row];
    slide_rows
        .par_chunks_mut(band as usize * row)
        .enumerate()
        .for_each(|(index, rows)| {
            let region = Region {
                x: 0,
                y: index as u32 * band,
                width,
                height: (rows.len() / row) as u32,
            };
            let rendered = RasterRenderer { context }.render_region(scene, scale, region);
            let mut target = tiny_skia::PixmapMut::from_bytes(rows, canvas_width, region.height)
                .expect("a band of the canvas");
            target.draw_pixmap(
                x as i32,
                0,
                rendered.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        });
    canvas
}

/// `transform_node_box` between tiny-skia transforms.
fn transform_nodebox(node_box: &NodeBox, parent: Transform) -> Transform {
    skia_from_affine(transform_node_box(node_box, affine_from_skia(parent)))
}

fn affine_from_skia(t: Transform) -> AffineTransform {
    AffineTransform {
        a: t.sx,
        b: t.ky,
        c: t.kx,
        d: t.sy,
        e: t.tx,
        f: t.ty,
    }
}

fn skia_from_affine(t: AffineTransform) -> Transform {
    Transform::from_row(t.a, t.b, t.c, t.d, t.e, t.f)
}

/// An image layer override's `position` is a translate-only nudge on top of
/// wherever its content already sits in the source SVG/ORA composite — unlike
/// Rect/Group/Image, a layer's content is not anchored at its own local
/// (0, 0), so rotation/scale/pivot (which assume that) are not applied here;
/// doing so can swing content arbitrarily far from view. Deferred until layer
/// content has a real local bounding box to rotate/scale/pivot around (same
/// category of gap as Path's lack of a box).
fn image_layer_translate(override_: Option<&ImageLayer>, node_transform: Transform) -> Transform {
    let Some(ov) = override_ else {
        return node_transform;
    };
    node_transform.post_translate(ov.node_box.position.x as f32, ov.node_box.position.y as f32)
}

fn fill_and_stroke(
    path: &tiny_skia::Path,
    style: &Style,
    pixmap: &mut PixmapMut<'_>,
    transform: Transform,
    parent_alpha: f32,
    mask: Option<&Mask>,
) {
    let alpha = parent_alpha * style.alpha as f32;
    if !style.fill_color.is_transparent() {
        let b = path.bounds();
        if b.width() > (1.0 / 4096.0) && b.height() > (1.0 / 4096.0) {
            let shader = match &style.fill_color {
                RcPaint::Solid(c) => {
                    let mut color = color_to_skia(c);
                    color.set_alpha(color.alpha() * alpha);
                    Shader::SolidColor(color)
                }
                RcPaint::LinearGradient {
                    stops,
                    angle,
                    bounds,
                } => {
                    let (start, end) = gradient_line_endpoints(*angle, *bounds);
                    let grad_stops: Vec<GradientStop> = stops
                        .iter()
                        .map(|(offset, c)| {
                            let mut sc = color_to_skia(c);
                            sc.set_alpha(sc.alpha() * alpha);
                            GradientStop::new(*offset as f32, sc)
                        })
                        .collect();
                    LinearGradient::new(
                        Point::from_xy(start.0, start.1),
                        Point::from_xy(end.0, end.1),
                        grad_stops,
                        SpreadMode::Pad,
                        Transform::identity(),
                    )
                    .unwrap_or(Shader::SolidColor(tiny_skia::Color::TRANSPARENT))
                }
            };
            let paint = Paint {
                shader,
                anti_alias: true,
                ..Default::default()
            };
            pixmap.fill_path(path, &paint, FillRule::Winding, transform, mask);
        }
    }
    if !style.stroke_color.is_transparent() {
        let mut color = color_to_skia(&style.stroke_color);
        color.set_alpha(color.alpha() * alpha);
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        let stroke = Stroke {
            width: style.stroke_width as f32,
            line_cap: match style.line_cap {
                fairyflow_core::LineCap::Flat => tiny_skia::LineCap::Butt,
                fairyflow_core::LineCap::Round => tiny_skia::LineCap::Round,
                fairyflow_core::LineCap::Square => tiny_skia::LineCap::Square,
            },
            dash: (!style.dash.is_empty())
                .then(|| {
                    let lengths = style.dash.iter().map(|d| *d as f32).collect();
                    tiny_skia::StrokeDash::new(lengths, style.dash_offset as f32)
                })
                .flatten(),
            ..Default::default()
        };
        pixmap.stroke_path(path, &paint, &stroke, transform, mask);
    }
}

/// Convert a `VectorPath` to a tiny-skia `Path`, mapping every point through
/// `local` — carries the per-line stacking cursor (a pure translation) and,
/// for an overridden run, its raw-space position/rotate/scale/pivot delta.
/// Applying an affine map to a Bezier curve's control points is equivalent to
/// applying it to the curve itself, so transforming each verb's raw
/// coordinates directly (rather than the assembled path) is exact, not an
/// approximation.
fn vector_path_to_skia(vp: &VectorPath, local: &AffineTransform) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    for verb in &vp.verbs {
        match verb {
            PathVerb::MoveTo(x, y) => {
                let (x, y) = local.apply(*x, *y);
                pb.move_to(x, y)
            }
            PathVerb::LineTo(x, y) => {
                let (x, y) = local.apply(*x, *y);
                pb.line_to(x, y)
            }
            PathVerb::QuadTo(cx, cy, x, y) => {
                let (cx, cy) = local.apply(*cx, *cy);
                let (x, y) = local.apply(*x, *y);
                pb.quad_to(cx, cy, x, y)
            }
            PathVerb::CubicTo(cx0, cy0, cx1, cy1, x, y) => {
                let (cx0, cy0) = local.apply(*cx0, *cy0);
                let (cx1, cy1) = local.apply(*cx1, *cy1);
                let (x, y) = local.apply(*x, *y);
                pb.cubic_to(cx0, cy0, cx1, cy1, x, y)
            }
            PathVerb::Close => pb.close(),
        }
    }
    pb.finish()
}

// ── Path building ─────────────────────────────────────────────────────────────

fn verbs_to_skia_path(verbs: &[PathVerb]) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    for v in verbs {
        match v {
            PathVerb::MoveTo(x, y) => pb.move_to(*x, *y),
            PathVerb::LineTo(x, y) => pb.line_to(*x, *y),
            PathVerb::QuadTo(cx, cy, x, y) => pb.quad_to(*cx, *cy, *x, *y),
            PathVerb::CubicTo(c0x, c0y, c1x, c1y, x, y) => {
                pb.cubic_to(*c0x, *c0y, *c1x, *c1y, *x, *y)
            }
            PathVerb::Close => pb.close(),
        }
    }
    pb.finish()
}

fn build_cropped_path(
    commands: &[PathCommand],
    crop_start: f64,
    crop_end: f64,
) -> Option<tiny_skia::Path> {
    verbs_to_skia_path(&build_cropped_path_verbs(commands, crop_start, crop_end))
}

/// `(sx, sy, offset_x, offset_y)` to scale + center a `Text` node's laid-out
/// lines (natural extent `nat_w × nat_h`) to fit an explicit `size(w=, h=)`
/// box `dest_w × dest_h` — same fit math as `ImagePlacement` below, kept as a
/// separate small function since `Image`'s placement also folds in
/// destination-pixmap sizing that `Text` doesn't need. Degenerate (empty)
/// text keeps scale 1, matching the untouched-default case.
pub fn text_fit_scale(
    dest_w: f32,
    dest_h: f32,
    nat_w: f32,
    nat_h: f32,
    keep_aspect: bool,
) -> (f32, f32, f32, f32) {
    if nat_w <= 0.0 || nat_h <= 0.0 {
        return (1.0, 1.0, 0.0, 0.0);
    }
    if keep_aspect {
        let s = (dest_w / nat_w).min(dest_h / nat_h);
        (s, s, (dest_w - nat_w * s) / 2.0, (dest_h - nat_h * s) / 2.0)
    } else {
        (dest_w / nat_w, dest_h / nat_h, 0.0, 0.0)
    }
}

// ── Image rendering ───────────────────────────────────────────────────────────

pub(crate) struct ImageSpec<'a> {
    pub(crate) path: &'a str,
    pub(crate) size: Size,
    pub(crate) keep_aspect: bool,
    pub(crate) layers: &'a [ImageLayer],
    pub(crate) hidden_layers: &'a [Arc<String>],
}

/// How a source image is scaled and offset within its destination rect.
#[derive(Debug, Clone, Copy)]
pub struct ImagePlacement {
    pub sx: f32,
    pub sy: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub dest_w: f32,
    pub dest_h: f32,
}

impl ImagePlacement {
    /// An image of `natural` size in a box of `dest` size: filling it, or with `keep_aspect`
    /// as large as fits, centered.
    pub fn new(dest: (f32, f32), natural: (f32, f32), keep_aspect: bool) -> ImagePlacement {
        let (dest_w, dest_h) = dest;
        let (mut sx, mut sy) = (dest_w / natural.0, dest_h / natural.1);
        let (mut offset_x, mut offset_y) = (0.0, 0.0);
        if keep_aspect {
            let s = sx.min(sy);
            (sx, sy) = (s, s);
            offset_x = (dest_w - natural.0 * s) / 2.0;
            offset_y = (dest_h - natural.1 * s) / 2.0;
        }
        ImagePlacement {
            sx,
            sy,
            offset_x,
            offset_y,
            dest_w,
            dest_h,
        }
    }
}

/// The transform of one span within its line, for a text block drawn at the scale `fit`.
///
/// A placed run's `override_offset` is a distance in the block's final (fit-scaled) space,
/// while glyph outlines are in the space before it, so the offset is divided by the scale
/// (guarding a degenerate one as `text_fit_scale` does). `override_transform` is already in
/// glyph space, and composes after the offset's conversion.
pub fn span_transform(span: &TextSpan, (fit_sx, fit_sy): (f32, f32)) -> AffineTransform {
    let unscaled = |distance: f32, scale: f32| {
        if scale.abs() > 1e-6 {
            distance / scale
        } else {
            0.0
        }
    };
    let (dx, dy) = span.override_offset.map_or((0.0, 0.0), |(dx, dy)| {
        (unscaled(dx, fit_sx), unscaled(dy, fit_sy))
    });
    span.override_transform
        .unwrap_or_else(AffineTransform::identity)
        .concat(AffineTransform::from_translate(dx, dy))
}

fn render_raster_pixmap(
    src: &RawPixmap,
    placement: &ImagePlacement,
    node_transform: Transform,
    pixmap: &mut PixmapMut<'_>,
    effective_alpha: f32,
    mask: Option<&Mask>,
) {
    let Some(src_pixmap) = raw_as_pixmap(src) else {
        return;
    };
    let transform = Transform::from_scale(placement.sx, placement.sy)
        .post_translate(placement.offset_x, placement.offset_y)
        .post_concat(node_transform);
    if !reaches(pixmap, src.width as f32, src.height as f32, transform) {
        return;
    }
    let paint = PixmapPaint {
        quality: FilterQuality::Bilinear,
        opacity: effective_alpha.clamp(0.0, 1.0),
        ..Default::default()
    };
    pixmap.draw_pixmap(0, 0, src_pixmap, &paint, transform, mask);
}

fn render_svg_tree(
    tree: &usvg::Tree,
    placement: &ImagePlacement,
    node_transform: Transform,
    pixmap: &mut PixmapMut<'_>,
    effective_alpha: f32,
    mask: Option<&Mask>,
) {
    // `resvg::render` takes no mask, so a clipped SVG has to go through the
    // offscreen-then-composite path even at full opacity.
    if (effective_alpha - 1.0).abs() < 1e-6 && mask.is_none() {
        let svg_transform = Transform::from_scale(placement.sx, placement.sy)
            .post_translate(placement.offset_x, placement.offset_y)
            .post_concat(node_transform);
        resvg::render(tree, svg_transform, pixmap);
    } else {
        let w_u32 = placement.dest_w.ceil() as u32;
        let h_u32 = placement.dest_h.ceil() as u32;
        // What is composited ends at the box, so outside it there is nothing to draw.
        if !reaches(pixmap, w_u32 as f32, h_u32 as f32, node_transform) {
            return;
        }
        let Some(mut img_pixmap) = Pixmap::new(w_u32.max(1), h_u32.max(1)) else {
            return;
        };
        let svg_transform = Transform::from_scale(placement.sx, placement.sy)
            .post_translate(placement.offset_x, placement.offset_y);
        resvg::render(tree, svg_transform, &mut img_pixmap.as_mut());
        let paint = PixmapPaint {
            opacity: effective_alpha.clamp(0.0, 1.0),
            ..Default::default()
        };
        pixmap.draw_pixmap(0, 0, img_pixmap.as_ref(), &paint, node_transform, mask);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_image(
    context: &RenderContext,
    spec: &ImageSpec<'_>,
    pixmap: &mut PixmapMut<'_>,
    parent_transform: Transform,
    node_box: &NodeBox,
    effective_alpha: f32,
    mask: Option<&Mask>,
) {
    let Some(cached) = image_cache::load_image(context, spec.path) else {
        return;
    };
    let dest_w = spec.size.width as f32;
    let dest_h = spec.size.height as f32;
    if dest_w <= 0.0 || dest_h <= 0.0 || cached.width <= 0.0 || cached.height <= 0.0 {
        return;
    }
    // A fully transparent image paints nothing, whatever its layers say.
    if effective_alpha <= 0.0 {
        return;
    }

    let placement = ImagePlacement::new(
        (dest_w, dest_h),
        (cached.width, cached.height),
        spec.keep_aspect,
    );

    let node_transform = transform_nodebox(node_box, parent_transform);

    match &cached.kind {
        CachedImageKind::Svg { tree, .. } => {
            if spec.layers.is_empty() && spec.hidden_layers.is_empty() {
                render_svg_tree(
                    tree,
                    &placement,
                    node_transform,
                    pixmap,
                    effective_alpha,
                    mask,
                );
            } else {
                let all_labels = cached.image_layers.as_ref();
                if all_labels.is_none_or(|labels| labels.is_empty()) {
                    render_svg_tree(
                        tree,
                        &placement,
                        node_transform,
                        pixmap,
                        effective_alpha,
                        mask,
                    );
                } else {
                    for label in all_labels.unwrap().iter() {
                        if spec.hidden_layers.iter().any(|h| **h == *label) {
                            continue;
                        }
                        let override_ = spec
                            .layers
                            .iter()
                            .find(|l| l.layer_name.as_str() == label.as_str());
                        let layer_alpha = override_
                            .map(|ov| effective_alpha * ov.alpha as f32)
                            .unwrap_or(effective_alpha);
                        if layer_alpha <= 0.0 {
                            continue;
                        }
                        let Some(layer_cached) =
                            image_cache::load_svg_layer(context, spec.path, label)
                        else {
                            continue;
                        };
                        let layer_tree = match &layer_cached.kind {
                            CachedImageKind::Svg { tree, .. } => tree,
                            _ => continue,
                        };
                        let layer_transform = image_layer_translate(override_, node_transform);
                        render_svg_tree(
                            layer_tree,
                            &placement,
                            layer_transform,
                            pixmap,
                            layer_alpha,
                            mask,
                        );
                    }
                }
            }
        }
        CachedImageKind::Raster { pixmap: src } => {
            render_raster_pixmap(
                src,
                &placement,
                node_transform,
                pixmap,
                effective_alpha,
                mask,
            );
        }
        CachedImageKind::Ora { layers: ora_layers } => {
            let all_labels = &cached.image_layers;
            if spec.layers.is_empty() && spec.hidden_layers.is_empty() {
                for layer_data in ora_layers.iter() {
                    let layer_placement = ImagePlacement {
                        offset_x: placement.offset_x + layer_data.x as f32 * placement.sx,
                        offset_y: placement.offset_y + layer_data.y as f32 * placement.sy,
                        ..placement
                    };
                    render_raster_pixmap(
                        &layer_data.pixmap,
                        &layer_placement,
                        node_transform,
                        pixmap,
                        effective_alpha,
                        mask,
                    );
                }
            } else if let Some(all_labels) = all_labels {
                for label in all_labels.iter() {
                    if spec.hidden_layers.iter().any(|h| **h == *label) {
                        continue;
                    }
                    let Some(layer_data) = ora_layers.iter().find(|l| l.name == label.as_str())
                    else {
                        continue;
                    };
                    let override_ = spec
                        .layers
                        .iter()
                        .find(|l| l.layer_name.as_str() == label.as_str());
                    let layer_alpha = override_
                        .map(|ov| effective_alpha * ov.alpha as f32)
                        .unwrap_or(effective_alpha);
                    if layer_alpha <= 0.0 {
                        continue;
                    }
                    let layer_placement = ImagePlacement {
                        offset_x: placement.offset_x + layer_data.x as f32 * placement.sx,
                        offset_y: placement.offset_y + layer_data.y as f32 * placement.sy,
                        ..placement
                    };
                    let layer_transform = image_layer_translate(override_, node_transform);
                    render_raster_pixmap(
                        &layer_data.pixmap,
                        &layer_placement,
                        layer_transform,
                        pixmap,
                        layer_alpha,
                        mask,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Camera, Inheritable, NodeBox, TextAlign, TextNodeUncommon, TextStyle};

    fn count_non_background_pixels(pixmap: &Pixmap) -> usize {
        pixmap
            .pixels()
            .iter()
            .filter(|p| !(p.red() == 255 && p.green() == 255 && p.blue() == 255))
            .count()
    }

    fn text_style_for_test() -> TextStyle {
        TextStyle {
            fill_color: Inheritable::Own(RcPaint::Solid(Color::from_rgba8(0, 0, 0, 255))),
            stroke_color: Inheritable::Own(Color::from_rgba8(0, 0, 0, 0)),
            stroke_width: Inheritable::Own(0.0),
            alpha: Inheritable::Own(1.0),
            font_family: Inheritable::Own(Arc::new("sans-serif".to_string())),
            font_size: Inheritable::Own(24.0),
            font_weight: Inheritable::Own(400.0),
            italic: Inheritable::Own(false),
            underline: Inheritable::Own(0.0),
            strike: Inheritable::Own(0.0),
        }
    }

    fn text_scene(reveal: f64) -> Scene {
        let uncommon = TextNodeUncommon {
            reveal,
            underline_color: None,
            underline_width: None,
            underline_offset: None,
            strike_color: None,
            strike_width: None,
            strike_offset: None,
        }
        .into_optional_box();
        let node_box = NodeBox {
            position: Position { x: 0.0, y: 0.0 },
            size: Size {
                width: 200.0,
                height: 40.0,
            },
            z_level: Inheritable::Own(0.0),
            scale_x: 1.0,
            scale_y: 1.0,
            rotation: 0.0,
            pivot_x: 0.0,
            pivot_y: 0.0,
        };
        Scene {
            width: 200.0,
            height: 40.0,
            fill_color: Color::from_rgba8(255, 255, 255, 255),
            camera: Camera {
                camera_zoom: 1.0,
                camera_x: 100.0,
                camera_y: 20.0,
            },
            children: vec![Node {
                id: 0,
                kind: NodeKind::Text {
                    node_box,
                    keep_aspect: false,
                    wrap: None,
                    text_align: TextAlign::Left,
                    text_style: text_style_for_test(),
                    sh_language: None,
                    sh_theme: None,
                    uncommon,
                    lines: Arc::new([TextChild::Span(TextSpan {
                        id: 1,
                        text: Arc::new("Hello fairyflow".to_string()),
                        text_style: text_style_for_test(),
                        underline_color: None,
                        underline_width: None,
                        underline_offset: None,
                        strike_color: None,
                        strike_width: None,
                        strike_offset: None,
                        override_offset: None,
                        override_transform: None,
                    })]),
                },
            }],
        }
    }

    #[test]
    fn type_on_reveal_zero_draws_nothing() {
        let pixmap = render_scene(
            crate::text_layout::tests::test_context(),
            &text_scene(0.0),
            1.0,
        );
        assert_eq!(count_non_background_pixels(&pixmap), 0);
    }

    #[test]
    fn type_on_reveal_one_draws_the_full_text() {
        let pixmap = render_scene(
            crate::text_layout::tests::test_context(),
            &text_scene(1.0),
            1.0,
        );
        assert!(count_non_background_pixels(&pixmap) > 0);
    }

    #[test]
    fn type_on_partial_reveal_draws_strictly_fewer_pixels_than_full() {
        let half = count_non_background_pixels(&render_scene(
            crate::text_layout::tests::test_context(),
            &text_scene(0.5),
            1.0,
        ));
        let full = count_non_background_pixels(&render_scene(
            crate::text_layout::tests::test_context(),
            &text_scene(1.0),
            1.0,
        ));
        assert!(half > 0, "expected some glyphs visible at reveal=0.5");
        assert!(
            half < full,
            "expected reveal=0.5 ({half} px) to draw fewer pixels than reveal=1.0 ({full} px)"
        );
    }

    #[test]
    fn gradient_fill_produces_different_colors_across_the_axis() {
        let node_box = NodeBox {
            position: Position { x: 0.0, y: 0.0 },
            size: Size {
                width: 100.0,
                height: 40.0,
            },
            z_level: Inheritable::Own(0.0),
            scale_x: 1.0,
            scale_y: 1.0,
            rotation: 0.0,
            pivot_x: 0.0,
            pivot_y: 0.0,
        };
        let style = Style {
            fill_color: RcPaint::LinearGradient {
                stops: vec![
                    (0.0, crate::Color::from_rgba8(255, 0, 0, 255)),
                    (1.0, crate::Color::from_rgba8(0, 0, 255, 255)),
                ],
                angle: 90.0, // left-to-right, per gradient_line_endpoints' convention
                bounds: (0.0, 0.0, 100.0, 40.0),
            },
            stroke_color: crate::Color::from_rgba8(0, 0, 0, 0),
            stroke_width: 0.0,
            alpha: 1.0,
            dash: Arc::from([]),
            dash_offset: 0.0,
            line_cap: fairyflow_core::LineCap::Flat,
        };
        let scene = Scene {
            width: 100.0,
            height: 40.0,
            fill_color: crate::Color::from_rgba8(255, 255, 255, 255),
            camera: Camera {
                camera_zoom: 1.0,
                camera_x: 50.0,
                camera_y: 20.0,
            },
            children: vec![Node {
                id: 0,
                kind: NodeKind::Rect {
                    node_box,
                    style,
                    radius: 0.0,
                },
            }],
        };
        let pixmap = render_scene(crate::text_layout::tests::test_context(), &scene, 1.0);
        let left = pixmap.pixel(2, 20).unwrap();
        let right = pixmap.pixel(97, 20).unwrap();
        assert!(
            left.red() > right.red() && right.blue() > left.blue(),
            "expected left (red stop) to right (blue stop) to actually vary: \
             left={left:?} right={right:?}"
        );
    }
}
