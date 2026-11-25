use crate::TextAlign;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tracing::{debug, trace};

const MAX_CACHE_SIZE: usize = 2048;

/// Backend-independent path verb for a glyph outline.
#[derive(Debug, Clone, PartialEq)]
pub enum PathVerb {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    QuadTo(f32, f32, f32, f32),
    CubicTo(f32, f32, f32, f32, f32, f32),
    Close,
}

/// Backend-independent glyph outline, positioned with y_cursor = 0.
#[derive(Debug, Clone)]
pub struct VectorPath {
    pub verbs: Vec<PathVerb>,
}

/// A font face as one loaded file holds it: the file's data and the face's index in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FontKey {
    blob_id: u64,
    index: u32,
}

impl FontKey {
    pub(crate) fn of(font: &parley::FontData) -> FontKey {
        FontKey {
            blob_id: font.data.id(),
            index: font.index,
        }
    }
}

/// How one run of a line came by its font, for recording the fonts export embeds.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct FontRun {
    /// The family the text asked for.
    pub requested: Arc<String>,
    /// The run's Unicode script, as a four-letter tag. Fallback fonts are chosen by it.
    pub script: [u8; 4],
    pub font: FontKey,
}

/// One glyph placed within a cached line.
#[derive(Debug)]
pub struct CachedGlyph {
    /// Index into the span slice used when the line was built.
    pub span_idx: usize,
    /// Left edge of this glyph within the line (for position queries).
    pub x: f32,
    /// Top of this glyph's visual row within the (possibly multi-row, once
    /// wrapped) line — 0 for the first row. For position queries only; NOT
    /// used for painting (the glyph's `path` already has its own baseline
    /// position baked in).
    pub y: f32,
    /// This glyph's row's baseline, in the same coordinate space as `y`
    /// (0 = top of the line). For decoration positioning only (underline/
    /// strikeout sit at a font-metric offset from the baseline) — like `y`,
    /// not used for painting the glyph itself, which already has it baked
    /// into `path`.
    pub baseline_y: f32,
    /// Outline at y_cursor = 0 with (run_x + glyph.x, baseline - glyph.y) applied.
    pub path: VectorPath,
    /// This glyph's advance width. `x + advance` is the pen position of the
    /// next glyph on the row, so it — not the glyph's ink bounds — is what
    /// bounds a decoration (underline/strikeout) drawn under the last glyph
    /// of a run.
    pub advance: f32,
    /// Byte offset of this glyph's cluster in the concatenated span text string
    /// that was passed to parley.  Used to map glyphs to SH token colors.
    pub cluster: u32,
    /// The glyph's number in its font, for outputs that write real text (PDF).
    pub glyph_id: u16,
    /// The face the glyph comes from.
    pub font: FontKey,
    /// Where the glyph's own origin is, down from the top of the line; its `x` is the origin
    /// across. A mark placed above or below the baseline differs from `baseline_y`.
    pub origin_y: f32,
}

/// The settings of a variable face as one line uses it: `(axis tag, value)`.
pub type Variations = Vec<([u8; 4], f32)>;

/// Font-derived underline/strikeout geometry for one span.
/// Captured for free while a span's font is already resolved during
/// glyph-run building, in the same pixel-space `CachedGlyph` positions use —
/// no separate scaling needed at use time. `offset` follows skrifa's raw
/// (design-space, positive = above the baseline) convention; consumers
/// apply it the same way `CachedGlyph`'s own glyph positions already do
/// (`baseline - offset`), not by re-deriving a sign convention here.
#[derive(Debug, Clone, Copy)]
pub struct DecorationMetrics {
    pub underline_offset: f32,
    pub underline_thickness: f32,
    pub strikeout_offset: f32,
    pub strikeout_thickness: f32,
}

/// A fully laid-out line of text, ready to render or measure.
#[derive(Debug, Default)]
pub struct CachedLine {
    pub width: f32,
    pub height: f32,
    pub glyphs: Vec<CachedGlyph>,
    /// Per-span-index decoration metrics (see `DecorationMetrics`), indexed
    /// in parallel with the `spans` slice this line was built from. `None`
    /// for a span whose font yielded no usable metrics (defensive — real
    /// fonts virtually always have `post`/`OS2` tables) or for an empty line.
    pub decorations: Vec<Option<DecorationMetrics>>,
    /// The distinct faces the line uses, in order of first use.
    pub fonts: Vec<FontKey>,
    /// The axis settings of the faces in `fonts` that are variable and set to something.
    pub variations: Vec<(FontKey, Variations)>,
    pub(crate) runs: Vec<FontRun>,
}

/// Normalized cache key for one span: text content + font properties only.
/// No node IDs or colors, so the same text from different nodes shares one entry.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SpanKey {
    pub text: Arc<String>,
    pub font_family: Arc<String>,
    /// `f32::to_bits()` of the font size — gives `Hash`/`Eq` without float concerns.
    pub font_size_bits: u32,
    /// `f32::to_bits()` of the font weight — gives `Hash`/`Eq` without float concerns.
    pub font_weight_bits: u32,
    pub italic: bool,
}

/// Normalized cache key for a complete built line: the spans plus the
/// wrap/alignment parameters used to lay them out — two lines with
/// identical spans but a different wrap width or alignment reference are
/// different renders and must not collide in the cache.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LineKey {
    pub spans: Box<[SpanKey]>,
    /// `f32::to_bits()` of the wrap width, if any.
    pub wrap_bits: Option<u32>,
    pub align: TextAlign,
    /// `f32::to_bits()` of the cross-line alignment reference width.
    pub alignment_width_bits: u32,
}

struct CacheEntry {
    last_used: u64,
    line: Arc<CachedLine>,
}

#[derive(Default)]
pub struct GlyphCache {
    entries: HashMap<LineKey, CacheEntry>,
    clock: u64,
}

/// Look up a cached line.  Bumps `last_used` on hit.
pub fn cache_get(cache: &Mutex<GlyphCache>, key: &LineKey) -> Option<Arc<CachedLine>> {
    let mut guard = cache.lock().unwrap();
    guard.clock += 1;
    let clock = guard.clock;
    let cache_size = guard.entries.len();
    if let Some(entry) = guard.entries.get_mut(key) {
        entry.last_used = clock;
        trace!(cache_size, "glyph cache hit");
        Some(Arc::clone(&entry.line))
    } else {
        trace!(cache_size, "glyph cache miss");
        None
    }
}

/// Store a newly built line and return an `Arc` to it.
pub fn cache_store(cache: &Mutex<GlyphCache>, key: LineKey, line: CachedLine) -> Arc<CachedLine> {
    let line = Arc::new(line);
    let mut guard = cache.lock().unwrap();
    guard.clock += 1;
    let clock = guard.clock;
    guard.entries.insert(
        key,
        CacheEntry {
            last_used: clock,
            line: Arc::clone(&line),
        },
    );
    trace!(cache_size = guard.entries.len(), "glyph cache store");
    line
}

/// Drop the least-recently-used entries until the cache holds at most `MAX_CACHE_SIZE` lines.
/// Call this after each HTTP request completes, not during rendering.
pub fn prune_text_cache(cache: &Mutex<GlyphCache>) {
    let max_size = MAX_CACHE_SIZE;
    let mut guard = cache.lock().unwrap();
    let before = guard.entries.len();
    if before <= max_size {
        return;
    }
    let to_remove = before - max_size;
    let mut ages: Vec<u64> = guard.entries.values().map(|e| e.last_used).collect();
    ages.sort_unstable();
    let cut_off_age = ages[to_remove - 1];
    guard.entries.retain(|_, e| e.last_used > cut_off_age);
    debug!(
        removed = before - guard.entries.len(),
        remaining = guard.entries.len(),
        "glyph cache pruned"
    );
}
