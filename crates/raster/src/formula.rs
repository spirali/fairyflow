//! Formulas (feature 031): what a typesetter returns, the outlines both backends fill, and
//! the cache that keeps them.
//!
//! Typesetting itself lives in `fairyflow-math`, which hosts set as the context's
//! [`Typesetter`]. A player sets none and pins the drawings its package carries. Everything
//! here compiles to WASM.

use crate::glyph_cache::PathVerb;
use crate::{Color, RenderContext};
use fairyflow_core::OpError;
use fairyflow_core::eval::MathMetricsError;
use resvg::usvg;
use resvg::usvg::tiny_skia_path;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};
use tiny_skia::FillRule;

/// The color a typesetter gives everything the element's own color should paint.
const INHERIT_COLOR: (u8, u8, u8) = (0x01, 0x02, 0x03);
/// A typesetter's SVG is at this font size, in points, so this many of its units are one em.
const REFERENCE_SIZE: f32 = 100.0;
/// How finely strokes are outlined, relative to the reference size.
const STROKE_RESOLUTION: f32 = 8.0;
/// The size of the placeholder of a formula that does not typeset, in em.
pub(crate) const PLACEHOLDER_EM: (f64, f64) = (6.0, 1.5);

/// Takes the result of a typeset that finished after its caller stopped waiting.
pub type LateResult = Box<dyn FnOnce(Result<TypesetFormula, MathError>) + Send>;

/// Typesets formulas.
pub trait Typesetter: Send + Sync {
    /// Typesets `source`, which is not blank, at the 100 pt reference size. On
    /// [`MathErrorKind::TooSlow`], `late` is called once with the eventual result; otherwise
    /// it is dropped uncalled.
    fn typeset(&self, source: &str, late: LateResult) -> Result<TypesetFormula, MathError>;
}

/// A typeset formula: what a typesetter returns and what a package stores.
#[derive(Debug, Clone, PartialEq)]
pub struct TypesetFormula {
    pub svg: String,
    /// In em.
    pub width: f64,
    pub height: f64,
    /// From the top down to the main baseline, in em.
    pub baseline: f64,
}

/// Why a formula has no drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MathErrorKind {
    /// The source does not parse as math.
    Syntax,
    /// It parses but does not typeset.
    Typeset,
    /// It reads a file or a package.
    NoFiles,
    /// The time limit passed; the typesetter is still working on it.
    TooSlow,
    /// Too many slow formulas are still being typeset, so this one was not started.
    Busy,
}

/// A typesetting problem, at a place in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MathError {
    pub kind: MathErrorKind,
    pub message: String,
    /// Counted from 1; the column counts characters.
    pub line: u32,
    pub column: u32,
    /// The byte range in the source.
    pub from: usize,
    pub to: usize,
}

impl MathError {
    /// A problem with the bytes `from..to` of `source`. The range is brought inside the source
    /// and onto character boundaries.
    pub fn new(
        kind: MathErrorKind,
        message: impl Into<String>,
        source: &str,
        from: usize,
        to: usize,
    ) -> MathError {
        let from = source.floor_char_boundary(from.min(source.len()));
        let to = source.ceil_char_boundary(to.min(source.len())).max(from);
        let before = &source[..from];
        let line_start = before.rfind('\n').map_or(0, |at| at + 1);
        let count = |n: usize| u32::try_from(n + 1).unwrap_or(u32::MAX);
        MathError {
            kind,
            message: message.into(),
            line: count(before.matches('\n').count()),
            column: count(before[line_start..].chars().count()),
            from,
            to,
        }
    }

    /// Whether the same source always has this problem. The time limit depends on the machine.
    pub fn is_deterministic(&self) -> bool {
        !matches!(self.kind, MathErrorKind::TooSlow | MathErrorKind::Busy)
    }
}

impl From<&MathError> for OpError {
    fn from(error: &MathError) -> OpError {
        OpError::InvalidMath {
            message: error.message.clone(),
            line: error.line,
            column: error.column,
            from: error.from,
            to: error.to,
        }
    }
}

impl From<&MathError> for MathMetricsError {
    fn from(error: &MathError) -> MathMetricsError {
        MathMetricsError {
            message: error.message.clone(),
            line: error.line,
            column: error.column,
        }
    }
}

/// How a path of a formula is painted.
#[derive(Debug, Clone)]
pub enum FormulaPaint {
    /// In the element's color.
    Inherit,
    /// In a color the source chose.
    Fixed(Color),
}

/// One filled outline of a formula, in em.
#[derive(Debug, Clone)]
pub struct FormulaPath {
    pub verbs: Vec<PathVerb>,
    pub fill_rule: FillRule,
    pub paint: FormulaPaint,
}

/// A formula as both backends draw it: filled outlines in drawing order, in em.
#[derive(Debug, Clone, Default)]
pub struct FormulaDrawing {
    pub paths: Vec<FormulaPath>,
    pub width: f64,
    pub height: f64,
    pub baseline: f64,
}

/// A formula the cache holds: as typeset, and as drawn.
#[derive(Debug)]
pub struct CachedFormula {
    pub typeset: TypesetFormula,
    pub drawing: Arc<FormulaDrawing>,
}

impl CachedFormula {
    fn new(typeset: TypesetFormula) -> Result<CachedFormula, String> {
        let drawing = drawing_from_svg(
            &typeset.svg,
            typeset.width,
            typeset.height,
            typeset.baseline,
        )?;
        Ok(CachedFormula {
            typeset,
            drawing: Arc::new(drawing),
        })
    }

    /// What an empty source typesets to: nothing, of no size.
    fn empty() -> CachedFormula {
        CachedFormula {
            typeset: TypesetFormula {
                svg: String::new(),
                width: 0.0,
                height: 0.0,
                baseline: 0.0,
            },
            drawing: Arc::default(),
        }
    }
}

/// The outlines of a typesetter's SVG. Strokes become fills and images are left out.
fn drawing_from_svg(
    svg: &str,
    width: f64,
    height: f64,
    baseline: f64,
) -> Result<FormulaDrawing, String> {
    // At 72 dpi a point, the unit the SVG's size is in, is one unit of its view box.
    let options = usvg::Options {
        dpi: 72.0,
        ..usvg::Options::default()
    };
    let tree = usvg::Tree::from_str(svg, &options).map_err(|error| error.to_string())?;
    let mut paths = Vec::new();
    collect_paths(tree.root(), 1.0, &mut paths);
    Ok(FormulaDrawing {
        paths,
        width,
        height,
        baseline,
    })
}

fn collect_paths(group: &usvg::Group, opacity: f32, out: &mut Vec<FormulaPath>) {
    for node in group.children() {
        match node {
            usvg::Node::Group(inner) => {
                collect_paths(inner, opacity * inner.opacity().get(), out);
            }
            usvg::Node::Path(path) if path.is_visible() => add_path(path, opacity, out),
            // The math font has no bitmap glyphs, and `text` never occurs.
            _ => {}
        }
    }
}

fn add_path(path: &usvg::Path, opacity: f32, out: &mut Vec<FormulaPath>) {
    let to_em = path
        .abs_transform()
        .post_scale(1.0 / REFERENCE_SIZE, 1.0 / REFERENCE_SIZE);
    let mut add = |outline: tiny_skia_path::Path, rule: FillRule, paint: FormulaPaint| {
        if let Some(placed) = outline.transform(to_em) {
            out.push(FormulaPath {
                verbs: verbs_of(&placed),
                fill_rule: rule,
                paint,
            });
        }
    };
    let fill = path.fill().map(|fill| {
        let rule = match fill.rule() {
            usvg::FillRule::NonZero => FillRule::Winding,
            usvg::FillRule::EvenOdd => FillRule::EvenOdd,
        };
        (
            path.data().clone(),
            rule,
            paint_of(fill.paint(), opacity * fill.opacity().get()),
        )
    });
    let stroke = path.stroke().and_then(|stroke| {
        let style = stroke.to_tiny_skia();
        let outline = match &style.dash {
            Some(dash) => path
                .data()
                .dash(dash, STROKE_RESOLUTION)?
                .stroke(&style, STROKE_RESOLUTION)?,
            None => path.data().stroke(&style, STROKE_RESOLUTION)?,
        };
        let paint = paint_of(stroke.paint(), opacity * stroke.opacity().get());
        Some((outline, FillRule::Winding, paint))
    });
    let (first, second) = match path.paint_order() {
        usvg::PaintOrder::FillAndStroke => (fill, stroke),
        usvg::PaintOrder::StrokeAndFill => (stroke, fill),
    };
    for (outline, rule, paint) in [first, second].into_iter().flatten() {
        add(outline, rule, paint);
    }
}

/// The sentinel color stands for the element's; a gradient or pattern takes its first color.
fn paint_of(paint: &usvg::Paint, opacity: f32) -> FormulaPaint {
    let (color, opacity) = match paint {
        usvg::Paint::Color(color) => (Some(*color), opacity),
        usvg::Paint::LinearGradient(gradient) => first_stop(gradient.stops(), opacity),
        usvg::Paint::RadialGradient(gradient) => first_stop(gradient.stops(), opacity),
        usvg::Paint::Pattern(pattern) => (first_color(pattern.root()), opacity),
    };
    let Some(color) = color else {
        return FormulaPaint::Inherit;
    };
    let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    if (color.red, color.green, color.blue) == INHERIT_COLOR && alpha == u8::MAX {
        FormulaPaint::Inherit
    } else {
        FormulaPaint::Fixed(Color::from_rgba8(color.red, color.green, color.blue, alpha))
    }
}

fn first_stop(stops: &[usvg::Stop], opacity: f32) -> (Option<usvg::Color>, f32) {
    match stops.first() {
        Some(stop) => (Some(stop.color()), opacity * stop.opacity().get()),
        None => (None, opacity),
    }
}

/// The first solid color anything in `group` is filled with.
fn first_color(group: &usvg::Group) -> Option<usvg::Color> {
    group.children().iter().find_map(|node| match node {
        usvg::Node::Group(inner) => first_color(inner),
        usvg::Node::Path(path) => match path.fill()?.paint() {
            usvg::Paint::Color(color) => Some(*color),
            _ => None,
        },
        _ => None,
    })
}

fn verbs_of(path: &tiny_skia_path::Path) -> Vec<PathVerb> {
    use tiny_skia_path::PathSegment as S;
    path.segments()
        .map(|segment| match segment {
            S::MoveTo(p) => PathVerb::MoveTo(p.x, p.y),
            S::LineTo(p) => PathVerb::LineTo(p.x, p.y),
            S::QuadTo(c, p) => PathVerb::QuadTo(c.x, c.y, p.x, p.y),
            S::CubicTo(a, b, p) => PathVerb::CubicTo(a.x, a.y, b.x, b.y, p.x, p.y),
            S::Close => PathVerb::Close,
        })
        .collect()
}

/// The most formulas a context keeps, package formulas aside.
pub const FORMULA_CACHE_ENTRIES: usize = 4096;
/// The most bytes of SVG and outlines those take.
pub const FORMULA_CACHE_BYTES: usize = 64 * 1024 * 1024;

/// A formula's outcome: its drawing, or why it has none.
pub type Typeset = Arc<Result<CachedFormula, MathError>>;

#[derive(Clone)]
enum Entry {
    /// A drawing, or a problem the source always has.
    Done(Typeset),
    /// The time limit passed and the typesetter is still working.
    Pending,
}

impl Entry {
    /// The bytes of the entry's SVG and outlines.
    fn bytes(&self) -> usize {
        match self {
            Entry::Done(done) => match &**done {
                Ok(formula) => {
                    let verbs: usize = formula.drawing.paths.iter().map(|p| p.verbs.len()).sum();
                    formula.typeset.svg.len() + verbs * size_of::<PathVerb>()
                }
                Err(_) => 0,
            },
            Entry::Pending => 0,
        }
    }
}

/// One of the cache's two generations.
#[derive(Default)]
struct Generation {
    entries: HashMap<String, Entry>,
    bytes: usize,
}

impl Generation {
    fn remove(&mut self, source: &str) -> Option<Entry> {
        let entry = self.entries.remove(source)?;
        self.bytes -= entry.bytes();
        Some(entry)
    }
}

/// Formulas by source. Color and size are applied when drawing, so the source is the whole
/// key. The time limit's outcomes are never kept as errors, so what the cache holds is what
/// typesetting without a limit gives. Two generations, as for prepared text: when the newer is
/// full it becomes the older and the older is dropped, and a hit in the older moves back, so
/// formulas in use stay.
#[derive(Default)]
pub(crate) struct FormulaCache {
    typesetter: Option<Arc<dyn Typesetter>>,
    current: Generation,
    old: Generation,
    /// A package's formulas: never dropped.
    pinned: HashMap<String, Typeset>,
    typeset_count: u64,
    /// Told when a late result lands, so the host draws again.
    listener: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl FormulaCache {
    fn get(&mut self, source: &str) -> Option<Entry> {
        if let Some(found) = self.pinned.get(source) {
            return Some(Entry::Done(found.clone()));
        }
        if let Some(found) = self.current.entries.get(source) {
            return Some(found.clone());
        }
        let entry = self.old.remove(source)?;
        self.insert(source, entry.clone());
        Some(entry)
    }

    fn insert(&mut self, source: &str, entry: Entry) {
        self.current.remove(source);
        self.old.remove(source);
        let bytes = entry.bytes();
        let full = self.current.entries.len() >= FORMULA_CACHE_ENTRIES / 2
            || self.current.bytes + bytes > FORMULA_CACHE_BYTES / 2;
        if full && !self.current.entries.is_empty() {
            self.old = std::mem::take(&mut self.current);
        }
        self.current.bytes += bytes;
        self.current.entries.insert(source.to_string(), entry);
    }
}

/// A typesetter's result as the cache keeps it.
fn outcome(source: &str, result: Result<TypesetFormula, MathError>) -> Typeset {
    Arc::new(result.and_then(|typeset| {
        CachedFormula::new(typeset).map_err(|message| {
            MathError::new(MathErrorKind::Typeset, message, source, 0, source.len())
        })
    }))
}

/// Replaces a pending formula with its late result and tells the listener.
fn land(
    cache: &Weak<Mutex<FormulaCache>>,
    source: &str,
    result: Result<TypesetFormula, MathError>,
) {
    let Some(cache) = cache.upgrade() else {
        return;
    };
    if result.as_ref().is_err_and(|e| !e.is_deterministic()) {
        return;
    }
    let done = outcome(source, result);
    let listener = {
        let mut cache = cache.lock().unwrap();
        cache.insert(source, Entry::Done(done));
        cache.listener.clone()
    };
    if let Some(listener) = listener {
        listener();
    }
}

fn too_slow(source: &str) -> Typeset {
    Arc::new(Err(MathError::new(
        MathErrorKind::TooSlow,
        TOO_SLOW,
        source,
        0,
        source.len(),
    )))
}

/// What a formula over the time limit says.
pub const TOO_SLOW: &str = "This formula took too long to typeset";

impl RenderContext {
    /// Sets what typesets formulas that are not cached; a player sets nothing.
    pub fn set_typesetter(&self, typesetter: Option<Arc<dyn Typesetter>>) {
        self.formulas.lock().unwrap().typesetter = typesetter;
    }

    /// Sets what is told when a formula that took too long has been typeset after all.
    pub fn set_formula_listener(&self, listener: Option<Arc<dyn Fn() + Send + Sync>>) {
        self.formulas.lock().unwrap().listener = listener;
    }

    /// The drawing of `source`, or why it has none, typesetting it the first time.
    pub fn formula(&self, source: &str) -> Typeset {
        if source.trim().is_empty() {
            return Arc::new(Ok(CachedFormula::empty()));
        }
        let typesetter = {
            let mut cache = self.formulas.lock().unwrap();
            match cache.get(source) {
                Some(Entry::Done(found)) => return found,
                Some(Entry::Pending) => return too_slow(source),
                None => cache.typesetter.clone(),
            }
        };
        let Some(typesetter) = typesetter else {
            return Arc::new(Err(MathError::new(
                MathErrorKind::Typeset,
                "This formula isn't in the package",
                source,
                0,
                source.len(),
            )));
        };
        // The lock is not held while typesetting, which may take as long as the time limit.
        let weak = Arc::downgrade(&self.formulas);
        let key = source.to_string();
        let late: LateResult = Box::new(move |result| land(&weak, &key, result));
        let result = typesetter.typeset(source, late);
        match result.as_ref().map_err(|error| error.kind) {
            Err(MathErrorKind::Busy) => outcome(source, result),
            Err(MathErrorKind::TooSlow) => {
                let mut cache = self.formulas.lock().unwrap();
                cache.typeset_count += 1;
                // The late result may be here already.
                match cache.get(source) {
                    Some(Entry::Done(found)) => found,
                    _ => {
                        cache.insert(source, Entry::Pending);
                        outcome(source, result)
                    }
                }
            }
            _ => {
                let done = outcome(source, result);
                let mut cache = self.formulas.lock().unwrap();
                cache.typeset_count += 1;
                cache.insert(source, Entry::Done(done.clone()));
                done
            }
        }
    }

    /// Keeps a package's drawing of `source` for as long as the context lives.
    pub fn pin_formula(&self, source: String, typeset: TypesetFormula) -> Result<(), String> {
        let formula = CachedFormula::new(typeset)?;
        let mut cache = self.formulas.lock().unwrap();
        cache.pinned.insert(source, Arc::new(Ok(formula)));
        Ok(())
    }

    /// How many formulas the cache holds and their bytes, package formulas aside.
    #[doc(hidden)]
    pub fn formula_cache_size(&self) -> (usize, usize) {
        let cache = self.formulas.lock().unwrap();
        (
            cache.current.entries.len() + cache.old.entries.len(),
            cache.current.bytes + cache.old.bytes,
        )
    }

    /// How often the typesetter ran for this context.
    #[doc(hidden)]
    pub fn formula_typeset_count(&self) -> u64 {
        self.formulas.lock().unwrap().typeset_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_is_in_em_with_strokes_filled_and_the_sentinel_inherited() {
        // As `typst-svg` writes it: a size in points, and a view box of the same numbers.
        let svg = r##"<svg viewBox="0 0 200 100" width="200pt" height="100pt"
            xmlns="http://www.w3.org/2000/svg">
            <path d="M 0 0 L 100 0 L 100 50 Z" fill="#010203"/>
            <path d="M 100 0 L 200 0 L 200 50 Z" fill="#ff0000"/>
            <path d="M 0 80 L 200 80" fill="none" stroke="#010203" stroke-width="10"/>
        </svg>"##;
        let drawing = drawing_from_svg(svg, 2.0, 1.0, 0.75).unwrap();
        assert_eq!(
            (drawing.width, drawing.height, drawing.baseline),
            (2.0, 1.0, 0.75)
        );
        let [inherited, fixed, stroke] = drawing.paths.as_slice() else {
            panic!("three paths, not {}", drawing.paths.len());
        };
        assert!(matches!(inherited.paint, FormulaPaint::Inherit));
        assert_eq!(inherited.verbs[1], PathVerb::LineTo(1.0, 0.0));
        let FormulaPaint::Fixed(red) = &fixed.paint else {
            panic!("a color of its own stays");
        };
        assert_eq!(red.to_rgba_f32(), (1.0, 0.0, 0.0, 1.0));
        // The line is now the outline of a bar 0.1 em thick around y = 0.8.
        assert!(matches!(stroke.paint, FormulaPaint::Inherit));
        let bounds = crate::verbs_bounds(&stroke.verbs).unwrap();
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        assert!(near(bounds.1, 0.75) && near(bounds.3, 0.1), "{bounds:?}");
    }
}
