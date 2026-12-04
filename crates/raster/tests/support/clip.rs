//! The clipped scenes of feature 032, shared by the raster goldens and the PDF comparison.

use fairyflow_core::{
    Color, ColorRef, Coord, Element, ElementId, ElementKind, Group, Image, Placement, Ratio, Rect,
    Scene, SceneId, Segment, SegmentId, Stroke, Text, Transform,
};

fn c(v: i32) -> Coord {
    Coord::from_pixels(v)
}

fn r(v: f64) -> Ratio {
    Ratio::from_f64(v).unwrap()
}

/// Left, top, right and bottom.
fn clipped(left: f64, top: f64, right: f64, bottom: f64) -> Transform {
    Transform::identity().with_clip(r(left), r(top), r(right), r(bottom))
}

fn text(n: u64, at: (i32, i32), clip: Transform) -> Element {
    Element::new(
        ElementId::new("text", n),
        Placement::at(c(at.0), c(at.1)),
        ElementKind::Text(Text::new("Clipped words", text_style())),
    )
    .with_transform(clip)
}

fn rect(n: u64, at: (i32, i32), size: (i32, i32), stroke: Option<Stroke>) -> Element {
    let fill = Color::from_rgba8(60, 120, 220, 255);
    Element::new(
        ElementId::new("rect", n),
        Placement::at(c(at.0), c(at.1)),
        ElementKind::Rect(Rect::new(
            (c(size.0), c(size.1)),
            Some(ColorRef::from(fill)),
            stroke,
            c(0),
        )),
    )
}

fn text_style() -> fairyflow_core::TextStyle {
    fairyflow_core::TextStyle {
        font: "DejaVu Sans".to_string(),
        ..fairyflow_core::TextStyle::default()
    }
}

pub fn scene(elements: Vec<Element>) -> Scene {
    Scene::new(
        SceneId::parse("clip").unwrap(),
        "clip".to_string(),
        elements,
    )
    .with_segments(vec![Segment::new(SegmentId::new(1), None)])
}

/// Golden name and elements of each scene.
pub fn cases() -> Vec<(&'static str, Vec<Element>)> {
    let turned = Transform::new(r(1.5), r(1.5), Coord::from_pixels(20), r(1.0)).with_clip(
        r(0.0),
        r(0.0),
        r(0.5),
        r(0.0),
    );
    let image = Element::new(
        ElementId::new("img", 1),
        Placement::at(c(200), c(100)),
        ElementKind::Image(Image::new("gradient.png", Some(c(800)), Some(c(600)))),
    )
    .with_transform(clipped(0.3, 0.0, 0.0, 0.0));
    let child = rect(2, (0, 0), (600, 400), None).with_transform(clipped(0.5, 0.0, 0.0, 0.0));
    let sibling = rect(3, (0, 450), (600, 100), None);
    let group = Element::new(
        ElementId::new("group", 1),
        Placement::at(c(300), c(100)),
        ElementKind::Group(Group::default().with_size(Some(c(600)), Some(c(550)))),
    )
    .with_transform(clipped(0.0, 0.5, 0.0, 0.0))
    .with_children(vec![child, sibling]);
    // 0.01 of the box plus its stroke: the left edge of the stroke is cut, the others whole.
    let stroke = Stroke::solid(Color::from_rgba8(255, 200, 0, 255), c(40));
    let stroked =
        rect(1, (300, 200), (400, 300), Some(stroke)).with_transform(clipped(0.01, 0.0, 0.0, 0.0));
    let hidden = rect(1, (300, 200), (400, 300), None).with_transform(clipped(0.6, 0.0, 0.5, 0.0));
    vec![
        (
            "clip_text_right",
            vec![text(1, (200, 400), clipped(0.0, 0.0, 0.5, 0.0))],
        ),
        ("clip_text_turned", vec![text(1, (400, 400), turned)]),
        ("clip_image_left", vec![image]),
        ("clip_group_nested", vec![group]),
        ("clip_stroke_left", vec![stroked]),
        ("clip_empty", vec![hidden]),
    ]
}
