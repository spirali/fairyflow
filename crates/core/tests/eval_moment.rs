//! A scene at a moment: animated values, reached in any order.

use ff2_core::eval::Measurer;
use ff2_core::{
    Bounds, Code, Color, Coord, Ease, Element, ElementId, ElementKind, Ellipse, Group, Key, Path,
    Placement, Property, Ratio, Rect, ResolvedKind, ResolvedScene, Scene, SceneId, Segment,
    SegmentId, Settings, Stroke, TagMetrics, Text, TextMetrics, Transform, Value, evaluate,
};
use std::sync::Arc;

struct Fake;

impl Measurer for Fake {
    fn text(&self, text: &Text, _: &ff2_core::Settings) -> Arc<TextMetrics> {
        let markup = text.markup();
        Arc::new(TextMetrics {
            w: 100.0,
            h: 40.0,
            tags: markup
                .contains("«t:")
                .then(|| TagMetrics {
                    name: "t".to_string(),
                    bounds: Bounds::new(10.0, 0.0, 20.0, 40.0),
                    baseline: 30.0,
                })
                .into_iter()
                .collect(),
            ..TextMetrics::default()
        })
    }
    fn code(&self, _: &Code, _: &ff2_core::Settings) -> Arc<TextMetrics> {
        Arc::default()
    }
    fn image_size(&self, _: &str) -> Result<(f64, f64), String> {
        Ok((10.0, 10.0))
    }
}

fn px(value: i32) -> Coord {
    Coord::from_pixels(value)
}

fn at(x: i32, y: i32) -> Placement {
    Placement::at(px(x), px(y))
}

fn rect_id(n: u64) -> ElementId {
    ElementId::new("rect", n)
}

fn rect(n: u64, placement: Placement) -> Element {
    Element::new(
        rect_id(n),
        placement,
        ElementKind::Rect(Rect::new(
            (px(100), px(50)),
            Color::from_rgba8(10, 20, 30, 255),
            None,
            Coord::ZERO,
        )),
    )
}

fn number(segment: u64, ms: u32, value: f64) -> Key {
    Key {
        seg: SegmentId::new(segment),
        at: ms,
        v: Value::Number(Ratio::from_f64(value).unwrap()),
        ease: Ease::Linear,
    }
}

fn ramp(from: f64, to: f64) -> Vec<Key> {
    vec![number(1, 0, from), number(1, 1000, to)]
}

fn segments() -> Vec<Segment> {
    vec![
        Segment::new(SegmentId::new(1), Some("one".to_string())),
        Segment::new(SegmentId::new(2), None),
    ]
}

fn scene(elements: Vec<Element>) -> Scene {
    let scene = Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), elements)
        .with_segments(segments());
    scene.validate().unwrap();
    scene
}

fn resolve(elements: Vec<Element>, segment: usize, t: f64) -> ResolvedScene {
    evaluate(&scene(elements), &Settings::default(), segment, t, &Fake)
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-6,
        "{actual} is not {expected}"
    );
}

#[test]
fn position_is_animated() {
    let element = rect(1, at(5, 5)).with_track(Property::X, ramp(100.0, 300.0));
    let out = resolve(vec![element], 0, 500.0);
    close(out.bounds_of(&rect_id(1)).unwrap().x, 200.0);
    close(out.bounds_of(&rect_id(1)).unwrap().y, 5.0);
}

#[test]
fn scale_turns_about_the_center_of_any_kind() {
    let element = rect(1, at(100, 100)).with_track(Property::ScaleX, ramp(1.0, 3.0));
    let out = resolve(vec![element], 0, 500.0);
    let bounds = out.bounds_of(&rect_id(1)).unwrap();
    close(bounds.w, 200.0);
    close(bounds.x, 50.0);
}

#[test]
fn rotation_is_animated_on_any_kind() {
    let element = rect(1, at(0, 0)).with_track(Property::Rotation, ramp(0.0, 180.0));
    let out = resolve(vec![element], 0, 500.0);
    let bounds = out.bounds_of(&rect_id(1)).unwrap();
    close(bounds.w, 50.0);
    close(bounds.h, 100.0);
}

#[test]
fn opacity_is_animated_on_any_kind() {
    let text = Element::new(
        ElementId::new("text", 1),
        at(0, 0),
        ElementKind::Text(Text::new("x", ff2_core::TextStyle::builtin_text())),
    )
    .with_track(Property::Opacity, ramp(0.0, 1.0));
    let out = resolve(vec![text], 0, 250.0);
    close(out.elements[0].opacity, 0.25);
}

#[test]
fn static_transform_applies_to_any_kind() {
    let element = rect(1, at(0, 0)).with_transform(Transform::new(
        Ratio::from_f64(2.0).unwrap(),
        Ratio::ONE,
        Coord::ZERO,
        Ratio::from_f64(0.5).unwrap(),
    ));
    let out = resolve(vec![element], 0, 0.0);
    close(out.bounds_of(&rect_id(1)).unwrap().w, 200.0);
    close(out.elements[0].opacity, 0.5);
}

fn color_key(ms: u32, r: u8) -> Key {
    Key {
        seg: SegmentId::new(1),
        at: ms,
        v: Value::Color(Color::from_rgba8(r, 0, 0, 255).into()),
        ease: Ease::Linear,
    }
}

#[test]
fn fill_and_stroke_are_animated() {
    let stroke = Stroke {
        color: Color::from_rgba8(0, 0, 0, 255).into(),
        width: px(2),
    };
    let ellipse = Element::new(
        ElementId::new("ellipse", 1),
        at(0, 0),
        ElementKind::Ellipse(Ellipse::new((px(10), px(10)), None, Some(stroke))),
    )
    .with_track(Property::Fill, vec![color_key(0, 0), color_key(1000, 100)])
    .with_track(
        Property::StrokeColor,
        vec![color_key(0, 100), color_key(1000, 200)],
    )
    .with_track(Property::StrokeWidth, ramp(2.0, 6.0));
    let out = resolve(vec![ellipse], 0, 500.0);
    let ResolvedKind::Ellipse { fill, stroke } = out.elements[0].kind else {
        panic!("expected an ellipse");
    };
    assert_eq!(fill.unwrap().rgba8(), [50, 0, 0, 255]);
    let stroke = stroke.unwrap();
    assert_eq!(stroke.color.rgba8(), [150, 0, 0, 255]);
    assert_eq!(stroke.width, px(4));
}

#[test]
fn a_line_animates_its_stroke_width() {
    let stroke = Stroke {
        color: Color::from_rgba8(0, 0, 0, 255).into(),
        width: px(2),
    };
    let line = Element::new(
        ElementId::new("line", 1),
        at(0, 0),
        ElementKind::Path(Path::line((px(10), px(0)), stroke)),
    )
    .with_track(Property::StrokeWidth, ramp(2.0, 6.0));
    let out = resolve(vec![line], 0, 500.0);
    let ResolvedKind::Path { stroke, .. } = &out.elements[0].kind else {
        panic!("expected a path");
    };
    assert_eq!(stroke.unwrap().width, px(4));
}

fn group(transform: Transform, children: Vec<Element>) -> Element {
    Element::new(
        ElementId::new("group", 1),
        at(0, 0),
        ElementKind::Group(Group::default()),
    )
    .with_transform(transform)
    .with_children(children)
}

fn two_segments_lifetime(from: Option<u64>, to: Option<u64>) -> ff2_core::Lifetime {
    ff2_core::Lifetime {
        from: from.map(SegmentId::new),
        to: to.map(SegmentId::new),
    }
}

#[test]
fn an_element_outside_its_lifetime_is_not_alive_and_cannot_be_hit() {
    let element = rect(1, at(0, 0)).with_lifetime(two_segments_lifetime(Some(2), None));
    let early = resolve(vec![element.clone()], 0, 0.0);
    assert!(!early.get(&rect_id(1)).unwrap().alive);
    assert_eq!(early.hit_test(10.0, 10.0, &Fake), None);
    let later = resolve(vec![element], 1, 0.0);
    assert!(later.get(&rect_id(1)).unwrap().alive);
    assert!(later.hit_test(10.0, 10.0, &Fake).is_some());
}

#[test]
fn children_end_with_their_group() {
    let parent = group(Transform::identity(), vec![rect(1, at(0, 0))])
        .with_lifetime(two_segments_lifetime(None, Some(1)));
    let out = resolve(vec![parent], 1, 0.0);
    assert!(!out.get(&rect_id(1)).unwrap().alive);
}

fn column_of(reserve: bool, children: Vec<Element>) -> Element {
    Element::new(
        ElementId::new("column", 1),
        at(0, 0),
        ElementKind::Group(ff2_core::Group::run(
            ff2_core::Direction::Column,
            ff2_core::Ratio::from_ten_thousandths(0),
            px(10),
            reserve,
        )),
    )
    .with_children(children)
}

#[test]
fn a_reserving_column_keeps_room_for_children_not_yet_born() {
    let children = vec![
        rect(1, at(0, 0)).with_lifetime(two_segments_lifetime(Some(2), None)),
        rect(2, at(0, 0)),
    ];
    let out = resolve(vec![column_of(true, children)], 0, 0.0);
    close(out.bounds_of(&rect_id(2)).unwrap().y, 60.0);
}

#[test]
fn a_column_without_reservation_closes_up() {
    let children = vec![
        rect(1, at(0, 0)).with_lifetime(two_segments_lifetime(Some(2), None)),
        rect(2, at(0, 0)),
    ];
    let early = resolve(vec![column_of(false, children.clone())], 0, 0.0);
    close(early.bounds_of(&rect_id(2)).unwrap().y, 0.0);
    let later = resolve(vec![column_of(false, children)], 1, 0.0);
    close(later.bounds_of(&rect_id(2)).unwrap().y, 60.0);
}
