//! Helpers shared by the core integration tests (feature 024). Each test file includes this
//! with `mod support;` and uses what it needs.
#![allow(dead_code)]

use fairyflow_core::{
    Color, Coord, Element, ElementId, ElementKind, Placement, Rect, Scene, SceneId,
};

/// A length in whole pixels.
pub fn px(value: i32) -> Coord {
    Coord::from_pixels(value)
}

/// A filled rectangle `rect<n>` at `(x, y)` of size `w`×`h`, with no stroke or rounding.
pub fn rect_at(n: u64, x: i32, y: i32, w: i32, h: i32) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::at(px(x), px(y)),
        ElementKind::Rect(Rect::new(
            (px(w), px(h)),
            Color::from_rgba8(150, 138, 224, 255),
            None,
            px(0),
        )),
    )
}

/// A scene `s` holding `elements`, with the default single segment.
pub fn scene(elements: Vec<Element>) -> Scene {
    Scene::new(SceneId::parse("s").unwrap(), "s".to_string(), elements)
}
