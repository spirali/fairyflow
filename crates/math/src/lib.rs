//! Typst math typesetting for FairyFlow (feature 031).
//!
//! The crate is native only. It holds Typst, which needs threads and brings a large dependency
//! tree, so `fairyflow-core`, `fairyflow-raster`, `fairyflow-package` and `fairyflow-player`
//! never depend on it (research R-02): raster defines the [`Typesetter`] trait, hosts that edit
//! or export set this implementation, and the player draws the drawings a package carries.
//!
//! A formula is compiled alone, in a world that has one math font and nothing else: no files,
//! packages or date, so the same source always gives the same drawing (research R-04).

use fairyflow_raster::formula::TOO_SLOW;
use fairyflow_raster::{LateResult, MathError, MathErrorKind, TypesetFormula, Typesetter};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;
use typst::diag::{FileError, FileResult, Severity};
use typst::foundations::{Bytes, Datetime};
use typst::layout::{Abs, Frame, FrameItem, Point, Transform};
use typst::syntax::{FileId, RootedPath, Source, SyntaxKind, SyntaxNode, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::visualize::Paint;
use typst::{Library, LibraryExt, World, WorldExt};
use typst_layout::PagedDocument;

/// The version of Typst that typesets, which packages record.
pub const TYPST_VERSION: &str = "0.15.1";

/// How long a caller waits for one formula.
const TYPESET_LIMIT: Duration = Duration::from_secs(2);
/// How many formulas that took too long may still be typesetting.
const MAX_ABANDONED: usize = 2;
/// Typst recurses over nested math, further than a thread's default stack goes.
const WORKER_STACK: usize = 16 * 1024 * 1024;
/// How many compilations Typst's own memo cache keeps results of (research R-08).
const MEMO_AGE: usize = 10;

/// The color `#010203` is what raster reads as "the element's own" (research R-06).
const PRELUDE: &str = "#set page(width: auto, height: auto, margin: 0pt, fill: none)\n\
    #set text(size: 100pt, fill: rgb(\"#010203\"))\n\
    #show math.equation: set text(font: \"New Computer Modern Math\")\n";
/// A box around a display equation keeps its layout and carries its baseline. The newline
/// before the end keeps a trailing comment from swallowing it (research R-03).
const PREFIX: &str = "#box[$ ";
const SUFFIX: &str = "\n$]";
/// The size, in points, the formula is typeset at: one em of what is reported.
const REFERENCE_SIZE: f64 = 100.0;

const FONT: &[u8] = include_bytes!("../assets/NewCMMath-Regular.otf");

const BUSY: &str = "Other formulas are still typesetting; try again in a moment";
const NO_FILES: &str = "Formulas can't read files or packages";

/// What every compilation shares.
struct Assets {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    font: Font,
    /// Typst keeps every file ID for good and has few, so all formulas use one.
    main: FileId,
}

fn assets() -> &'static Assets {
    static ASSETS: OnceLock<Assets> = OnceLock::new();
    ASSETS.get_or_init(|| {
        let font = Font::new(Bytes::new(FONT), 0).expect("the bundled font can be read");
        let path = VirtualPath::new("formula.typ").expect("a valid path");
        Assets {
            library: LazyHash::new(Library::builder().build()),
            book: LazyHash::new(FontBook::from_fonts([&font])),
            font,
            main: RootedPath::new(VirtualRoot::Project, path).intern(),
        }
    })
}

/// The sandbox one formula is compiled in.
struct MathWorld {
    source: Source,
}

impl World for MathWorld {
    fn library(&self) -> &LazyHash<Library> {
        &assets().library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &assets().book
    }

    fn main(&self) -> FileId {
        assets().main
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.source.id() {
            Ok(self.source.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }

    fn file(&self, _id: FileId) -> FileResult<Bytes> {
        Err(FileError::AccessDenied)
    }

    fn font(&self, index: usize) -> Option<Font> {
        (index == 0).then(|| assets().font.clone())
    }

    fn today(&self, _offset: Option<typst::foundations::Duration>) -> Option<Datetime> {
        None
    }
}

/// The first syntax error of `source` read as math: where it is, and what Typst says.
fn syntax_error(source: &str) -> Option<MathError> {
    let tree = typst::syntax::parse_math(source);
    let (errors, _) = tree.errors_and_warnings();
    let message = errors.first()?.message.to_string();
    // The tree has no positions yet, so the offset is the length of what comes before.
    let mut pending: Vec<&SyntaxNode> = vec![&tree];
    let mut offset = 0;
    while let Some(node) = pending.pop() {
        if node.kind() == SyntaxKind::Error {
            let end = offset + node.len();
            return Some(MathError::new(
                MathErrorKind::Syntax,
                message,
                source,
                offset,
                end,
            ));
        }
        if node.children().len() == 0 {
            offset += node.len();
        } else {
            pending.extend(node.children().rev());
        }
    }
    Some(MathError::new(MathErrorKind::Syntax, message, source, 0, 0))
}

/// The one box on the page, which holds the equation.
fn equation_box(page: &Frame) -> Option<&Frame> {
    page.items().find_map(|(_, item)| match item {
        FrameItem::Group(group) => Some(&group.frame),
        _ => None,
    })
}

/// The glyph a font gives for a character it lacks.
const MISSING_GLYPH: u16 = 0;
/// The box standing for it: its height, and how far in from the sides of its space it is, in
/// em and as a fraction of the space; and the width of its outline in em.
const MISSING_BOX: (f64, f64, f64) = (0.68, 0.12, 0.04);

/// Appends to `out` a hollow box for each character in `frame` that the font lacks. Typst
/// leaves room for one, but the math font's glyph for it is blank, so without this nothing
/// would show where it is missing. `to_page` maps the frame to the page.
fn missing_boxes(frame: &Frame, to_page: Transform, out: &mut String) {
    for (position, item) in frame.items() {
        let at = to_page.pre_concat(Transform::translate(position.x, position.y));
        match item {
            FrameItem::Group(group) => {
                missing_boxes(&group.frame, at.pre_concat(group.transform), out);
            }
            FrameItem::Text(text) => {
                let color = match &text.fill {
                    Paint::Solid(color) => color.to_hex().to_string(),
                    _ => "#010203".to_string(),
                };
                let (height, inset, line) = MISSING_BOX;
                let mut x = Abs::zero();
                for glyph in &text.glyphs {
                    let width = glyph.x_advance.at(text.size);
                    if glyph.id == MISSING_GLYPH {
                        let left = x + glyph.x_offset.at(text.size);
                        let (near, far) = (left + width * inset, left + width * (1.0 - inset));
                        let top = -(text.size * height);
                        let corners = [
                            (near, Abs::zero()),
                            (far, Abs::zero()),
                            (far, top),
                            (near, top),
                        ]
                        .map(|(x, y)| {
                            let p = Point::new(x, y).transform(at);
                            format!("{:.3} {:.3}", p.x.to_pt(), p.y.to_pt())
                        });
                        out.push_str(&format!(
                            "<path d=\"M {} Z\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{:.3}\"/>",
                            corners.join(" L "),
                            (text.size * line).to_pt(),
                        ));
                    }
                    x += width;
                }
            }
            _ => {}
        }
    }
}

/// Compiles a formula whose syntax has been checked.
fn compile(source: &str) -> Result<TypesetFormula, MathError> {
    let file = format!("{PRELUDE}{PREFIX}{source}{SUFFIX}");
    let start = PRELUDE.len() + PREFIX.len();
    let world = MathWorld {
        source: Source::new(assets().main, file),
    };
    let compiled = typst::compile::<PagedDocument>(&world).output;
    let document = compiled.map_err(|diagnostics| {
        let first = diagnostics
            .iter()
            .find(|d| d.severity == Severity::Error)
            .or_else(|| diagnostics.first());
        let message = first.map_or_else(String::new, |d| d.message.to_string());
        let range = first
            .and_then(|d| world.range(d.span))
            .filter(|r| r.start >= start && r.start <= start + source.len())
            .map_or((0, 0), |r| (r.start - start, r.end.saturating_sub(start)));
        // Reading is refused by the world; the words it comes back in are Typst's.
        let (kind, message) = if message.contains("access denied") {
            (MathErrorKind::NoFiles, NO_FILES.to_string())
        } else {
            (MathErrorKind::Typeset, message)
        };
        MathError::new(kind, message, source, range.0, range.1)
    })?;
    let page = document.pages().first();
    let frame = page.and_then(|page| equation_box(&page.frame));
    let (Some(page), Some(frame)) = (page, frame) else {
        return Err(MathError::new(
            MathErrorKind::Typeset,
            "The formula typeset to nothing",
            source,
            0,
            source.len(),
        ));
    };
    let mut svg = typst_svg::svg(page, &typst_svg::SvgOptions::default());
    let mut boxes = String::new();
    missing_boxes(&page.frame, Transform::identity(), &mut boxes);
    if let Some(end) = svg.rfind("</svg>") {
        svg.insert_str(end, &boxes);
    }
    Ok(TypesetFormula {
        svg,
        width: frame.width().to_pt() / REFERENCE_SIZE,
        height: frame.height().to_pt() / REFERENCE_SIZE,
        baseline: frame.baseline().to_pt() / REFERENCE_SIZE,
    })
}

type Outcome = Result<TypesetFormula, MathError>;

/// Where a worker's result goes.
enum Handoff {
    /// The caller is waiting.
    Waiting,
    Finished(Outcome),
    /// The caller has given up and left this to take the result.
    Abandoned(LateResult),
}

/// Holds workers back until a test lets them go.
type Gate = Arc<Mutex<Receiver<()>>>;

/// Typesets with Typst, waiting at most the time limit for each formula.
pub struct TypstTypesetter {
    limit: Duration,
    /// How many workers nobody waits for are still running.
    abandoned: Arc<AtomicUsize>,
    gate: Option<Gate>,
}

impl Default for TypstTypesetter {
    fn default() -> TypstTypesetter {
        TypstTypesetter::new()
    }
}

impl TypstTypesetter {
    pub fn new() -> TypstTypesetter {
        TypstTypesetter {
            limit: TYPESET_LIMIT,
            abandoned: Arc::default(),
            gate: None,
        }
    }

    /// A typesetter with another time limit, whose workers each wait for one message on `gate`
    /// before compiling (or for its sender to go). Tests make timeouts certain with it.
    #[doc(hidden)]
    pub fn with_gate(limit: Duration, gate: Receiver<()>) -> TypstTypesetter {
        TypstTypesetter {
            limit,
            gate: Some(Arc::new(Mutex::new(gate))),
            ..TypstTypesetter::new()
        }
    }
}

/// The typesetter every host of this process shares.
pub fn shared() -> Arc<TypstTypesetter> {
    static SHARED: OnceLock<Arc<TypstTypesetter>> = OnceLock::new();
    SHARED
        .get_or_init(|| Arc::new(TypstTypesetter::new()))
        .clone()
}

/// A problem with all of `source` that says nothing about the source itself.
fn whole(kind: MathErrorKind, message: &str, source: &str) -> MathError {
    MathError::new(kind, message, source, 0, source.len())
}

/// What a worker does: the whole of typesetting, which never unwinds out of it.
fn work(source: &str, gate: Option<&Gate>) -> Outcome {
    catch_unwind(AssertUnwindSafe(|| {
        if let Some(error) = syntax_error(source) {
            return Err(error);
        }
        if let Some(gate) = gate {
            // An error means the test dropped the sender: nothing holds the worker back.
            let _ = gate.lock().map(|gate| gate.recv());
        }
        let result = compile(source);
        comemo::evict(MEMO_AGE);
        result
    }))
    .unwrap_or_else(|_| {
        Err(whole(
            MathErrorKind::Typeset,
            "Typst failed while typesetting this formula",
            source,
        ))
    })
}

impl Typesetter for TypstTypesetter {
    fn typeset(&self, source: &str, late: LateResult) -> Outcome {
        if self.abandoned.load(Ordering::SeqCst) >= MAX_ABANDONED {
            return Err(whole(MathErrorKind::Busy, BUSY, source));
        }
        let handoff = Arc::new((Mutex::new(Handoff::Waiting), Condvar::new()));
        let worker = {
            let handoff = handoff.clone();
            let abandoned = self.abandoned.clone();
            let gate = self.gate.clone();
            let source = source.to_string();
            move || {
                let result = work(&source, gate.as_ref());
                let (state, done) = &*handoff;
                let mut state = state.lock().unwrap();
                match std::mem::replace(&mut *state, Handoff::Waiting) {
                    Handoff::Abandoned(late) => {
                        drop(state);
                        // Before `late`, so whoever it tells can typeset again.
                        abandoned.fetch_sub(1, Ordering::SeqCst);
                        late(result);
                    }
                    _ => {
                        *state = Handoff::Finished(result);
                        done.notify_one();
                    }
                }
            }
        };
        let started = std::thread::Builder::new()
            .name("typeset".to_string())
            .stack_size(WORKER_STACK)
            .spawn(worker);
        if started.is_err() {
            return Err(whole(MathErrorKind::Busy, BUSY, source));
        }
        let (state, done) = &*handoff;
        let (mut state, _) = done
            .wait_timeout_while(state.lock().unwrap(), self.limit, |state| {
                matches!(state, Handoff::Waiting)
            })
            .unwrap();
        match std::mem::replace(&mut *state, Handoff::Waiting) {
            Handoff::Finished(result) => result,
            _ => {
                self.abandoned.fetch_add(1, Ordering::SeqCst);
                *state = Handoff::Abandoned(late);
                Err(whole(MathErrorKind::TooSlow, TOO_SLOW, source))
            }
        }
    }
}
