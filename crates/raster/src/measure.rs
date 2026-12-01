//! Prepares text and code for measuring and painting. Both use the same spans,
//! so what is measured is exactly what is drawn.

use crate::{Color, Inheritable, Paint, RenderContext, TextAlign, TextChild, TextSpan, TextStyle};
use fairyflow_core::eval::{Bounds, Diagnostic, MathMetrics, Measurer, TagMetrics, TextMetrics};
use fairyflow_core::markup::{Parsed, RunStyle};
use fairyflow_core::{Code, ColorRef, Coord, Math, Settings, Text};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use syntect::easy::HighlightLines;
use syntect::highlighting::FontStyle;
use syntect::util::LinesWithEndings;

/// What a missing font falls back to.
pub const DEFAULT_FONT: &str = fairyflow_core::model::BUILTIN_TEXT_FONT;
pub const DEFAULT_CODE_FONT: &str = fairyflow_core::model::BUILTIN_CODE_FONT;
pub const DEFAULT_THEME: &str = fairyflow_core::model::BUILTIN_THEME;
const MAX_PREPARED: usize = 4096;
/// The languages that mean "no highlighting", so they are never reported as unknown.
const PLAIN_LANGUAGES: &[&str] = &["text", "plain", "plaintext", "txt", ""];

fn to_color(value: fairyflow_core::Color) -> Color {
    let [r, g, b, a] = value.rgba8();
    Color::from_rgba8(r, g, b, a)
}

/// Text ready to paint, and what evaluation needs to know about it.
pub struct PreparedText {
    pub lines: Arc<[TextChild]>,
    pub metrics: Arc<TextMetrics>,
}

/// A text or code element, borrowed for a lookup.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Source<'a> {
    Text(&'a Text),
    Code(&'a Code),
}

#[derive(PartialEq, Eq)]
enum OwnedSource {
    Text(Text),
    Code(Code),
}

impl OwnedSource {
    fn is(&self, source: Source<'_>) -> bool {
        match (self, source) {
            (OwnedSource::Text(a), Source::Text(b)) => a == b,
            (OwnedSource::Code(a), Source::Code(b)) => a == b,
            _ => false,
        }
    }
}

/// A text or code element with its own style, and the constants its color names resolve to.
struct PreparedEntry {
    source: OwnedSource,
    colors: Vec<(String, fairyflow_core::ConstValue)>,
    prepared: Arc<PreparedText>,
}

type Buckets = HashMap<u64, Vec<PreparedEntry>>;

/// Prepared text by a hash of the borrowed element and colors, so a hit copies nothing
/// (feature 024, FR-009). Two generations: when the newer is full it becomes the older and the
/// older is dropped, and a hit in the older moves back, so recently used text stays.
#[derive(Default)]
pub(crate) struct PreparedCache {
    current: Buckets,
    current_len: usize,
    old: Buckets,
}

fn key_hash(source: Source<'_>, colors: &[(String, fairyflow_core::ConstValue)]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hasher);
    colors.hash(&mut hasher);
    hasher.finish()
}

fn take_entry(
    buckets: &mut Buckets,
    hash: u64,
    source: Source<'_>,
    colors: &[(String, fairyflow_core::ConstValue)],
) -> Option<PreparedEntry> {
    let bucket = buckets.get_mut(&hash)?;
    let index = bucket
        .iter()
        .position(|e| e.source.is(source) && e.colors == colors)?;
    Some(bucket.swap_remove(index))
}

impl PreparedCache {
    fn get(
        &mut self,
        hash: u64,
        source: Source<'_>,
        colors: &[(String, fairyflow_core::ConstValue)],
    ) -> Option<Arc<PreparedText>> {
        if let Some(bucket) = self.current.get(&hash)
            && let Some(entry) = bucket
                .iter()
                .find(|e| e.source.is(source) && e.colors == colors)
        {
            return Some(entry.prepared.clone());
        }
        let entry = take_entry(&mut self.old, hash, source, colors)?;
        let prepared = entry.prepared.clone();
        self.insert(hash, entry);
        Some(prepared)
    }

    fn insert(&mut self, hash: u64, entry: PreparedEntry) {
        if self.current_len >= MAX_PREPARED / 2 {
            self.old = std::mem::take(&mut self.current);
            self.current_len = 0;
        }
        self.current.entry(hash).or_default().push(entry);
        self.current_len += 1;
    }
}

/// One same-styled piece of a line.
#[derive(Clone)]
struct Piece {
    range: Range<usize>,
    family: Arc<String>,
    size: f64,
    weight: f64,
    italic: bool,
    color: Color,
}

/// Splits `pieces` at the edges of `runs` and sets, on each part, the fields its run has: color,
/// font, size, weight and italic replace what the highlighting gave, even to lower a bold weight
/// or turn italics off. Both lists are ordered and contiguous.
fn apply_runs(
    pieces: Vec<Piece>,
    runs: &[fairyflow_core::markup::StyledRun],
    default_family: &Arc<String>,
    resolve_color: &dyn Fn(&ColorRef) -> Color,
    mut family_of: impl FnMut(&str, &Arc<String>) -> Arc<String>,
) -> Vec<Piece> {
    let mut out = Vec::with_capacity(pieces.len() + runs.len());
    for piece in pieces {
        let mut from = piece.range.start;
        for run in runs {
            if run.range.end <= from {
                continue;
            }
            if run.range.start >= piece.range.end {
                break;
            }
            let to = run.range.end.min(piece.range.end);
            let mut part = piece.clone();
            part.range = from..to;
            let style = &run.style;
            if let Some(color) = &style.color {
                part.color = resolve_color(color);
            }
            if let Some(font) = &style.font {
                part.family = family_of(font, default_family);
            }
            if let Some(size) = style.size {
                part.size = size.to_f64();
            }
            if let Some(weight) = style.weight {
                part.weight = f64::from(weight);
            }
            if let Some(italic) = style.italic {
                part.italic = italic;
            }
            out.push(part);
            from = to;
        }
        if from < piece.range.end || piece.range.is_empty() {
            let mut rest = piece;
            rest.range = from..rest.range.end;
            out.push(rest);
        }
    }
    out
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
        source: Source<'_>,
        settings: &Settings,
        build: impl FnOnce() -> PreparedText,
    ) -> Arc<PreparedText> {
        let hash = key_hash(source, &settings.constants);
        if let Some(found) = self
            .prepared
            .lock()
            .unwrap()
            .get(hash, source, &settings.constants)
        {
            return found;
        }
        // Laying out takes other locks, so this one is not held meanwhile.
        let built = Arc::new(build());
        let owned = match source {
            Source::Text(text) => OwnedSource::Text(text.clone()),
            Source::Code(code) => OwnedSource::Code(code.clone()),
        };
        self.prepared.lock().unwrap().insert(
            hash,
            PreparedEntry {
                source: owned,
                colors: settings.constants.clone(),
                prepared: built.clone(),
            },
        );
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
        diagnostics.push(Diagnostic::MissingFont {
            element: None,
            member: None,
            font: wanted.to_string(),
        });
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
                lines: Arc::new([]),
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
            lines: lines.into(),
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

    fn build_text(&self, text: &Text, settings: &Settings) -> PreparedText {
        let parsed = text.parsed().unwrap_or_default();
        let mut diagnostics = Vec::new();
        let family = self.family(text.font(), DEFAULT_FONT, &mut diagnostics);
        let size = text.size().to_f64();
        let resolve_color = |c: &ColorRef| to_color(settings.resolve(c));
        let color = resolve_color(text.color());
        let resolve =
            |range: Range<usize>, style: &RunStyle, diagnostics: &mut Vec<Diagnostic>| -> Piece {
                Piece {
                    range,
                    family: match &style.font {
                        Some(font) => self.family(font, &family, diagnostics),
                        None => family.clone(),
                    },
                    size: style.size.map_or(size, Coord::to_f64),
                    weight: f64::from(style.weight.unwrap_or(text.weight())),
                    italic: style.italic.unwrap_or(text.italic()),
                    color: style.color.as_ref().map_or(color.clone(), resolve_color),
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

    fn build_code(&self, code: &Code, settings: &Settings) -> PreparedText {
        let parsed = code.parsed().unwrap_or_default();
        let mut diagnostics = Vec::new();
        let family = self.family(code.font(), DEFAULT_CODE_FONT, &mut diagnostics);
        let size = code.size().to_f64();
        let weight = f64::from(code.weight());
        let italic = code.italic();
        let language = code.language();
        let found = self.syntax_set.find_syntax_by_token(language);
        let plain_language = PLAIN_LANGUAGES.contains(&language.to_lowercase().as_str());
        if found.is_none() && !plain_language {
            diagnostics.push(Diagnostic::UnknownLanguage(language.to_string()));
        }
        // Plain-text code has no highlighting colors, so it takes the element's own color
        // (feature 015, R-06).
        let plain = found.is_none() || plain_language;
        let syntax = found.unwrap_or_else(|| self.syntax_set.find_syntax_plain_text());
        let theme_name = code.theme();
        let theme = match self.theme_set.themes.get(theme_name) {
            Some(theme) => theme,
            None => {
                diagnostics.push(Diagnostic::UnknownTheme(theme_name.to_string()));
                &self.theme_set.themes[DEFAULT_THEME]
            }
        };
        let own_color = to_color(settings.resolve(code.color()));
        let base = |range, color| Piece {
            range,
            family: family.clone(),
            size,
            weight,
            italic,
            color,
        };
        // Tags are already removed, so they cannot affect the highlighting.
        let mut pieces = Vec::new();
        if plain {
            pieces.push(base(0..parsed.text.len(), own_color.clone()));
        } else {
            let mut highlighter = HighlightLines::new(syntax, theme);
            let mut offset = 0;
            for line in LinesWithEndings::from(&parsed.text) {
                match highlighter.highlight_line(line, &self.syntax_set) {
                    Ok(tokens) => {
                        for (style, token) in tokens {
                            let c = style.foreground;
                            let mut piece = base(
                                offset..offset + token.len(),
                                Color::from_rgba8(c.r, c.g, c.b, c.a),
                            );
                            // The theme's own bold and italic apply on top (feature 015, R-06).
                            if style.font_style.contains(FontStyle::BOLD) {
                                piece.weight = piece.weight.max(700.0);
                            }
                            if style.font_style.contains(FontStyle::ITALIC) {
                                piece.italic = true;
                            }
                            pieces.push(piece);
                            offset += token.len();
                        }
                    }
                    Err(_) => {
                        pieces.push(base(offset..offset + line.len(), own_color.clone()));
                        offset += line.len();
                    }
                }
            }
        }
        // `<text …>` runs override the highlighting field by field (feature 022).
        let pieces = if parsed
            .runs
            .iter()
            .any(|run| run.style != RunStyle::default())
        {
            let resolve_color = |c: &ColorRef| to_color(settings.resolve(c));
            apply_runs(
                pieces,
                &parsed.runs,
                &family,
                &resolve_color,
                |font, fallback| self.family(font, fallback, &mut diagnostics),
            )
        } else {
            pieces
        };
        let empty_line = base(0..0, Color::from_rgba8(0, 0, 0, 0));
        self.lay_out(&parsed, pieces, empty_line, diagnostics)
    }

    pub fn prepared_text(&self, text: &Text, settings: &Settings) -> Arc<PreparedText> {
        self.prepared(Source::Text(text), settings, || {
            self.build_text(text, settings)
        })
    }

    pub fn prepared_code(&self, code: &Code, settings: &Settings) -> Arc<PreparedText> {
        self.prepared(Source::Code(code), settings, || {
            self.build_code(code, settings)
        })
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
    fn text(&self, text: &Text, settings: &Settings) -> Arc<TextMetrics> {
        self.prepared_text(text, settings).metrics.clone()
    }

    fn code(&self, code: &Code, settings: &Settings) -> Arc<TextMetrics> {
        self.prepared_code(code, settings).metrics.clone()
    }

    fn math(&self, math: &Math, _settings: &Settings) -> Arc<MathMetrics> {
        let size = math.style.size.to_f64();
        Arc::new(match &*self.formula(&math.source) {
            Ok(formula) => MathMetrics {
                w: formula.typeset.width * size,
                h: formula.typeset.height * size,
                baseline: formula.typeset.baseline * size,
                error: None,
            },
            Err(error) => {
                let (w, h) = crate::formula::PLACEHOLDER_EM;
                MathMetrics {
                    w: w * size,
                    h: h * size,
                    baseline: h * size,
                    error: Some(error.into()),
                }
            }
        })
    }

    fn image_size(&self, path: &str) -> Result<(f64, f64), String> {
        crate::image_cache::load_image_checked(self, path)
            .map(|image| (f64::from(image.width), f64::from(image.height)))
    }

    fn image_opaque_at(&self, path: &str, u: f64, v: f64) -> Option<bool> {
        crate::image_cache::image_opaque_at(self, path, u, v)
    }
}
