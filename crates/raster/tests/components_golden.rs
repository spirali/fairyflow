//! A component draws from its stored output alone (feature 023): the frame is rendered as the
//! player does, evaluating with no functions and no generators.

#[path = "support/golden.rs"]
mod golden;

use fairyflow_core::{
    Color, Component, Coord, Element, ElementId, ElementKind, NoCalls, Param, Placement, Rect,
    Scene, SceneId, Settings, Value, VarType, evaluate_with,
};
use fairyflow_core::{Place, Ratio};
use fairyflow_raster::render;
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
        false,
    );
    let pixmap = render(&context, &resolved, &settings, 960, None);
    assert_golden("component_stack", &pixmap);
}

/// `bars` mid-blend (feature 023, T053): three bars growing from 60 to 300 pixels over two
/// seconds, stored as a bake. At 1.0 s, between grid frames, the player draws the blend.
#[test]
fn an_animated_component_mid_blend_matches_its_golden_image() {
    use fairyflow_core::bake::TimePoint;
    use fairyflow_core::component::Output;
    use fairyflow_core::component::bake::{SegmentSamples, build_bake};
    use fairyflow_core::{Segment, SegmentId};
    let bar = |n: u64, h: f64| {
        Element::new(
            ElementId::new("rect", n),
            Placement::at(
                Coord::from_pixels((n as i32 - 1) * 160),
                Coord::from_f64(320.0 - h).unwrap(),
            ),
            ElementKind::Rect(Rect::new(
                (Coord::from_pixels(120), Coord::from_f64(h).unwrap()),
                Color::from_rgba8(150, 138, 224, 255),
                None,
                Coord::from_pixels(8),
            )),
        )
        .with_name(format!("bar{}", n - 1))
    };
    let frames = 61u32;
    let outputs: Vec<Output> = (0..frames)
        .map(|k| {
            let h = 60.0 + 240.0 * f64::from(k) / f64::from(frames - 1);
            Output {
                children: (1..=3).map(|n| bar(n, h * n as f64 / 3.0)).collect(),
                ports: Vec::new(),
                values: Vec::new(),
            }
        })
        .collect();
    let points: Vec<TimePoint> = (0..frames).map(TimePoint::Frame).collect();
    let refs: Vec<&Output> = outputs.iter().collect();
    let mut component = Component::new("bars", Coord::from_pixels(440), Coord::from_pixels(320));
    component.bake = Some(build_bake(&[SegmentSamples {
        points: &points,
        outputs: &refs,
    }]));
    let element = Element::new(
        ElementId::new("component", 1),
        Placement::at(Coord::from_pixels(260), Coord::from_pixels(110)),
        ElementKind::Component(component),
    )
    .with_name("b")
    .with_children(outputs[0].children.clone());
    let scene = Scene::new(
        SceneId::parse("bars").unwrap(),
        "bars".to_string(),
        vec![element],
    )
    .with_segments(vec![
        Segment::new(SegmentId::new(1), None).with_min_ms(Some(2000)),
    ]);
    scene.validate().unwrap();
    let context = test_context();
    let settings = Settings::default();
    let resolved = evaluate_with(
        &scene,
        &settings,
        0,
        1000.0,
        &context,
        &NoCalls,
        &Place::alone(&scene),
        false,
    );
    let pixmap = render(&context, &resolved, &settings, 960, None);
    assert_golden("component_bars_mid_blend", &pixmap);
}

/// Feature 035: a gate chain. The component's stored output reports `theta` per segment, and a
/// bar reads `q.outputs.previous.theta`, so each cue draws what the segment before ended at.
fn chain_scene() -> Scene {
    use fairyflow_core::bake::TimePoint;
    use fairyflow_core::component::Output;
    use fairyflow_core::component::bake::{SegmentSamples, build_bake};
    use fairyflow_core::{Expr, OutputValue, PropKey, Segment, SegmentId};
    let theta = |n: f64| {
        vec![OutputValue::new(
            "theta",
            Value::Number(Ratio::from_f64(n).unwrap()),
        )]
    };
    let bar = |n: u64, w: i32, color: (u8, u8, u8)| {
        Element::new(
            ElementId::new("rect", n),
            Placement::at(Coord::from_pixels(0), Coord::from_pixels(0)),
            ElementKind::Rect(Rect::new(
                (Coord::from_pixels(w), Coord::from_pixels(80)),
                Color::from_rgba8(color.0, color.1, color.2, 255),
                None,
                Coord::from_pixels(8),
            )),
        )
        .with_name("bar")
    };
    // The bar of each segment is as wide as its theta.
    let ends = [90.0, 270.0, 360.0];
    let outputs: Vec<Output> = ends
        .iter()
        .map(|t| Output {
            children: vec![bar(1, *t as i32, (150, 138, 224))],
            ports: Vec::new(),
            values: theta(*t),
        })
        .collect();
    let points = [TimePoint::Frame(0)];
    let per_segment: Vec<[&Output; 1]> = outputs.iter().map(|o| [o]).collect();
    let samples: Vec<SegmentSamples<'_>> = per_segment
        .iter()
        .map(|o| SegmentSamples {
            points: &points,
            outputs: o,
        })
        .collect();
    let mut component = Component::new("gate", Coord::from_pixels(400), Coord::from_pixels(100));
    component.bake = Some(build_bake(&samples));
    component.outputs = theta(90.0);
    let q = Element::new(
        ElementId::new("component", 1),
        Placement::at(Coord::from_pixels(200), Coord::from_pixels(120)),
        ElementKind::Component(component),
    )
    .with_name("q")
    .with_children(outputs[0].children.clone());
    let reader = Element::new(
        ElementId::new("rect", 9),
        Placement::at(Coord::from_pixels(200), Coord::from_pixels(320)),
        ElementKind::Rect(Rect::new(
            (Coord::from_pixels(10), Coord::from_pixels(80)),
            Color::from_rgba8(224, 138, 150, 255),
            None,
            Coord::from_pixels(8),
        )),
    )
    .with_name("reader")
    .with_expr(
        PropKey::W,
        Expr::parse("q.outputs.previous.theta", PropKey::W)
            .unwrap()
            .with_fallback(Value::Number(Ratio::from_f64(10.0).unwrap())),
    );
    Scene::new(
        SceneId::parse("chain").unwrap(),
        "chain".to_string(),
        vec![q, reader],
    )
    .with_segments(vec![
        Segment::new(SegmentId::new(1), Some("gate1".to_string())),
        Segment::new(SegmentId::new(2), Some("gate2".to_string())),
        Segment::new(SegmentId::new(3), None),
    ])
}

#[test]
fn a_gate_chain_matches_its_golden_images_at_every_cue() {
    let scene = chain_scene();
    scene.validate().unwrap();
    let context = test_context();
    let settings = Settings::default();
    for segment in 0..3 {
        let resolved = evaluate_with(
            &scene,
            &settings,
            segment,
            0.0,
            &context,
            &NoCalls,
            &Place::alone(&scene),
            false,
        );
        let pixmap = render(&context, &resolved, &settings, 960, None);
        assert_golden(&format!("component_chain_cue{}", segment + 1), &pixmap);
    }
}
