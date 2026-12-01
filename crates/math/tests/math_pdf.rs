//! In PDF a formula is vector shapes, never pixels (feature 031, FR-008, SC-002).

mod support;

use hayro::hayro_interpret::font::GlyphRun;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, interpret_page,
};
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::{Affine, BezPath, Rect, Shape};
use std::sync::Arc;
use support::{Project, context, math, resolve};

/// What a page draws: the boxes of its filled paths, and how many bitmaps and glyph runs.
#[derive(Default)]
struct Content {
    paths: Vec<Rect>,
    images: usize,
    text: usize,
}

impl<'a> Device<'a> for Content {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, _: &DrawMode) {
        self.paths
            .push(props.transform.transform_rect_bbox(path.bounding_box()));
    }
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_glyph_run(&mut self, _: &GlyphRun<'_, 'a>, _: DrawProps<'a>, _: &DrawMode) {
        self.text += 1;
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {
        self.images += 1;
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

#[test]
fn a_formula_is_filled_paths_in_the_pdf() {
    let source = "x = (-b plus.minus sqrt(b^2 - 4 a c)) / (2 a)";
    let project = Project::new("", &[vec![math(1, source, (100, 200), 96)]]);
    let document = project.document();
    let context = context();
    let resolved = resolve(&context, &document, &document.scenes()[0]);
    let scene = fairyflow_raster::display_scene(&context, &resolved, document.settings());
    let bytes = fairyflow_pdf::render_pdf(&[scene], &context, (1280.0, 720.0)).unwrap();

    let pdf = Pdf::new(Arc::new(bytes)).unwrap();
    let page = &pdf.pages()[0];
    let cache = InterpreterCache::new();
    let mut interpreter = Context::new(
        Affine::IDENTITY,
        Rect::new(0.0, 0.0, 1280.0, 720.0),
        &cache,
        page.xref(),
        InterpreterSettings::default(),
    );
    let mut found = Content::default();
    interpret_page(page, &mut interpreter, &mut found);

    assert_eq!((found.images, found.text), (0, 0));
    // Everything but the slide's background lies in the formula's box: a path for each glyph
    // and bar.
    let bounds = resolved.elements[0].bounds;
    // A PDF measures up from the foot of the page.
    let (top, foot) = (720.0 - bounds.y - bounds.h, 720.0 - bounds.y);
    let area = Rect::new(bounds.x, top, bounds.x + bounds.w, foot).inflate(2.0, 2.0);
    let inside = |r: &&Rect| r.width() < 1000.0 && area.contains(r.center());
    let formula = found.paths.iter().filter(inside).count();
    let drawing = context.formula(source);
    assert_eq!(
        formula,
        drawing.as_ref().as_ref().unwrap().drawing.paths.len()
    );
    assert!(formula > 10, "{formula}");
}
