//! The same moment renders identically, however it is reached.

#[path = "support/golden.rs"]
#[allow(dead_code)]
mod golden;

use ff2_core::{
    Color, Coord, Ease, Element, ElementId, ElementKind, Key, Placement, Property, Ratio, Rect,
    Scene, SceneId, Segment, SegmentId, Settings, Value, evaluate,
};
use ff2_raster::render;
use golden::test_context;

fn key(at: u32, value: f64) -> Key {
    Key {
        seg: SegmentId::new(1),
        at,
        v: Value::Number(Ratio::from_f64(value).unwrap()),
        ease: Ease::EaseInOut,
    }
}

fn scene() -> Scene {
    let element = Element::new(
        ElementId::new("rect", 1),
        Placement::at(Coord::from_pixels(100), Coord::from_pixels(100)),
        ElementKind::Rect(Rect::new(
            (Coord::from_pixels(300), Coord::from_pixels(200)),
            Color::from_rgba8(150, 138, 224, 255),
            None,
            Coord::ZERO,
        )),
    )
    .with_track(Property::Rotation, vec![key(0, 0.0), key(1000, 90.0)])
    .with_track(Property::Opacity, vec![key(0, 0.2), key(1000, 1.0)]);
    Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), vec![element]).with_segments(vec![
        Segment::new(SegmentId::new(1), Some("one".to_string())),
        Segment::new(SegmentId::new(2), None),
    ])
}

#[test]
fn a_moment_is_identical_forwards_backwards_and_out_of_order() {
    let context = test_context();
    let settings = Settings::default();
    let scene = scene();
    let shot = |t: f64| {
        let resolved = evaluate(&scene, &settings, 0, t, &context);
        render(&context, &resolved, &settings, 640, None)
    };
    let reference = shot(500.0);
    for t in [0.0, 250.0, 500.0, 750.0, 1000.0] {
        shot(t);
    }
    assert!(reference.data() == shot(500.0).data());
    for t in [1000.0, 750.0, 500.0] {
        shot(t);
    }
    assert!(reference.data() == shot(500.0).data());
    shot(90.0);
    let resolved = evaluate(&scene, &settings, 1, 0.0, &context);
    render(&context, &resolved, &settings, 640, None);
    assert!(reference.data() == shot(500.0).data());
}
