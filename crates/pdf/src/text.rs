//! Text as real glyphs (feature 014, FR-030): the lines are laid out by the same call the
//! raster renderer makes, and each glyph is placed where it is drawn there, with the text it
//! stands for.

use crate::shapes::{self, Look};
use crate::{paint, transform, visible};
use fairyflow_raster::text_layout::{build_span_text, collect_spans};
use fairyflow_raster::{
    AffineTransform, CachedGlyph, CachedLine, DecorationKind, FontKey, NodeKind, PathVerb,
    Position, RenderContext, TextSpan, Variations, build_rounded_rect_verbs, decoration_rects,
    layout_text, offset_verbs, positional_transform, span_transform, text_fit_scale,
    transform_node_box,
};
use krilla::Data;
use krilla::geom::Point;
use krilla::paint::{Fill, FillRule, Stroke};
use krilla::surface::Surface;
use krilla::text::{Font, GlyphId, KrillaGlyph, Tag};
use std::collections::HashMap;
use std::ops::Range;

/// A face with its axis settings, the values as bits.
type FaceKey = (FontKey, Vec<([u8; 4], u32)>);

/// The fonts made for the document, one for each face and axis setting.
#[derive(Default)]
pub(crate) struct Fonts(HashMap<FaceKey, Option<Font>>);

impl Fonts {
    fn get(
        &mut self,
        context: &RenderContext,
        key: FontKey,
        variations: Option<&Variations>,
    ) -> Option<Font> {
        let settings: Vec<([u8; 4], u32)> = variations
            .into_iter()
            .flatten()
            .map(|(tag, value)| (*tag, value.to_bits()))
            .collect();
        self.0
            .entry((key, settings))
            .or_insert_with(|| {
                let (data, index) = context.font_data(key)?;
                let coordinates: Vec<(Tag, f32)> = variations
                    .into_iter()
                    .flatten()
                    .map(|(tag, value)| (Tag::new(tag), *value))
                    .collect();
                Font::new_variable(Data::from(data), index, &coordinates)
            })
            .clone()
    }
}

/// The byte range of text each cluster of a line stands for, by where it starts.
fn clusters(line: &CachedLine, length: usize) -> HashMap<u32, Range<usize>> {
    let mut starts: Vec<usize> = line.glyphs.iter().map(|g| g.cluster as usize).collect();
    starts.sort_unstable();
    starts.dedup();
    starts
        .iter()
        .enumerate()
        .map(|(i, start)| {
            let end = starts.get(i + 1).copied().unwrap_or(length);
            (*start as u32, *start..end.max(*start))
        })
        .collect()
}

/// Whether `next` continues the run `first` began: one face, span and row.
fn same_run(first: &CachedGlyph, next: &CachedGlyph) -> bool {
    first.font == next.font
        && first.span_idx == next.span_idx
        && first.baseline_y == next.baseline_y
}

fn look_of(span: &TextSpan, parent_alpha: f32) -> Look {
    let style = &span.text_style;
    let alpha = parent_alpha * *style.alpha.value() as f32;
    // Gradients are not supported on text: the first stop stands for them.
    let fill = style.fill_color.value().solid_or_first_stop();
    let fill = (!fill.is_transparent()).then(|| {
        let (color, opacity) = paint(fill, alpha);
        Fill {
            paint: color.into(),
            opacity,
            rule: FillRule::NonZero,
        }
    });
    let outline = style.stroke_color.value();
    let stroke = (!outline.is_transparent()).then(|| {
        let (color, opacity) = paint(outline, alpha);
        Stroke {
            paint: color.into(),
            width: *style.stroke_width.value() as f32,
            miter_limit: 4.0,
            opacity,
            ..Stroke::default()
        }
    });
    Look { fill, stroke }
}

/// Draws the glyphs of one run, in the line's own space.
fn run(
    surface: &mut Surface<'_>,
    glyphs: &[CachedGlyph],
    font: Option<Font>,
    span: &TextSpan,
    text: &str,
    ranges: &HashMap<u32, Range<usize>>,
    look: &Look,
) {
    let first = &glyphs[0];
    let size = *span.text_style.font_size.value() as f32;
    let Some(font) = font.filter(|_| size > 0.0) else {
        // A face that cannot be embedded is still drawn, as outlines.
        for glyph in glyphs {
            if let Some(path) = shapes::build(&glyph.path.verbs) {
                shapes::draw(surface, &path, look);
            }
        }
        return;
    };
    let placed: Vec<KrillaGlyph> = glyphs
        .iter()
        .enumerate()
        .map(|(i, glyph)| {
            // The next glyph starts where it is drawn; the last one has its own advance.
            let advance = glyphs
                .get(i + 1)
                .map_or(glyph.advance, |next| next.x - glyph.x);
            KrillaGlyph {
                glyph_id: GlyphId::new(u32::from(glyph.glyph_id)),
                text_range: ranges.get(&glyph.cluster).cloned().unwrap_or(0..0),
                x_advance: advance / size,
                x_offset: 0.0,
                y_offset: (first.baseline_y - glyph.origin_y) / size,
                y_advance: 0.0,
                location: None,
            }
        })
        .collect();
    surface.set_fill(look.fill.clone());
    surface.set_stroke(look.stroke.clone());
    surface.draw_glyphs(
        Point::from_xy(first.x, first.baseline_y),
        &placed,
        font,
        text,
        size,
        false,
    );
}

pub(crate) fn draw(
    surface: &mut Surface<'_>,
    node: &NodeKind,
    context: &RenderContext,
    fonts: &mut Fonts,
    parent: AffineTransform,
    parent_alpha: f32,
) {
    let NodeKind::Text {
        node_box,
        keep_aspect,
        wrap,
        text_align,
        lines,
        uncommon,
        ..
    } = node
    else {
        return;
    };
    let laid_out = layout_text(context, lines, wrap.map(|w| w as f32), *text_align);
    let (sx, sy, off_x, off_y) = text_fit_scale(
        node_box.size.width as f32,
        node_box.size.height as f32,
        laid_out.width,
        laid_out.height,
        *keep_aspect,
    );
    let content = positional_transform(
        Position::new(f64::from(off_x), f64::from(off_y)),
        fairyflow_raster::Size {
            width: f64::from(sx),
            height: f64::from(sy),
        },
        0.0,
        0.0,
        0.0,
        transform_node_box(node_box, parent),
    );
    if !visible(content) {
        return;
    }
    // The typewriter reveal: a cutoff over the glyphs in reading order.
    let reveal = uncommon.as_ref().map_or(1.0, |u| u.reveal as f32);
    let total: usize = laid_out.lines.iter().map(|l| l.glyphs.len()).sum();
    let mut left = (f64::from(reveal) * total as f64).floor() as usize;

    surface.push_transform(&transform(content));
    let mut y = 0.0f32;
    for (line, cached) in lines.iter().zip(&laid_out.lines) {
        let mut spans: Vec<&TextSpan> = Vec::new();
        collect_spans(line, &mut spans);
        if spans.is_empty() {
            continue;
        }
        let (text, _) = build_span_text(&spans);
        let ranges = clusters(cached, text.len());
        let local = |span: &TextSpan| {
            span_transform(span, (sx, sy)).concat(AffineTransform::from_translate(0.0, y))
        };
        let shown = &cached.glyphs[..left.min(cached.glyphs.len())];
        left -= shown.len();
        let mut rest = shown;
        while let Some(first) = rest.first() {
            let length = rest.iter().take_while(|g| same_run(first, g)).count();
            let (glyphs, after) = rest.split_at(length);
            rest = after;
            let span = spans[first.span_idx];
            let look = look_of(span, parent_alpha);
            let place = local(span);
            if (look.fill.is_none() && look.stroke.is_none()) || !visible(place) {
                continue;
            }
            let variations = cached
                .variations
                .iter()
                .find(|(key, _)| *key == first.font)
                .map(|(_, v)| v);
            let font = fonts.get(context, first.font, variations);
            surface.push_transform(&transform(place));
            run(surface, glyphs, font, span, &text, &ranges, &look);
            surface.pop();
        }
        for kind in [DecorationKind::Underline, DecorationKind::Strike] {
            for rect in decoration_rects(cached, &spans, kind) {
                let span = spans[rect.span_idx];
                let alpha = parent_alpha * *span.text_style.alpha.value() as f32;
                let verbs: Vec<PathVerb> = offset_verbs(
                    &build_rounded_rect_verbs(rect.width, rect.thickness, 0.0),
                    rect.x,
                    rect.y,
                );
                let place = local(span);
                if let Some(path) = shapes::build(&verbs).filter(|_| visible(place)) {
                    surface.push_transform(&transform(place));
                    shapes::draw(surface, &path, &Look::filled(paint(&rect.color, alpha)));
                    surface.pop();
                }
            }
        }
        y += cached.height;
    }
    surface.pop();
}
