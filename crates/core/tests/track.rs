//! How keys turn into values over a scene's segments.

use fairyflow_core::NullMeasurer as NoText;
use fairyflow_core::{
    Color, Coord, Ease, Element, ElementId, ElementKind, Key, Placement, Property, Ratio, Rect,
    Scene, SceneId, Segment, SegmentId, Settings, Value, evaluate,
};

fn key(segment: u64, at: u32, value: f64, ease: Ease) -> Key {
    Key {
        seg: SegmentId::new(segment),
        at,
        v: Value::Number(Ratio::from_f64(value).unwrap()),
        ease,
    }
}

fn segments(count: u64) -> Vec<Segment> {
    (1..=count)
        .map(|n| Segment::new(SegmentId::new(n), (n < count).then(|| format!("c{n}"))))
        .collect()
}

fn scene_with(property: Property, track: Vec<Key>) -> Scene {
    let rect = Element::new(
        ElementId::new("rect", 1),
        Placement::origin(),
        ElementKind::Rect(Rect::new(
            (Coord::from_pixels(10), Coord::from_pixels(10)),
            Color::from_rgba8(0, 0, 0, 255),
            None,
            Coord::ZERO,
        )),
    )
    .with_track(property, track);
    Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), vec![rect]).with_segments(segments(3))
}

fn x_at(track: Vec<Key>, segment: usize, t: f64) -> f64 {
    let scene = scene_with(Property::X, track);
    scene.validate().unwrap();
    let resolved = evaluate(&scene, &Settings::default(), segment, t, &NoText);
    resolved.elements[0].bounds.x
}

fn two(ease: Ease) -> Vec<Key> {
    vec![key(1, 0, 0.0, Ease::Linear), key(1, 1000, 100.0, ease)]
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 0.01,
        "{actual} is not {expected}"
    );
}

#[test]
fn every_easing_starts_and_ends_at_the_keys() {
    for ease in [Ease::Linear, Ease::EaseIn, Ease::EaseOut, Ease::EaseInOut] {
        close(x_at(two(ease), 0, 0.0), 0.0);
        close(x_at(two(ease), 0, 1000.0), 100.0);
    }
}

#[test]
fn easings_at_their_midpoint() {
    close(x_at(two(Ease::Linear), 0, 500.0), 50.0);
    close(x_at(two(Ease::EaseIn), 0, 500.0), 25.0);
    close(x_at(two(Ease::EaseOut), 0, 500.0), 75.0);
    close(x_at(two(Ease::EaseInOut), 0, 500.0), 50.0);
    close(x_at(two(Ease::EaseInOut), 0, 250.0), 15.625);
}

#[test]
fn step_holds_until_the_key() {
    close(x_at(two(Ease::Step), 0, 999.0), 0.0);
    close(x_at(two(Ease::Step), 0, 1000.0), 100.0);
}

#[test]
fn before_the_first_key_the_first_key_holds() {
    let track = vec![
        key(2, 500, 40.0, Ease::Linear),
        key(2, 1000, 80.0, Ease::Linear),
    ];
    close(x_at(track.clone(), 0, 0.0), 40.0);
    close(x_at(track, 1, 100.0), 40.0);
}

#[test]
fn after_the_last_key_it_holds_across_segments() {
    close(x_at(two(Ease::Linear), 0, 5000.0), 100.0);
    close(x_at(two(Ease::Linear), 1, 0.0), 100.0);
    close(x_at(two(Ease::Linear), 2, 300.0), 100.0);
}

#[test]
fn there_is_no_interpolation_between_segments() {
    let track = vec![
        key(1, 0, 0.0, Ease::Linear),
        key(2, 1000, 100.0, Ease::Linear),
    ];
    close(x_at(track.clone(), 0, 900.0), 0.0);
    close(x_at(track.clone(), 1, 999.0), 0.0);
    close(x_at(track, 1, 1000.0), 100.0);
}

#[test]
fn colors_blend_per_channel() {
    let color = |at, r| Key {
        seg: SegmentId::new(1),
        at,
        v: Value::Color(Color::from_rgba8(r, 0, 0, 255).into()),
        ease: Ease::Linear,
    };
    let scene = scene_with(Property::Fill, vec![color(0, 0), color(1000, 200)]);
    scene.validate().unwrap();
    let resolved = evaluate(&scene, &Settings::default(), 0, 500.0, &NoText);
    let fairyflow_core::ResolvedKind::Rect { fill, .. } = &resolved.elements[0].kind else {
        panic!("expected a rectangle");
    };
    assert_eq!(
        fill.as_ref().unwrap().first_color().rgba8(),
        [100, 0, 0, 255]
    );
}

/// The dash pattern drawn half way between a pattern at 0 ms and one at 1000 ms.
fn dash_between(from: &[i32], to: &[i32]) -> Vec<f64> {
    let key = |at, lengths: &[i32]| Key {
        seg: SegmentId::new(1),
        at,
        v: Value::Dash(lengths.iter().map(|l| Coord::from_pixels(*l)).collect()),
        ease: Ease::Linear,
    };
    let stroke =
        fairyflow_core::Stroke::solid(Color::from_rgba8(0, 0, 0, 255), Coord::from_pixels(1));
    let rect = Rect::new(
        (Coord::from_pixels(10), Coord::from_pixels(10)),
        Color::from_rgba8(0, 0, 0, 255),
        Some(stroke),
        Coord::ZERO,
    );
    let element = Element::new(
        ElementId::new("rect", 1),
        Placement::origin(),
        ElementKind::Rect(rect),
    )
    .with_track(Property::Dash, vec![key(0, from), key(1000, to)]);
    let scene = Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), vec![element])
        .with_segments(segments(1));
    let resolved = evaluate(&scene, &Settings::default(), 0, 500.0, &NoText);
    resolved.elements[0].kind.stroke().unwrap().dash.to_vec()
}

#[test]
fn dash_patterns_blend_length_by_length_or_hold() {
    assert_eq!(dash_between(&[12, 6], &[4, 4]), [8.0, 5.0]);
    // Different counts: the earlier pattern holds, solid included.
    assert_eq!(dash_between(&[], &[12, 6]), [0.0; 0]);
    assert_eq!(dash_between(&[12, 6], &[1, 2, 3]), [12.0, 6.0]);
}

#[test]
fn a_segment_lasts_until_its_latest_key() {
    let scene = scene_with(
        Property::X,
        vec![
            key(1, 300, 0.0, Ease::Linear),
            key(1, 700, 1.0, Ease::Linear),
            key(3, 50, 2.0, Ease::Linear),
        ],
    );
    assert_eq!(scene.durations(), vec![700, 0, 50]);
}

#[test]
fn keys_out_of_order_are_refused() {
    let scene = scene_with(
        Property::X,
        vec![
            key(1, 700, 0.0, Ease::Linear),
            key(1, 300, 1.0, Ease::Linear),
        ],
    );
    assert!(scene.validate().is_err());
}

#[test]
fn two_keys_at_one_moment_are_refused() {
    let scene = scene_with(
        Property::X,
        vec![
            key(1, 300, 0.0, Ease::Linear),
            key(1, 300, 1.0, Ease::Linear),
        ],
    );
    assert!(scene.validate().is_err());
}

#[test]
fn a_value_the_property_cannot_take_is_refused() {
    let scene = scene_with(Property::Opacity, vec![key(1, 0, 2.0, Ease::Linear)]);
    assert!(scene.validate().is_err());
    let scene = scene_with(Property::Fill, vec![key(1, 0, 1.0, Ease::Linear)]);
    assert!(scene.validate().is_err());
}

#[test]
fn a_key_in_a_missing_segment_is_refused() {
    let scene = scene_with(Property::X, vec![key(9, 0, 1.0, Ease::Linear)]);
    assert!(scene.validate().is_err());
}

/// Feature 024: every property and binding key is found by its own name, and easings by either
/// spelling.
#[test]
fn names_find_their_properties_keys_and_easings() {
    use fairyflow_core::{Ease, PropKey, Property};
    for property in Property::ALL {
        assert_eq!(Property::from_name(property.name()), Some(property));
    }
    for key in PropKey::ALL {
        assert_eq!(PropKey::from_name(key.name()), Some(key));
    }
    assert_eq!(Ease::parse("ease-in"), Some(Ease::EaseIn));
    assert_eq!(Ease::parse("ease_in_out"), Some(Ease::EaseInOut));
    assert_eq!(Ease::parse("bouncy"), None);
}

/// The fill drawn half way between `from` at 0 ms and `to` at 1000 ms (feature 033).
fn fill_between(from: Value, to: Value) -> fairyflow_core::ResolvedFill {
    let key = |at, v| Key {
        seg: SegmentId::new(1),
        at,
        v,
        ease: Ease::Linear,
    };
    let scene = scene_with(Property::Fill, vec![key(0, from), key(1000, to)]);
    scene.validate().unwrap();
    let resolved = evaluate(&scene, &Settings::default(), 0, 500.0, &NoText);
    let fairyflow_core::ResolvedKind::Rect { fill, .. } = &resolved.elements[0].kind else {
        panic!("expected a rectangle");
    };
    fill.clone().unwrap()
}

fn linear(json: serde_json::Value) -> Value {
    Value::Linear(std::sync::Arc::new(serde_json::from_value(json).unwrap()))
}

fn stops_of(fill: &fairyflow_core::ResolvedFill) -> (f64, Vec<(f64, [u8; 4])>) {
    let fairyflow_core::ResolvedFill::Linear { angle, stops, .. } = fill else {
        panic!("expected a gradient, got {fill:?}");
    };
    (*angle, stops.iter().map(|(p, c)| (*p, c.rgba8())).collect())
}

const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

#[test]
fn gradients_with_as_many_stops_blend_stop_by_stop_and_in_angle() {
    let fill = fill_between(
        linear(serde_json::json!({"linear": {"angle": 0, "stops": [[0, "blue"], [1, "white"]]}})),
        linear(serde_json::json!({"linear": {"angle": 90, "stops": [[0, "red"], [1, "white"]]}})),
    );
    let (angle, stops) = stops_of(&fill);
    assert_eq!(angle, 45.0);
    assert_eq!(stops, vec![(0.0, [128, 0, 128, 255]), (1.0, WHITE)]);
}

#[test]
fn a_color_blends_into_a_gradient_and_back() {
    let blue = Value::Color(Color::from_rgba8(0, 0, 255, 255).into());
    let gradient =
        linear(serde_json::json!({"linear": {"angle": 90, "stops": [[0, "blue"], [1, "white"]]}}));
    let half = Color::from_rgba8(0, 0, 255, 255)
        .mix(Color::from_rgba8(255, 255, 255, 255), 0.5)
        .rgba8();
    let expected = (90.0, vec![(0.0, BLUE), (1.0, half)]);
    assert_eq!(
        stops_of(&fill_between(blue.clone(), gradient.clone())),
        expected
    );
    assert_eq!(stops_of(&fill_between(gradient, blue)), expected);
}

#[test]
fn gradients_with_different_stop_counts_hold_the_earlier_one() {
    let two =
        linear(serde_json::json!({"linear": {"angle": 0, "stops": [[0, "blue"], [1, "white"]]}}));
    let three = linear(
        serde_json::json!({"linear": {"angle": 0, "stops": [[0, "red"], [0.5, "red"], [1, "red"]]}}),
    );
    assert_eq!(
        stops_of(&fill_between(two, three)),
        (0.0, vec![(0.0, BLUE), (1.0, WHITE)])
    );
}

#[test]
fn a_sharp_edge_sweeps_across() {
    let fill = fill_between(
        linear(serde_json::json!({"linear": {"angle": 90, "stops": [[0, "blue"], [0, "white"]]}})),
        linear(serde_json::json!({"linear": {"angle": 90, "stops": [[1, "blue"], [1, "white"]]}})),
    );
    assert_eq!(stops_of(&fill).1, vec![(0.5, BLUE), (0.5, WHITE)]);
}
