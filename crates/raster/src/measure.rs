//! Prepares text and code for measuring and painting. Both use the same spans,
//! so what is measured is exactly what is drawn.

use crate::{Color, Inheritable, Paint, RenderContext, TextAlign, TextChild, TextSpan, TextStyle};
use ff2_core::eval::{Bounds, Diagnostic, Measurer, TagMetrics, TextMetrics};
use ff2_core::markup::{self, Parsed, RunStyle};
use ff2_core::{Code, Coord, Defaults};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use syntect::easy::HighlightLines;
use syntect::util::LinesWithEndings;

pub const DEFAULT_FONT: &str = "sans-serif";
pub const DEFAULT_CODE_FONT: &str = "monospace";
pub const DEFAULT_THEME: &str = "base16-ocean.dark";
pub const DEFAULT_TEXT_SIZE: f64 = 48.0;
pub const DEFAULT_CODE_SIZE: f64 = 32.0;
const DEFAULT_WEIGHT: f64 = 400.0;
const MAX_PREPARED: usize = 4096;
/// The languages that mean "no highlighting", so they are never reported as unknown.
const PLAIN_LANGUAGES: &[&str] = &["text", "plain", "plaintext", "txt", ""];

fn to_color(value: ff2_core::Color) -> Color {
    let [r, g, b, a] = value.rgba8();
    Color::from_rgba8(r, g, b, a)
}

/// Text ready to paint, and what evaluation needs to know about it.
pub struct PreparedText {
    pub lines: Vec<TextChild>,
    pub metrics: Arc<TextMetrics>,
}

#[derive(PartialEq, Eq, Hash)]
enum Source {
    Text(String),
    Code(Code),
}

#[derive(PartialEq, Eq, Hash)]
pub(crate) struct PreparedKey {
    source: Source,
    font: Option<String>,
    code_font: Option<String>,
    syntax_theme: Option<String>,
    text_size: Option<Coord>,
    text_color: Option<ff2_core::Color>,
}

impl PreparedKey {
    fn new(source: Source, defaults: &Defaults) -> PreparedKey {
        PreparedKey {
            source,
            font: defaults.font.clone(),
            code_font: defaults.code_font.clone(),
            syntax_theme: defaults.syntax_theme.clone(),
            text_size: defaults.text_size,
            text_color: defaults.text_color,
        }
    }
}

#[derive(Default)]
pub(crate) struct PreparedCache {
    entries: HashMap<PreparedKey, Arc<PreparedText>>,
}

/// One same-styled piece of a line.
struct Piece {
    range: Range<usize>,
    family: Arc<String>,
    size: f64,
    weight: f64,
    italic: bool,
    color: Color,
}

fn span(id: u64, text: &str, piece: &Piece) -> TextSpan {
    TextSpan {
        id,
        text: Arc::new(text.to_string()),
        text_style: TextStyle {
            fill_color: Inheritable::Own(Paint::Solid(piece.color.clone())),
            stroke_color: Inheritable::Own(Color::from_rgba8(0, 0, 0, 0)),
            stroke_width: Inheritable::Own(0.0),
            alpha: Inheritable::Own(1.0),
            font_family: Inheritable::Own(piece.family.clone()),
            font_size: Inheritable::Own(piece.size),
            font_weight: Inheritable::Own(piece.weight),
            italic: Inheritable::Own(piece.italic),
            underline: Inheritable::Own(0.0),
            strike: Inheritable::Own(0.0),
        },
        underline_color: None,
        underline_width: None,
        underline_offset: None,
        strike_color: None,
        strike_width: None,
        strike_offset: None,
        override_offset: None,
        override_transform: None,
    }
}

/// The byte ranges of the lines of `text`, without their newlines.
fn line_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = 0;
    for (index, _) in text.match_indices('\n') {
        ranges.push(start..index);
        start = index + 1;
    }
    ranges.push(start..text.len());
    ranges
}

/// Cuts `pieces` wherever a line or tag begins or ends, and groups them by line.
fn split_at_boundaries(parsed: &Parsed, pieces: Vec<Piece>) -> Vec<(Range<usize>, Vec<Piece>)> {
    let mut cuts: Vec<usize> = parsed
        .tags
        .iter()
        .flat_map(|t| [t.range.start, t.range.end])
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut lines: Vec<(Range<usize>, Vec<Piece>)> = line_ranges(&parsed.text)
        .into_iter()
        .map(|range| (range, Vec::new()))
        .collect();
    for piece in pieces {
        for (line, out) in &mut lines {
            let start = piece.range.start.max(line.start);
            let end = piece.range.end.min(line.end);
            if start >= end {
                continue;
            }
            let mut from = start;
            for cut in cuts
                .iter()
                .copied()
                .filter(|c| *c > start && *c < end)
                .chain([end])
            {
                out.push(Piece {
                    range: from..cut,
                    family: piece.family.clone(),
                    size: piece.size,
                    weight: piece.weight,
                    italic: piece.italic,
                    color: piece.color.clone(),
                });
                from = cut;
            }
        }
    }
    lines
}

impl RenderContext {
    fn prepared(
        &self,
        key: PreparedKey,
        build: impl FnOnce() -> PreparedText,
    ) -> Arc<PreparedText> {
        if let Some(found) = self.prepared.lock().unwrap().entries.get(&key) {
            return found.clone();
        }
        // Laying out takes other locks, so this one is not held meanwhile.
        let built = Arc::new(build());
        let mut cache = self.prepared.lock().unwrap();
        if cache.entries.len() >= MAX_PREPARED {
            cache.entries.clear();
        }
        cache.entries.insert(key, built.clone());
        built
    }

    /// The name of a usable font, reporting one that was not found.
    fn family(
        &self,
        wanted: &str,
        fallback: &str,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Arc<String> {
        if self.has_family(wanted) {
            return Arc::new(wanted.to_string());
        }
        diagnostics.push(Diagnostic::MissingFont(wanted.to_string()));
        Arc::new(fallback.to_string())
    }

    fn lay_out(
        &self,
        parsed: &Parsed,
        pieces: Vec<Piece>,
        empty_line: Piece,
        diagnostics: Vec<Diagnostic>,
    ) -> PreparedText {
        if parsed.text.is_empty() {
            return PreparedText {
                lines: Vec::new(),
                metrics: Arc::new(TextMetrics {
                    diagnostics,
                    ..TextMetrics::default()
                }),
            };
        }
        let max_font_size = pieces
            .iter()
            .map(|p| p.size)
            .fold(empty_line.size, f64::max);
        let mut next_id = 1;
        let mut id = || {
            next_id += 1;
            next_id
        };
        let grouped = split_at_boundaries(parsed, pieces);
        let lines: Vec<TextChild> = grouped
            .iter()
            .map(|(_, pieces)| {
                let mut spans: Vec<TextChild> = pieces
                    .iter()
                    .map(|piece| {
                        TextChild::Span(span(id(), &parsed.text[piece.range.clone()], piece))
                    })
                    .collect();
                if spans.is_empty() {
                    // A blank line still takes up the height of a line.
                    spans.push(TextChild::Span(span(id(), " ", &empty_line)));
                }
                group(id(), spans, &empty_line)
            })
            .collect();
        let laid_out = crate::layout_text(self, &lines, None, TextAlign::Left);
        let mut boxes = Vec::with_capacity(laid_out.lines.len());
        let mut tags: Vec<TagMetrics> = Vec::new();
        let mut top = 0.0f64;
        for ((range, _), line) in grouped.iter().zip(&laid_out.lines) {
            let height = f64::from(line.height);
            boxes.push(Bounds::new(0.0, top, f64::from(line.width), height));
            for tag in &parsed.tags {
                let glyphs = line.glyphs.iter().filter(|g| {
                    let at = range.start + g.cluster as usize;
                    tag.range.contains(&at) && range.contains(&at)
                });
                let mut area: Option<(f64, f64, f64)> = None;
                for glyph in glyphs {
                    let left = f64::from(glyph.x);
                    let right = left + f64::from(glyph.advance);
                    let baseline = top + f64::from(glyph.baseline_y);
                    area = Some(area.map_or((left, right, baseline), |(l, r, b)| {
                        (l.min(left), r.max(right), b)
                    }));
                }
                let Some((left, right, baseline)) = area else {
                    continue;
                };
                let bounds = Bounds::new(left, top, right - left, height);
                match tags.iter_mut().find(|t| t.name == tag.name) {
                    Some(existing) => existing.bounds = existing.bounds.union(bounds),
                    None => tags.push(TagMetrics {
                        name: tag.name.clone(),
                        bounds,
                        baseline,
                    }),
                }
            }
            top += height;
        }
        PreparedText {
            lines,
            metrics: Arc::new(TextMetrics {
                w: f64::from(laid_out.width),
                h: f64::from(laid_out.height),
                lines: boxes,
                tags,
                max_font_size,
                diagnostics,
            }),
        }
    }

    fn build_text(&self, source: &str, defaults: &Defaults) -> PreparedText {
        let parsed = markup::parse_text(source).unwrap_or_default();
        let mut diagnostics = Vec::new();
        let family = self.family(
            defaults.font.as_deref().unwrap_or(DEFAULT_FONT),
            DEFAULT_FONT,
            &mut diagnostics,
        );
        let size = defaults.text_size.map_or(DEFAULT_TEXT_SIZE, Coord::to_f64);
        let color = defaults
            .text_color
            .map_or_else(|| Color::from_rgba8(255, 255, 255, 255), to_color);
        let resolve =
            |range: Range<usize>, style: &RunStyle, diagnostics: &mut Vec<Diagnostic>| -> Piece {
                Piece {
                    range,
                    family: match &style.font {
                        Some(font) => self.family(font, &family, diagnostics),
                        None => family.clone(),
                    },
                    size: style.size.map_or(size, Coord::to_f64),
                    weight: style.weight.map_or(DEFAULT_WEIGHT, f64::from),
                    italic: style.italic.unwrap_or(false),
                    color: style.color.map_or(color.clone(), to_color),
                }
            };
        let pieces = parsed
            .runs
            .iter()
            .map(|run| resolve(run.range.clone(), &run.style, &mut diagnostics))
            .collect();
        let empty_line = resolve(0..0, &RunStyle::default(), &mut diagnostics);
        self.lay_out(&parsed, pieces, empty_line, diagnostics)
    }

    fn build_code(&self, code: &Code, defaults: &Defaults) -> PreparedText {
        let parsed = markup::parse_code(code.source()).unwrap_or_default();
        let mut diagnostics = Vec::new();
        let wanted = code
            .font()
            .or(defaults.code_font.as_deref())
            .unwrap_or(DEFAULT_CODE_FONT);
        let family = self.family(wanted, DEFAULT_CODE_FONT, &mut diagnostics);
        let size = code.size().map_or(DEFAULT_CODE_SIZE, Coord::to_f64);
        let language = code.language();
        let syntax = self.syntax_set.find_syntax_by_token(language);
        if syntax.is_none() && !PLAIN_LANGUAGES.contains(&language.to_lowercase().as_str()) {
            diagnostics.push(Diagnostic::UnknownLanguage(language.to_string()));
        }
        let syntax = syntax.unwrap_or_else(|| self.syntax_set.find_syntax_plain_text());
        let theme_name = code
            .theme()
            .or(defaults.syntax_theme.as_deref())
            .unwrap_or(DEFAULT_THEME);
        let theme = match self.theme_set.themes.get(theme_name) {
            Some(theme) => theme,
            None => {
                diagnostics.push(Diagnostic::UnknownTheme(theme_name.to_string()));
                &self.theme_set.themes[DEFAULT_THEME]
            }
        };
        let base = |range, color| Piece {
            range,
            family: family.clone(),
            size,
            weight: DEFAULT_WEIGHT,
            italic: false,
            color,
        };
        // Tags are already removed, so they cannot affect the highlighting.
        let mut highlighter = HighlightLines::new(syntax, theme);
        let mut pieces = Vec::new();
        let mut offset = 0;
        for line in LinesWithEndings::from(&parsed.text) {
            match highlighter.highlight_line(line, &self.syntax_set) {
                Ok(tokens) => {
                    for (style, token) in tokens {
                        let c = style.foreground;
                        pieces.push(base(
                            offset..offset + token.len(),
                            Color::from_rgba8(c.r, c.g, c.b, c.a),
                        ));
                        offset += token.len();
                    }
                }
                Err(_) => {
                    let foreground = theme
                        .settings
                        .foreground
                        .unwrap_or(syntect::highlighting::Color::WHITE);
                    pieces.push(base(
                        offset..offset + line.len(),
                        Color::from_rgba8(foreground.r, foreground.g, foreground.b, foreground.a),
                    ));
                    offset += line.len();
                }
            }
        }
        let empty_line = base(0..0, Color::from_rgba8(0, 0, 0, 0));
        self.lay_out(&parsed, pieces, empty_line, diagnostics)
    }

    pub fn prepared_text(&self, source: &str, defaults: &Defaults) -> Arc<PreparedText> {
        self.prepared(
            PreparedKey::new(Source::Text(source.to_string()), defaults),
            || self.build_text(source, defaults),
        )
    }

    pub fn prepared_code(&self, code: &Code, defaults: &Defaults) -> Arc<PreparedText> {
        self.prepared(
            PreparedKey::new(Source::Code(code.clone()), defaults),
            || self.build_code(code, defaults),
        )
    }

    /// The display names of the languages that can be highlighted, sorted.
    pub fn language_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .syntax_set
            .syntaxes()
            .iter()
            .map(|s| s.name.clone())
            .collect();
        names.sort();
        names
    }
}

fn group(id: u64, children: Vec<TextChild>, style: &Piece) -> TextChild {
    let template = span(0, "", style);
    TextChild::Group(crate::TextGroup {
        id,
        text_style: template.text_style,
        text_align: None,
        underline_color: None,
        underline_width: None,
        underline_offset: None,
        strike_color: None,
        strike_width: None,
        strike_offset: None,
        children,
    })
}

impl Measurer for RenderContext {
    fn text(&self, markup: &str, defaults: &Defaults) -> Arc<TextMetrics> {
        self.prepared_text(markup, defaults).metrics.clone()
    }

    fn code(&self, code: &Code, defaults: &Defaults) -> Arc<TextMetrics> {
        self.prepared_code(code, defaults).metrics.clone()
    }

    fn image_size(&self, path: &str) -> Result<(f64, f64), String> {
        crate::image_cache::load_image_checked(self, path)
            .map(|image| (f64::from(image.width), f64::from(image.height)))
    }

    fn image_opaque_at(&self, path: &str, u: f64, v: f64) -> Option<bool> {
        crate::image_cache::image_opaque_at(self, path, u, v)
    }
}
