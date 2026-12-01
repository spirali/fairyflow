//! A formula takes its color and size from its style, as text does (feature 031, US3).

mod support;

use fairyflow_core::format::{parse_scene, write_scene};
use fairyflow_core::style::theme_styles;
use fairyflow_core::{
    Color, ColorRef, Document, Element, ElementId, ElementKind, Math, NullMeasurer, NumberRef, Op,
    Placement, ResolvedKind, Settings, Style, StyleProps, Theme, evaluate,
};
use support::{px, scene};

fn blue() -> ColorRef {
    Color::from_rgba8(0x1f, 0x3a, 0x93, 255).into()
}

fn red() -> ColorRef {
    Color::from_rgba8(255, 0, 0, 255).into()
}

fn math(n: u64, style: Option<&str>) -> Element {
    Element::linked(
        ElementId::new("math", n),
        Placement::origin(),
        ElementKind::Math(Math::new("x", Default::default())),
        style.map(str::to_string),
        StyleProps::default(),
    )
}

fn document(elements: Vec<Element>) -> Document {
    let mut styles = theme_styles(Theme::Dark);
    let body = StyleProps {
        color: Some(blue()),
        size: Some(NumberRef::Literal(px(40))),
        // What a formula does not have raises no problem: the style serves text too.
        font: Some("DejaVu Sans".to_string()),
        weight: Some(700),
        ..StyleProps::default()
    };
    styles.push((
        "body".to_string(),
        Style {
            base: Some("text".to_string()),
            props: body,
        },
    ));
    let settings = Settings {
        styles,
        ..Settings::default()
    };
    Document::new(settings, vec![scene(elements)]).unwrap()
}

/// The color and size formula `n` is drawn in.
fn look(document: &Document, n: u64) -> (ColorRef, i32) {
    let resolved = evaluate(
        &document.scenes()[0],
        document.settings(),
        0,
        0.0,
        &NullMeasurer,
    );
    assert!(
        resolved.diagnostics.is_empty(),
        "{:?}",
        resolved.diagnostics
    );
    let found = resolved.get(&ElementId::new("math", n)).unwrap();
    let ResolvedKind::Math { math, .. } = &found.kind else {
        panic!("a formula");
    };
    let size = math.style.size.to_f64() as i32;
    (math.style.color.clone(), size)
}

#[test]
fn a_formula_follows_its_style_and_the_text_style_without_one() {
    let mut document = document(vec![
        math(1, None),
        math(2, Some("body")),
        math(3, Some("body")),
    ]);
    let text = document.settings().style("text").unwrap().props.clone();
    assert_eq!(
        look(&document, 1),
        (
            text.color.unwrap(),
            text.size.unwrap().literal().unwrap().to_f64() as i32
        )
    );
    assert_eq!(look(&document, 2), (blue(), 40));

    // A color of its own changes one element only.
    document
        .apply(Op::SetElementStyle {
            scene: document.scenes()[0].id().clone(),
            id: ElementId::new("math", 3),
            style: Some("body".to_string()),
            own: StyleProps {
                color: Some(red()),
                ..StyleProps::default()
            },
        })
        .unwrap();
    let mut settings = document.settings().clone();
    let body = settings.styles.iter_mut().find(|(n, _)| n == "body");
    body.unwrap().1.props.size = Some(NumberRef::Literal(px(64)));
    document.apply(Op::SetProjectSettings { settings }).unwrap();
    assert_eq!(look(&document, 2), (blue(), 64));
    assert_eq!(look(&document, 3), (red(), 64));

    // Only what is set on an element is written with it.
    let written = write_scene(&document.scenes()[0]);
    assert_eq!(written.matches("\"color\"").count(), 1);
    assert_eq!(written.matches("\"size\"").count(), 0);
}

#[test]
fn a_file_cannot_set_a_font_on_a_formula() {
    for member in [
        r#""font": "serif""#,
        r#""weight": 700"#,
        r#""italic": true"#,
    ] {
        let text = format!(
            r#"{{"schema_version": 9, "id": "abc", "elements": [
                {{"id": "math1", "kind": "math", "source": "x", "x": 0, "y": 0, {member}}}]}}"#
        );
        let name = member.split('"').nth(1).unwrap();
        let error = parse_scene("s", &text).unwrap_err().to_string();
        assert!(error.contains(&format!("a math has no {name}")), "{error}");
    }
}
