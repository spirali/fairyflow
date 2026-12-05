//! A rectangle, an ellipse, a dashed connector, an arrow and a text, each using a named style
//! with one property set on the element (feature 028), shared by the raster golden image and the
//! PDF comparison. One pixel of it is one slide pixel.

use fairyflow_core::path_end::{PathEnd, straight_body};
use fairyflow_core::{
    Color, Coord, DashRef, Element, ElementId, ElementKind, Ellipse, Head, HeadStyle, NumberRef,
    Path, Placement, Ratio, Rect, Scene, SceneId, Settings, Stroke, Style, StyleProps, Text,
    TextStyle,
};
use fairyflow_core::{ColorRef, ConstValue, Fill};

fn c(v: i32) -> Coord {
    Coord::from_pixels(v)
}

fn n(v: i32) -> Option<NumberRef> {
    Some(NumberRef::Literal(c(v)))
}

fn named(name: &str) -> Option<ColorRef> {
    Some(ColorRef::Named(name.to_string()))
}

pub fn settings() -> Settings {
    let mut settings = Settings {
        resolution: (960, 540),
        constants: vec![
            (
                "accent".to_string(),
                ConstValue::Color(Color::from_rgba8(255, 255, 255, 255)),
            ),
            (
                "thick".to_string(),
                ConstValue::Number(Ratio::from_f64(6.0).unwrap()),
            ),
            ("dashes".to_string(), ConstValue::Dash(vec![c(24), c(10)])),
        ],
        ..Settings::default()
    };
    let outline = StyleProps {
        stroke_color: named("accent"),
        stroke_width: Some(NumberRef::Named("thick".to_string())),
        ..StyleProps::default()
    };
    let card = StyleProps {
        fill: Some(Fill::None),
        corner_radius: n(8),
        ..outline.clone()
    };
    let connector = StyleProps {
        dash: Some(DashRef::Named("dashes".to_string())),
        ..outline.clone()
    };
    let title = StyleProps {
        font: Some("DejaVu Sans".to_string()),
        size: n(64),
        weight: Some(700),
        color: named("accent"),
        ..StyleProps::default()
    };
    settings.styles.extend([
        ("card".to_string(), Style::new(card)),
        ("connector".to_string(), Style::new(connector)),
        (
            "ring".to_string(),
            // Takes the outline from `card`, whatever the element's kind.
            Style {
                base: Some("card".to_string()),
                props: StyleProps::default(),
            },
        ),
        (
            "pointer".to_string(),
            Style {
                base: Some("connector".to_string()),
                props: StyleProps {
                    dash: Some(DashRef::Literal(Vec::new())),
                    end_head_size: n(40),
                    ..StyleProps::default()
                },
            },
        ),
        ("title".to_string(), Style::new(title)),
    ]);
    settings
}

fn element(
    prefix: &str,
    (x, y): (i32, i32),
    kind: ElementKind,
    style: &str,
    own: StyleProps,
) -> Element {
    Element::linked(
        ElementId::new(prefix, 1),
        Placement::at(c(x), c(y)),
        kind,
        Some(style.to_string()),
        own,
    )
}

pub fn scene() -> Scene {
    let no_color = None::<fairyflow_core::Paint>;
    let rect = ElementKind::Rect(Rect::new((c(260), c(160)), no_color.clone(), None, c(0)));
    let ellipse = ElementKind::Ellipse(Ellipse::new((c(260), c(160)), no_color, None));
    let blank = Stroke::solid(Color::from_rgba8(0, 0, 0, 255), c(1));
    let line = ElementKind::Path(Path::line((c(840), c(0)), blank.clone()));
    let arrow = ElementKind::Path(Path::arrow(
        PathEnd::at(c(900), c(380)),
        straight_body(),
        blank,
        Head::none(),
        Head::none(),
    ));
    let text = ElementKind::Text(Text::new("One style, one override", TextStyle::default()));
    let elements = vec![
        element(
            "rect",
            (60, 40),
            rect,
            "card",
            StyleProps {
                corner_radius: n(48),
                ..StyleProps::default()
            },
        ),
        element(
            "ellipse",
            (400, 40),
            ellipse,
            "ring",
            StyleProps {
                stroke_width: n(12),
                ..StyleProps::default()
            },
        ),
        element(
            "path",
            (60, 270),
            line,
            "connector",
            StyleProps {
                dash_offset: n(12),
                ..StyleProps::default()
            },
        ),
        Element::linked(
            ElementId::new("path", 2),
            Placement::at(c(60), c(340)),
            arrow,
            Some("pointer".to_string()),
            StyleProps {
                start_head: Some(HeadStyle::Dot),
                ..StyleProps::default()
            },
        ),
        element(
            "text",
            (60, 420),
            text,
            "title",
            StyleProps {
                italic: Some(true),
                ..StyleProps::default()
            },
        ),
    ];
    Scene::new(
        SceneId::parse("styled").unwrap(),
        "styled".to_string(),
        elements,
    )
    .with_appearance(&settings())
}
