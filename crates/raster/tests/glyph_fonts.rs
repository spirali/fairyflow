//! The faces text is laid out with, and a context built from them alone (feature 014, R-06,
//! R-07).

use fairyflow_core::FontSettings;
use fairyflow_raster::{Color, Paint, TextAlign};
use fairyflow_raster::{
    Inheritable, LaidOutText, RenderContext, TextChild, TextSpan, TextStyle, layout_text,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

fn span(text: &str, font: &str, weight: f64) -> TextChild {
    TextChild::Span(TextSpan {
        id: 0,
        text: Arc::new(text.to_string()),
        text_style: TextStyle {
            fill_color: Inheritable::Own(Paint::Solid(Color::from_rgba8(0, 0, 0, 255))),
            stroke_color: Inheritable::Own(Color::from_rgba8(0, 0, 0, 0)),
            stroke_width: Inheritable::Own(0.0),
            alpha: Inheritable::Own(1.0),
            font_family: Inheritable::Own(Arc::new(font.to_string())),
            font_size: Inheritable::Own(32.0),
            font_weight: Inheritable::Own(weight),
            italic: Inheritable::Own(false),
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
    })
}

/// Two families, a generic one, Czech diacritics and a symbol the monospaced font lacks.
fn lines() -> Vec<TextChild> {
    vec![
        span("Příliš žluťoučký kůň", "DejaVu Sans", 700.0),
        span("let x = 1  \u{27ff}", "monospace", 400.0),
    ]
}

/// A context with the system's fonts, for fallbacks, and `monospace` aliased.
fn system_context() -> RenderContext {
    let fonts = FontSettings {
        paths: vec!["fonts".to_string()],
        aliases: BTreeMap::from([("monospace".to_string(), "DejaVu Sans Mono".to_string())]),
    };
    let (context, unresolved) = RenderContext::for_project(&fixtures(), &fonts, true);
    assert!(unresolved.is_empty());
    context
}

fn lay_out(context: &RenderContext) -> LaidOutText {
    layout_text(context, &lines(), None, TextAlign::Left)
}

/// A glyph's number and place, in bits so layouts compare exactly.
type Glyph = (u16, u32, u32);

/// What a layout looks like: sizes and each glyph's number and place.
fn shape(laid_out: &LaidOutText) -> Vec<(u32, u32, Vec<Glyph>)> {
    laid_out
        .lines
        .iter()
        .map(|line| {
            let glyphs = line
                .glyphs
                .iter()
                .map(|g| (g.glyph_id, g.x.to_bits(), g.baseline_y.to_bits()))
                .collect();
            (line.width.to_bits(), line.height.to_bits(), glyphs)
        })
        .collect()
}

#[test]
fn glyphs_know_their_number_and_face_and_lines_list_their_faces() {
    let context = system_context();
    let laid_out = lay_out(&context);
    let first = &laid_out.lines[0];
    let second = &laid_out.lines[1];
    assert!(first.glyphs.iter().all(|g| g.glyph_id != 0));
    assert_eq!(first.fonts, [first.glyphs[0].font]);
    assert!(second.fonts.len() >= 2, "the symbol needs another face");
    assert_eq!(second.fonts[0], second.glyphs[0].font);
    assert_eq!(second.fonts[1], second.glyphs.last().unwrap().font);
    assert_ne!(second.fonts[0], first.fonts[0]);
    for glyph in &second.glyphs {
        assert!(second.fonts.contains(&glyph.font));
        assert!(context.font_data(glyph.font).is_some());
    }
}

#[test]
fn nothing_is_recorded_while_the_recorder_is_off() {
    let context = system_context();
    lay_out(&context);
    assert!(context.recorded_fonts().is_empty());
}

#[test]
fn the_recorder_reports_each_face_once_with_its_data() {
    let context = system_context();
    // Cached lines are recorded too.
    lay_out(&context);
    context.record_fonts(true);
    lay_out(&context);
    lay_out(&context);
    let fonts = context.recorded_fonts();
    let families: Vec<&str> = fonts.iter().map(|f| f.family.as_str()).collect();
    assert!(families.contains(&"DejaVu Sans Mono"), "{families:?}");
    assert!(families.contains(&"DejaVu Sans"), "{families:?}");
    // The bold face of the first line and the fallback for the symbol.
    assert!(fonts.len() >= 3, "{families:?}");
    for (i, font) in fonts.iter().enumerate() {
        assert!(!font.data.is_empty());
        assert!(
            fonts[..i]
                .iter()
                .all(|o| (o.index, &o.data) != (font.index, &font.data)),
            "{} is listed twice",
            font.family
        );
    }
}

#[test]
fn the_resolution_names_the_aliased_family_and_the_fallback() {
    let context = system_context();
    context.record_fonts(true);
    lay_out(&context);
    let (generics, fallbacks) = context.recorded_resolution();
    assert_eq!(generics["monospace"], "DejaVu Sans Mono");
    assert_eq!(generics.len(), 1);
    let (script, locale, families) = &fallbacks[0];
    // A symbol takes the script of the text around it.
    assert_eq!(script, "Latn");
    assert_eq!(locale, &None);
    assert!(!families.contains(&"DejaVu Sans Mono".to_string()));
}

#[test]
fn the_recorded_faces_alone_lay_the_text_out_the_same() {
    let context = system_context();
    context.record_fonts(true);
    let wanted = shape(&lay_out(&context));
    let (generics, fallbacks) = context.recorded_resolution();
    let fonts: Vec<(Vec<u8>, u32)> = context
        .recorded_fonts()
        .iter()
        .map(|f| (f.data.to_vec(), f.index))
        .collect();
    let embedded = RenderContext::from_embedded(&fonts, &generics, &fallbacks);
    assert_eq!(shape(&lay_out(&embedded)), wanted);
    for name in ["DejaVu Sans", "monospace"] {
        assert!(embedded.has_family(name));
    }
    // No system fonts: only the families that were embedded exist.
    assert!(!embedded.has_family("DejaVu Serif"));
}

#[test]
fn a_family_whose_every_character_fell_back_is_still_embedded() {
    let context = system_context();
    context.record_fonts(true);
    // The monospaced font has no glyph for this, so none of it is set in the asked font.
    layout_text(
        &context,
        &[span("\u{27ff}", "DejaVu Sans Mono", 400.0)],
        None,
        TextAlign::Left,
    );
    assert!(
        context
            .recorded_fonts()
            .iter()
            .any(|f| f.family == "DejaVu Sans Mono")
    );
}
