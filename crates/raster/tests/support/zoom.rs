//! The zoomed scenes of feature 036, shared by the raster goldens and the PDF comparison. Each
//! case is evaluated at its own moment: a cue point, or the midpoint of a move.

use fairyflow_core::{
    Color, ColorRef, Coord, Ease, Element, ElementId, ElementKind, Group, Image, Key, Placement,
    Property, Ratio, Rect, Scene, SceneId, Segment, SegmentId, Text, Transform, Value,
};

fn c(v: i32) -> Coord {
    Coord::from_pixels(v)
}

fn r(v: f64) -> Ratio {
    Ratio::from_f64(v).unwrap()
}

fn rect(n: u64, at: (i32, i32), size: (i32, i32), rgb: (u8, u8, u8)) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::at(c(at.0), c(at.1)),
        ElementKind::Rect(Rect::new(
            (c(size.0), c(size.1)),
            ColorRef::from(Color::from_rgba8(rgb.0, rgb.1, rgb.2, 255)),
            None,
            c(0),
        )),
    )
}

fn text(n: u64, at: (i32, i32), words: &str) -> Element {
    Element::new(
        ElementId::new("text", n),
        Placement::at(c(at.0), c(at.1)),
        ElementKind::Text(Text::new(
            words,
            fairyflow_core::TextStyle {
                font: "DejaVu Sans".to_string(),
                ..fairyflow_core::TextStyle::default()
            },
        )),
    )
}

/// A diagram: a backdrop filling the 600×400 box, a grid of tiles reaching past it, and a label.
fn diagram(first: u64) -> Vec<Element> {
    let mut children = vec![rect(first, (0, 0), (600, 400), (40, 44, 70))];
    let mut n = first + 1;
    for row in 0..3 {
        for column in 0..4 {
            let rgb = (60 + 50 * column as u8, 120, 220 - 40 * row as u8);
            children.push(rect(
                n,
                (40 + 160 * column, 30 + 130 * row),
                (120, 100),
                rgb,
            ));
            n += 1;
        }
    }
    children.push(text(first, (200, 170), "core"));
    children
}

fn zoom_group(n: u64, at: (i32, i32), group: Group, children: Vec<Element>) -> Element {
    Element::new(
        ElementId::new("group", n),
        Placement::at(c(at.0), c(at.1)),
        ElementKind::Group(group),
    )
    .with_children(children)
}

fn boxed(zoom: f64, focus: Option<(i32, i32)>) -> Group {
    Group::default()
        .with_size(Some(c(600)), Some(c(400)))
        .with_zoom(r(zoom))
        .with_focus(focus.map(|(x, y)| (c(x), c(y))))
}

pub fn scene(elements: Vec<Element>) -> Scene {
    Scene::new(
        SceneId::parse("zoom").unwrap(),
        "zoom".to_string(),
        elements,
    )
    .with_segments(vec![
        Segment::new(SegmentId::new(1), None),
        Segment::new(SegmentId::new(2), None),
    ])
}

fn key(segment: u64, at: u32, v: Value) -> Key {
    Key {
        seg: SegmentId::new(segment),
        at,
        v,
        ease: Ease::EaseInOut,
    }
}

fn point(x: i32, y: i32) -> Value {
    Value::Point(c(x), c(y))
}

/// A golden case: its name, its scene and the moment it is drawn at.
pub struct Case {
    pub name: &'static str,
    pub scene: Scene,
    pub segment: usize,
    pub t: f64,
}

fn at_rest(name: &'static str, elements: Vec<Element>) -> Case {
    Case {
        name,
        scene: scene(elements),
        segment: 0,
        t: 0.0,
    }
}

/// The zoom group cases.
pub fn cases() -> Vec<Case> {
    let title = || text(90, (40, 20), "Title stays");
    let zoomed = zoom_group(1, (180, 100), boxed(2.5, Some((420, 250))), diagram(10));
    let unclipped = zoom_group(
        1,
        (180, 100),
        boxed(2.5, Some((420, 250))).with_zoom_clip(false),
        diagram(10),
    );
    let inner = zoom_group(
        2,
        (300, 160),
        Group::default()
            .with_size(Some(c(200)), Some(c(150)))
            .with_zoom(r(2.0)),
        vec![
            rect(40, (0, 0), (200, 150), (200, 90, 60)),
            rect(41, (80, 60), (40, 30), (250, 230, 120)),
        ],
    );
    let mut outer_children = diagram(10);
    outer_children.push(inner);
    let nested = zoom_group(1, (180, 100), boxed(1.5, Some((400, 235))), outer_children);
    let trimmed = zoom_group(1, (180, 100), boxed(2.0, None), diagram(10))
        .with_transform(Transform::identity().with_clip(r(0.0), r(0.0), r(0.3), r(0.0)));
    // 1× onto the box centre, then 4× onto the bottom-right tile, keyed together.
    let coupled = zoom_group(1, (180, 100), boxed(1.0, None), diagram(10))
        .with_track(
            Property::Zoom,
            vec![
                key(2, 0, Value::Number(r(1.0))),
                key(2, 1000, Value::Number(r(4.0))),
            ],
        )
        .with_track(
            Property::Focus,
            vec![key(2, 0, point(300, 200)), key(2, 1000, point(580, 340))],
        );
    let picture = Element::new(
        ElementId::new("img", 1),
        Placement::at(c(100), c(80)),
        ElementKind::Image(Image::new("gradient.png", Some(c(400)), Some(c(300)))),
    );
    let image = zoom_group(1, (180, 100), boxed(4.0, Some((300, 230))), vec![picture]);
    // A segment transition (feature 034): Rec at the end of segment 2 keyed the zoom from 1×
    // at its start to 3× at its end; the focus is a plain value.
    let stepped = zoom_group(1, (180, 100), boxed(1.0, Some((120, 80))), diagram(10)).with_track(
        Property::Zoom,
        vec![
            key(1, 0, Value::Number(r(1.0))),
            key(2, 0, Value::Number(r(1.0))),
            key(2, 1000, Value::Number(r(3.0))),
        ],
    );
    let transition = scene(vec![title(), stepped]);
    // The slide camera (US3): 2× onto a point left of and above the slide centre, so the
    // title and the left of the diagram fill the slide.
    let slide_camera = fairyflow_core::SceneCamera {
        zoom: r(2.0),
        focus: Some((c(520), c(300))),
        ..Default::default()
    };
    let plain = zoom_group(1, (180, 100), boxed(1.0, None), diagram(10));
    let slide = scene(vec![title(), plain]).with_camera(slide_camera.clone());
    let both = scene(vec![
        title(),
        zoom_group(1, (180, 100), boxed(2.5, Some((420, 250))), diagram(10)),
    ])
    .with_camera(slide_camera);
    vec![
        at_rest("zoom_group", vec![title(), zoomed]),
        at_rest("zoom_group_unclipped", vec![title(), unclipped]),
        at_rest("zoom_nested", vec![title(), nested]),
        at_rest("zoom_trim_right", vec![title(), trimmed]),
        Case {
            name: "zoom_coupled_mid",
            scene: scene(vec![title(), coupled]),
            segment: 1,
            t: 500.0,
        },
        at_rest("zoom_image", vec![image]),
        Case {
            name: "zoom_transition_mid",
            scene: transition,
            segment: 1,
            t: 500.0,
        },
        Case {
            name: "zoom_slide_camera",
            scene: slide,
            segment: 0,
            t: 0.0,
        },
        Case {
            name: "zoom_slide_and_group",
            scene: both,
            segment: 0,
            t: 0.0,
        },
    ]
}
