//! One scene with every kind of gradient fill (feature 033), shared by the raster golden image
//! and the PDF comparison. One pixel of it is one slide pixel.

use fairyflow_core::{
    Color, ColorRef, Coord, Element, ElementId, ElementKind, Ellipse, Gradient, GradientStop, Node,
    Path, Placement, Ratio, Rect, Scene, SceneId, Settings, Shape, Transform,
};

fn c(v: i32) -> Coord {
    Coord::from_pixels(v)
}

pub fn settings() -> Settings {
    Settings {
        resolution: (960, 540),
        ..Settings::default()
    }
}

pub fn gradient(angle: f64, stops: &[(f64, &str)]) -> Gradient {
    Gradient {
        angle: Ratio::from_f64(angle).unwrap(),
        stops: stops
            .iter()
            .map(|(pos, color)| GradientStop {
                pos: Ratio::from_f64(*pos).unwrap(),
                color: ColorRef::parse(color).unwrap(),
            })
            .collect(),
    }
}

fn red_to_blue(angle: f64) -> Gradient {
    gradient(angle, &[(0.0, "#ff0000"), (1.0, "#0000ff")])
}

fn at(prefix: &str, n: u64, (x, y): (i32, i32), kind: ElementKind) -> Element {
    Element::new(ElementId::new(prefix, n), Placement::at(c(x), c(y)), kind)
}

pub fn rect(
    n: u64,
    origin: (i32, i32),
    (w, h): (i32, i32),
    fill: impl Into<Option<fairyflow_core::Paint>>,
) -> Element {
    at(
        "rect",
        n,
        origin,
        ElementKind::Rect(Rect::new((c(w), c(h)), fill, None, Coord::ZERO)),
    )
}

/// The rectangles' boxes, for sampling: `(x, y, w, h)`.
pub const RECT_0: (i32, i32, i32, i32) = (40, 30, 200, 120);
pub const RECT_90: (i32, i32, i32, i32) = (280, 30, 200, 120);
pub const RECT_135: (i32, i32, i32, i32) = (520, 30, 200, 120);
pub const ELLIPSE_90: (i32, i32, i32, i32) = (760, 30, 160, 120);
/// The curved path's placement; its curve spans x 0..200 and y -45..100 from there.
pub const PATH_90: (i32, i32) = (40, 240);
pub const SHARP: (i32, i32, i32, i32) = (280, 200, 200, 120);
pub const FADE: (i32, i32, i32, i32) = (520, 200, 200, 120);
pub const ROTATED: (i32, i32, i32, i32) = (760, 220, 160, 100);

pub fn scene() -> Scene {
    let box_of = |(x, y, w, h): (i32, i32, i32, i32)| ((x, y), (w, h));
    let (o, s) = box_of(ELLIPSE_90);
    let ellipse = at(
        "ellipse",
        1,
        o,
        ElementKind::Ellipse(Ellipse::new((c(s.0), c(s.1)), red_to_blue(90.0), None)),
    );
    // Its handles reach above the curve, so a control-point box would be taller.
    let curve = Shape::new(
        vec![
            Node::corner(c(0), c(100)),
            Node::new((c(0), c(0)), None, Some((c(60), c(-60))), false),
            Node::new((c(200), c(0)), Some((c(-60), c(-60))), None, false),
            Node::corner(c(200), c(100)),
        ],
        true,
    );
    let path = at(
        "path",
        1,
        PATH_90,
        ElementKind::Path(Path::new(curve, red_to_blue(90.0), None)),
    );
    let sharp = gradient(
        90.0,
        &[
            (0.0, "#000000"),
            (0.3, "#000000"),
            (0.3, "#ffffff"),
            (1.0, "#ffffff"),
        ],
    );
    let fade = gradient(90.0, &[(0.0, "#ff0000"), (1.0, "#ff000000")]);
    let (o, s) = box_of(ROTATED);
    let rotated = rect(9, o, s, red_to_blue(90.0)).with_transform(Transform::new(
        Ratio::ONE,
        Ratio::ONE,
        c(30),
        Ratio::ONE,
    ));
    let (o0, s0) = box_of(RECT_0);
    let (o90, s90) = box_of(RECT_90);
    let (o135, s135) = box_of(RECT_135);
    let (osh, ssh) = box_of(SHARP);
    let (ofa, sfa) = box_of(FADE);
    Scene::new(
        SceneId::parse("gradients").unwrap(),
        "gradients".to_string(),
        vec![
            rect(1, o0, s0, red_to_blue(0.0)),
            rect(2, o90, s90, red_to_blue(90.0)),
            rect(3, o135, s135, red_to_blue(135.0)),
            ellipse,
            path,
            rect(5, osh, ssh, sharp),
            // A contrasting rectangle shows through the transparent end.
            rect(6, ofa, sfa, Color::from_rgba8(255, 255, 0, 255)),
            rect(7, ofa, sfa, fade),
            rotated,
        ],
    )
}

/// The animated pair's boxes: a solid key blending into a gradient key, and a sharp edge
/// sweeping from the left side to the right. Drawn at `ANIMATED_MS`, half way.
pub const BLEND: (i32, i32, i32, i32) = (40, 60, 400, 200);
pub const SWEEP: (i32, i32, i32, i32) = (520, 60, 400, 200);
pub const ANIMATED_MS: f64 = 500.0;

pub fn animated_scene() -> Scene {
    use fairyflow_core::{Ease, Key, Property, SegmentId, Value};
    use std::sync::Arc;
    let key = |at: u32, v: Value| Key {
        seg: SegmentId::new(1),
        at,
        v,
        ease: Ease::Linear,
    };
    let linear = |g: Gradient| Value::Linear(Arc::new(g));
    let (x, y, w, h) = BLEND;
    let blend = rect(1, (x, y), (w, h), Color::from_rgba8(255, 0, 0, 255)).with_track(
        Property::Fill,
        vec![
            key(0, Value::Color(Color::from_rgba8(255, 0, 0, 255).into())),
            key(
                1000,
                linear(gradient(90.0, &[(0.0, "#0000ff"), (1.0, "#ffffff")])),
            ),
        ],
    );
    let edge = |at: f64| gradient(90.0, &[(at, "#000000"), (at, "#ffffff")]);
    let (x, y, w, h) = SWEEP;
    let sweep = rect(2, (x, y), (w, h), edge(0.0)).with_track(
        Property::Fill,
        vec![key(0, linear(edge(0.0))), key(1000, linear(edge(1.0)))],
    );
    Scene::new(
        SceneId::parse("animated").unwrap(),
        "animated".to_string(),
        vec![blend, sweep],
    )
}
