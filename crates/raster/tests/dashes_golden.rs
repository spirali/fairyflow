//! Dashed strokes and line ends draw the same pixels from release to release (feature 027,
//! SC-002). Each golden image is reviewed by eye when it is first written.

#[path = "support/dashes.rs"]
mod dashes;
#[path = "support/golden.rs"]
#[allow(dead_code)]
mod golden;

use fairyflow_core::evaluate;
use fairyflow_raster::render;
use golden::{assert_golden, test_context};

#[test]
fn dashed_strokes_and_line_ends_match_their_golden_image() {
    let (context, settings) = (test_context(), dashes::settings());
    let resolved = evaluate(&dashes::scene(), &settings, 0, 0.0, &context);
    let drawn = render(&context, &resolved, &settings, 960, None);
    assert_golden("dashes", &drawn);
}

/// A line whose offset is keyed from 0 to 36: half way, its dashes have moved 18 pixels.
#[test]
fn an_animated_offset_moves_the_dashes() {
    use fairyflow_core::{
        Color, Coord, Ease, Element, ElementId, ElementKind, Key, Path, Placement, Property, Ratio,
        Scene, SceneId, Segment, SegmentId, Stroke, Value,
    };
    let key = |at, offset: f64| Key {
        seg: SegmentId::new(1),
        at,
        v: Value::Number(Ratio::from_f64(offset).unwrap()),
        ease: Ease::Linear,
    };
    let stroke = Stroke {
        dash: vec![Coord::from_pixels(48), Coord::from_pixels(24)],
        ..Stroke::solid(
            Color::from_rgba8(255, 255, 255, 255),
            Coord::from_pixels(10),
        )
    };
    let line = Element::new(
        ElementId::new("path", 1),
        Placement::at(Coord::from_pixels(60), Coord::from_pixels(270)),
        ElementKind::Path(Path::line((Coord::from_pixels(840), Coord::ZERO), stroke)),
    )
    .with_track(Property::DashOffset, vec![key(0, 0.0), key(1000, 36.0)]);
    let scene = Scene::new(
        SceneId::parse("ants").unwrap(),
        "ants".to_string(),
        vec![line],
    )
    .with_segments(vec![Segment::new(SegmentId::new(1), None)]);
    let (context, settings) = (test_context(), dashes::settings());
    for (name, ms) in [("dash_offset_start", 0.0), ("dash_offset_half", 500.0)] {
        let resolved = evaluate(&scene, &settings, 0, ms, &context);
        assert_golden(name, &render(&context, &resolved, &settings, 960, None));
    }
}
