//! The exported PDF: one page per stop, text that can be searched, vector graphics, and pages
//! that look as the editor's frames (feature 014, US4; FR-029, FR-030, FR-034, FR-036, SC-006).

#[path = "../../export/tests/support/mod.rs"]
mod support;

use fairyflow_core::{Calls, NoCalls, evaluate_with, stops};
use fairyflow_export::{ExportReport, Request, export_pdf};
use fairyflow_raster::RenderContext;
use hayro::hayro_interpret::font::GlyphRun;
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, interpret_page,
};
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::{Affine, BezPath, Rect};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use std::sync::Arc;
use support::{Project, Wave};
use tiny_skia::Pixmap;

fn export(project: &Project, calls: &dyn Calls) -> (ExportReport, Vec<u8>) {
    let document = project.document();
    let report = export_pdf(&Request {
        document: &document,
        root: &project.root,
        target: None,
        calls,
        stale: &[],
        interrupted: &|| false,
        system_fonts: true,
    })
    .unwrap();
    let bytes = std::fs::read(&report.path).unwrap();
    (report, bytes)
}

fn load(bytes: &[u8]) -> Pdf {
    Pdf::new(Arc::new(bytes.to_vec())).unwrap()
}

/// What a page holds: its text, and how many bitmaps and paths it draws.
#[derive(Default)]
struct Content {
    text: String,
    images: usize,
    paths: usize,
}

impl<'a> Device<'a> for Content {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {
        self.paths += 1;
    }
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, _: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            match glyph.as_unicode() {
                Some(BfString::Char(c)) => self.text.push(c),
                Some(BfString::String(s)) => self.text.push_str(&s),
                None => {}
            }
        }
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {
        self.images += 1;
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

fn content(pdf: &Pdf, page: usize) -> Content {
    let page = &pdf.pages()[page];
    let cache = InterpreterCache::new();
    let mut context = Context::new(
        Affine::IDENTITY,
        Rect::new(0.0, 0.0, 1920.0, 1080.0),
        &cache,
        page.xref(),
        InterpreterSettings::default(),
    );
    let mut found = Content::default();
    interpret_page(page, &mut context, &mut found);
    found
}

fn rasterized(pdf: &Pdf, page: usize) -> Pixmap {
    let cache = RenderCache::new();
    let drawn = hayro::render(
        &pdf.pages()[page],
        &cache,
        &InterpreterSettings::default(),
        &RenderSettings {
            hinting: false,
            ..RenderSettings::default()
        },
        &PixmapSettings {
            bg_color: WHITE,
            ..PixmapSettings::default()
        },
    );
    let size = tiny_skia::IntSize::from_wh(u32::from(drawn.width()), u32::from(drawn.height()));
    Pixmap::from_vec(drawn.data_as_u8_slice().to_vec(), size.unwrap()).unwrap()
}

/// How different two frames are: the mean difference of a color level, and the share of
/// pixels that differ by more than anti-aliasing and rounding explain.
fn difference(a: &Pixmap, b: &Pixmap) -> (f64, f64) {
    assert_eq!((a.width(), a.height()), (b.width(), b.height()));
    let mut total = 0u64;
    let mut far = 0usize;
    for (x, y) in a
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.data().as_chunks::<4>().0)
    {
        let most = (0..3).map(|i| x[i].abs_diff(y[i])).max().unwrap();
        total += (0..3).map(|i| u64::from(x[i].abs_diff(y[i]))).sum::<u64>();
        far += usize::from(most > 40);
    }
    let pixels = (a.width() * a.height()) as f64;
    (total as f64 / (pixels * 3.0), far as f64 / pixels)
}

/// The editor's frames of every stop, drawn with the host answering function calls.
fn editor_frames(project: &Project, calls: &dyn Calls) -> Vec<Pixmap> {
    let document = project.document();
    let (context, _) = RenderContext::for_project(&project.root, &document.settings().fonts, true);
    stops(&document)
        .iter()
        .map(|stop| {
            let scene = &document.scenes()[stop.scene];
            let resolved = evaluate_with(
                scene,
                document.settings(),
                stop.segment,
                stop.ms,
                &context,
                calls,
                &document.place_for(scene),
                false,
            );
            fairyflow_raster::render(&context, &resolved, document.settings(), 1920, None)
        })
        .collect()
}

fn assert_pages_match(project: &Project, calls: &dyn Calls, pdf: &Pdf, name: &str) {
    for (number, wanted) in editor_frames(project, calls).iter().enumerate() {
        let page = rasterized(pdf, number);
        if let Some(folder) = std::env::var_os("FAIRYFLOW_SHOW") {
            let folder = std::path::Path::new(&folder);
            page.save_png(folder.join(format!("{name}_pdf{}.png", number + 1)))
                .unwrap();
            wanted
                .save_png(folder.join(format!("{name}_editor{}.png", number + 1)))
                .unwrap();
        }
        let (mean, far) = difference(&page, wanted);
        assert!(
            mean < 0.6 && far < 0.004,
            "{name} page {}: mean difference {mean:.3}, share of different pixels {far:.5}",
            number + 1
        );
    }
}

#[test]
fn the_talk_has_one_page_for_each_stop_at_the_slides_size() {
    let project = Project::talk();
    let (report, bytes) = export(&project, &NoCalls);
    assert_eq!(report.path, project.root.join("export/export_talk.pdf"));
    assert_eq!((report.stops, report.scenes), (9, 3));
    let pdf = load(&bytes);
    assert_eq!(pdf.pages().len(), 9);
    for page in pdf.pages().iter() {
        assert_eq!(page.render_dimensions(), (1920.0, 1080.0));
    }
}

#[test]
fn the_text_can_be_searched() {
    let project = Project::talk();
    let pdf = load(&export(&project, &NoCalls).1);
    for page in 0..4 {
        assert!(
            content(&pdf, page).text.contains("Export and play"),
            "page {page}"
        );
    }
    // The code scene's pages, once the code has faded in: it starts invisible.
    for page in 5..7 {
        let text = content(&pdf, page).text;
        for wanted in ["Příliš žluťoučký kůň", "def area(w, h):", "\u{27ff}"] {
            assert!(text.contains(wanted), "page {page}: {text:?}");
        }
    }
}

#[test]
fn identical_stops_still_give_two_pages() {
    let project = Project::talk();
    // A second, empty segment: its end looks as the one before.
    project.edit(
        "scenes/outro.json",
        "\"elements\":",
        "\"segments\": [\n    { \"id\": \"s1\", \"cue\": \"again\" },\n    { \"id\": \"s2\" }\n  ],\n  \"elements\":",
    );
    let (report, bytes) = export(&project, &NoCalls);
    assert_eq!(report.stops, 10);
    let pdf = load(&bytes);
    assert_eq!(pdf.pages().len(), 10);
    assert!(rasterized(&pdf, 8).data() == rasterized(&pdf, 9).data());
}

#[test]
fn pages_look_as_the_editors_frames() {
    let project = Project::talk();
    let pdf = load(&export(&project, &NoCalls).1);
    assert_pages_match(&project, &NoCalls, &pdf, "talk");
}

#[test]
fn an_svg_image_stays_vector_graphics() {
    let project = Project::talk();
    // Only the logo, twice: its one bitmap is the photo the SVG links to.
    project.edit(
        "scenes/outro.json",
        "\"assets/drawing1.kra\"",
        "\"../export_talk_shared/logo.svg\"",
    );
    let pdf = load(&export(&project, &NoCalls).1);
    let found = content(&pdf, 8);
    // Three drawings of the logo, each with one bitmap inside, its shapes as paths and its
    // word as text.
    assert_eq!(found.images, 3);
    assert!(found.paths >= 6, "{}", found.paths);
    assert_eq!(found.text.matches("logo").count(), 3, "{:?}", found.text);
}

#[test]
fn baked_and_presentation_values_are_shown_at_each_stop() {
    let project = Project::extras();
    let host = Wave::default();
    let (report, bytes) = export(&project, &host);
    assert_eq!(report.stops, 5);
    assert!(report.calls > 0);
    let pdf = load(&bytes);
    assert_eq!(pdf.pages().len(), 5);
    // The pages match the editor with the live function: the dot at the baked height at the end
    // of the first segment, and the bar growing with the talk.
    assert_pages_match(&project, &host, &pdf, "extras");
    let bar = |page: usize| {
        let drawn = rasterized(&pdf, page);
        (0..1920)
            .filter(|x| {
                let p = drawn.pixel(*x, 920).unwrap();
                (p.red(), p.green(), p.blue()) == (150, 138, 224)
            })
            .count()
    };
    // Progress is 0 through the talk's first step, then moves by half for each of the two
    // steps that only wait: empty on the first page and full on the last.
    let widths: Vec<usize> = (0..5).map(bar).collect();
    assert_eq!(widths, [0, 0, 800, 1600, 1600]);
}
