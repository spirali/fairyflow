//! One scene with every kind of dashed outline (feature 027), shared by the raster golden
//! image and the PDF comparison. One pixel of it is one slide pixel.

use fairyflow_core::path_end::{Head, PathEnd, straight_body};
use fairyflow_core::{
    Color, Coord, Element, ElementId, ElementKind, Ellipse, LineCap, Node, Path, Placement, Rect,
    Scene, SceneId, Settings, Shape, Stroke,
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

fn stroke(width: i32, dash: &[i32], line_cap: LineCap) -> Stroke {
    Stroke {
        dash: dash.iter().map(|d| c(*d)).collect(),
        line_cap,
        ..Stroke::solid(Color::from_rgba8(255, 255, 255, 255), c(width))
    }
}

fn dashed(width: i32) -> Stroke {
    stroke(width, &[12, 6], LineCap::Flat)
}

fn at(prefix: &str, n: u64, (x, y): (i32, i32), kind: ElementKind) -> Element {
    Element::new(ElementId::new(prefix, n), Placement::at(c(x), c(y)), kind)
}

fn rect(n: u64, origin: (i32, i32), radius: i32) -> Element {
    let rect = Rect::new(
        (c(220), c(130)),
        None::<fairyflow_core::ColorRef>,
        Some(dashed(4)),
        c(radius),
    );
    at("rect", n, origin, ElementKind::Rect(rect))
}

fn line(n: u64, y: i32, stroke: Stroke) -> Element {
    let line = Path::line((c(400), c(0)), stroke);
    at("path", n, (60, y), ElementKind::Path(line))
}

pub fn scene() -> Scene {
    let ellipse = Ellipse::new(
        (c(220), c(130)),
        None::<fairyflow_core::ColorRef>,
        Some(dashed(4)),
    );
    let curve = Shape::new(
        vec![
            Node::new((c(0), c(80)), None, Some((c(60), c(-130))), false),
            Node::new((c(260), c(40)), Some((c(-90), c(120))), None, false),
        ],
        false,
    );
    let triangle = Shape::new(
        vec![
            Node::corner(c(0), c(110)),
            Node::corner(c(80), c(0)),
            Node::corner(c(180), c(110)),
        ],
        true,
    );
    let arrow = Path::arrow(
        PathEnd::at(c(900), c(360)),
        straight_body(),
        dashed(5),
        Head::triangle(),
        Head::triangle(),
    );
    Scene::new(
        SceneId::parse("dashes").unwrap(),
        "dashes".to_string(),
        vec![
            rect(1, (40, 30), 0),
            rect(2, (300, 30), 40),
            at("ellipse", 1, (560, 30), ElementKind::Ellipse(ellipse)),
            at(
                "path",
                1,
                (40, 200),
                ElementKind::Path(Path::new(
                    curve,
                    None::<fairyflow_core::ColorRef>,
                    Some(dashed(4)),
                )),
            ),
            at(
                "path",
                2,
                (360, 190),
                ElementKind::Path(Path::new(
                    triangle,
                    None::<fairyflow_core::ColorRef>,
                    Some(stroke(3, &[8, 4], LineCap::Flat)),
                )),
            ),
            at("path", 3, (600, 220), ElementKind::Path(arrow)),
            // Zero-length dashes: nothing with flat ends, dots with round, squares with square.
            line(4, 380, stroke(6, &[0, 8], LineCap::Flat)),
            line(5, 405, stroke(6, &[0, 12], LineCap::Round)),
            line(6, 430, stroke(6, &[0, 12], LineCap::Square)),
            // Dash-dot.
            line(7, 470, stroke(4, &[8, 8, 0, 8], LineCap::Round)),
            line(8, 505, stroke(2, &[8, 4, 0, 4], LineCap::Round)),
        ],
    )
}
