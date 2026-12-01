//! The PDF output (feature 014, R-11): the same flattened raster scene the player and the
//! editor draw, written with krilla instead of tiny-skia. Only this last stage differs, and
//! behavior special to PDF belongs here and nowhere else (constitution III).
//!
//! Shapes and formulas stay paths, SVG images stay vector graphics, and text is real glyphs
//! with the text they stand for, so it can be selected and searched.

mod formula;
mod image;
mod shapes;
mod text;

use fairyflow_raster::{
    AffineTransform, NodeKind, Position, RenderContext, Scene, camera_transform, flatten_scene,
};
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Transform};
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::FillRule;
use krilla::surface::Surface;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PdfError {
    #[error("the page size {0} x {1} cannot be written")]
    PageSize(f32, f32),
    #[error("the PDF could not be written: {0}")]
    Write(String),
}

/// A color and its opacity as krilla takes them.
fn paint(color: &fairyflow_raster::Color, alpha: f32) -> (rgb::Color, NormalizedF32) {
    let (r, g, b, a) = color.to_rgba_f32();
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    (
        rgb::Color::new(byte(r), byte(g), byte(b)),
        opacity(a * alpha),
    )
}

fn opacity(value: f32) -> NormalizedF32 {
    NormalizedF32::new(value.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ZERO)
}

fn transform(t: AffineTransform) -> Transform {
    Transform::from_row(t.a, t.b, t.c, t.d, t.e, t.f)
}

/// Whether the transform leaves anything to see: one that squashes everything flat does not.
fn visible(t: AffineTransform) -> bool {
    let area = t.a * t.d - t.b * t.c;
    area.is_finite() && area.abs() > 1e-9 && t.e.is_finite() && t.f.is_finite()
}

/// The fonts and images already prepared, shared by all pages.
#[derive(Default)]
struct Shared {
    fonts: text::Fonts,
    images: image::Images,
}

/// Pushes the clip windows of `chain`, outermost first. Returns how many were pushed, or
/// `None` when a window is empty and hides what is inside it.
fn push_clips(
    surface: &mut Surface<'_>,
    flat: &fairyflow_raster::FlatScene<'_>,
    chain: &[usize],
) -> Option<usize> {
    let mut pushed = 0;
    for index in chain {
        let frame = &flat.clips[*index];
        let (x, y, w, h) = frame.rect;
        let window = (w > 0.0 && h > 0.0 && visible(frame.transform)).then(|| {
            let mut path = PathBuilder::new();
            let corners = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
            for (i, (cx, cy)) in corners.into_iter().enumerate() {
                let (px, py) = frame.transform.apply(cx, cy);
                if i == 0 {
                    path.move_to(px, py);
                } else {
                    path.line_to(px, py);
                }
            }
            path.close();
            path.finish()
        });
        let Some(Some(path)) = window else {
            for _ in 0..pushed {
                surface.pop();
            }
            return None;
        };
        surface.push_clip_path(&path, &FillRule::NonZero);
        pushed += 1;
    }
    Some(pushed)
}

fn draw_page(
    surface: &mut Surface<'_>,
    scene: &Scene,
    context: &RenderContext,
    shared: &mut Shared,
) {
    let (width, height) = (scene.width as f32, scene.height as f32);
    if !scene.fill_color.is_transparent() {
        let whole = shapes::Look::filled(paint(&scene.fill_color, 1.0));
        shapes::draw_rect(surface, (0.0, 0.0, width, height), &whole);
    }
    let center = Position::new(scene.width * 0.5, scene.height * 0.5);
    let flat = flatten_scene(scene, camera_transform(&scene.camera, center));
    for item in &flat.items {
        let chain = flat.clip_chain(item.clip);
        let Some(clips) = push_clips(surface, &flat, &chain) else {
            continue;
        };
        match &item.node.kind {
            // Groups never paint: flattening dissolves them.
            NodeKind::Group { .. } => {}
            NodeKind::Rect {
                node_box,
                style,
                radius,
            } => shapes::rect(
                surface,
                node_box,
                style,
                *radius,
                item.transform,
                item.alpha,
            ),
            NodeKind::Ellipse { node_box, style } => {
                shapes::ellipse(surface, node_box, style, item.transform, item.alpha);
            }
            NodeKind::Path {
                style,
                children,
                crop_start,
                crop_end,
                ..
            } => shapes::path(
                surface,
                style,
                children,
                (*crop_start, *crop_end),
                item.transform,
                item.alpha,
            ),
            NodeKind::Text { .. } => text::draw(
                surface,
                &item.node.kind,
                context,
                &mut shared.fonts,
                item.transform,
                item.alpha,
            ),
            NodeKind::Formula {
                node_box,
                color,
                drawing,
                scale,
            } => formula::draw(
                surface,
                (node_box, color.solid_or_first_stop(), drawing, *scale),
                item.transform,
                item.alpha,
            ),
            NodeKind::Image { .. } => image::draw(
                surface,
                &item.node.kind,
                context,
                &mut shared.images,
                item.transform,
                item.alpha,
            ),
        }
        for _ in 0..clips {
            surface.pop();
        }
    }
}

/// Writes one page for each scene, `size` points wide and high: the size of the slide, so that
/// a pixel is a point. The fonts and images are the ones `context` draws with. `between` is
/// asked before each page; `false` stops with `Ok(None)`.
pub fn render_pdf_while(
    pages: &[Scene],
    context: &RenderContext,
    size: (f32, f32),
    between: &dyn Fn() -> bool,
) -> Result<Option<Vec<u8>>, PdfError> {
    let mut document = krilla::Document::new();
    let mut shared = Shared::default();
    for scene in pages {
        if !between() {
            return Ok(None);
        }
        let settings =
            PageSettings::from_wh(size.0, size.1).ok_or(PdfError::PageSize(size.0, size.1))?;
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        draw_page(&mut surface, scene, context, &mut shared);
        surface.finish();
        page.finish();
    }
    document
        .finish()
        .map(Some)
        .map_err(|error| PdfError::Write(format!("{error:?}")))
}

/// [`render_pdf_while`] to the end.
pub fn render_pdf(
    pages: &[Scene],
    context: &RenderContext,
    size: (f32, f32),
) -> Result<Vec<u8>, PdfError> {
    render_pdf_while(pages, context, size, &|| true).map(Option::unwrap_or_default)
}
