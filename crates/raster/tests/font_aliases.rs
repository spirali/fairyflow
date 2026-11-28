//! Generic family aliases from `[fonts]` (feature 015, US4, R-12).

use fairyflow_core::eval::Measurer;
use fairyflow_core::{FontSettings, Settings, Text, TextStyle};
use fairyflow_raster::RenderContext;
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

fn width(context: &RenderContext, font: &str) -> f64 {
    let text = Text::new(
        "Hello, aliases",
        TextStyle {
            font: font.to_string(),
            ..TextStyle::default()
        },
    );
    context.text(&text, &Settings::default()).w
}

fn context_with(aliases: &[(&str, &str)]) -> (RenderContext, Vec<(String, String)>) {
    let fonts = FontSettings {
        paths: vec!["fonts".to_string()],
        aliases: aliases
            .iter()
            .map(|(g, f)| (g.to_string(), f.to_string()))
            .collect(),
    };
    RenderContext::for_project(&fixtures(), &fonts, false)
}

#[test]
fn a_generic_family_renders_in_its_aliased_font() {
    let (mono, unresolved) = context_with(&[("monospace", "DejaVu Sans Mono")]);
    assert!(unresolved.is_empty());
    assert_eq!(width(&mono, "monospace"), width(&mono, "DejaVu Sans Mono"));

    let (sans, _) = context_with(&[("monospace", "DejaVu Sans")]);
    assert_eq!(width(&sans, "monospace"), width(&sans, "DejaVu Sans"));
    assert_ne!(
        width(&sans, "monospace"),
        width(&mono, "monospace"),
        "the alias decides"
    );
}

#[test]
fn an_alias_to_a_missing_font_is_reported() {
    let (_, unresolved) = context_with(&[("monospace", "Missing Font")]);
    assert_eq!(
        unresolved,
        [("monospace".to_string(), "Missing Font".to_string())]
    );
}
