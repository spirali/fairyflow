//! A component draws from its stored output alone (feature 023): the frame is rendered as the
//! player does, evaluating with no functions and no generators.

#[path = "support/golden.rs"]
mod golden;

use ff2_core::{
    Color, Component, Coord, Element, ElementId, ElementKind, NoCalls, Param, Placement, Rect,
    Scene, SceneId, Settings, Value, VarType, evaluate_with,
};
use ff2_core::{Place, Ratio};
use ff2_raster::render;
use golden::{assert_golden, test_context};

fn cell(n: u64, y: i32, color: (u8, u8, u8)) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::at(Coord::from_pixels(0), Coord::from_pixels(y)),
        ElementKind::Rect(Rect::new(
            (Coord::from_pixels(500), Coord::from_pixels(120)),
            Color::from_rgba8(color.0, color.1, color.2, 255),
            None,
            Coord::from_pixels(16),
        )),
    )
    .with_name(format!("cell{}", n - 1))
}

fn scene() -> Scene {
    let mut component = Component::new("stack", Coord::from_pixels(500), Coord::from_pixels(440));
    component.params = vec![Param::constant(
        "gap",
        VarType::Number,
        Value::Number(Ratio::from_f64(40.0).unwrap()),
    )];
    let element = Element::new(
        ElementId::new("component", 1),
        Placement::at(Coord::from_pixels(300), Coord::from_pixels(160)),
        ElementKind::Component(component),
    )
    .with_name("s")
    .with_children(vec![
        cell(1, 0, (150, 138, 224)),
        cell(2, 160, (224, 138, 150)),
        cell(3, 320, (138, 224, 150)),
    ]);
    Scene::new(
        SceneId::parse("comp").unwrap(),
        "comp".to_string(),
        vec![element],
    )
}

#[test]
fn a_component_matches_its_golden_image_without_any_generator() {
    let context = test_context();
    let scene = scene();
    scene.validate().unwrap();
    let settings = Settings::default();
    let resolved = evaluate_with(
        &scene,
        &settings,
        0,
        0.0,
        &context,
        &NoCalls,
        &Place::alone(&scene),
    );
    let pixmap = render(&context, &resolved, &settings, 960, None);
    assert_golden("component_stack", &pixmap);
}
