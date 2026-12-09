//! A scene at a moment: animated values, reached in any order.

use fairyflow_core::eval::Measurer;
use fairyflow_core::{
    Bounds, Code, Color, Coord, Ease, Element, ElementId, ElementKind, Ellipse, Group, Key, Path,
    Placement, Property, Ratio, Rect, ResolvedKind, ResolvedScene, Scene, SceneId, Segment,
    SegmentId, Settings, Stroke, TagMetrics, Text, TextMetrics, Transform, Value, evaluate,
};
use std::sync::Arc;

mod support;
use support::px;

struct Fake;

impl Measurer for Fake {
    fn text(&self, text: &Text, _: &fairyflow_core::Settings) -> Arc<TextMetrics> {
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
    fn code(&self, _: &Code, _: &fairyflow_core::Settings) -> Arc<TextMetrics> {
        Arc::default()
    }
    fn math(
        &self,
        _: &fairyflow_core::Math,
        _: &fairyflow_core::Settings,
    ) -> Arc<fairyflow_core::MathMetrics> {
        Arc::default()
    }
    fn image_size(&self, _: &str) -> Result<(f64, f64), String> {
        Ok((10.0, 10.0))
    }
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
        ElementKind::Text(Text::new("x", fairyflow_core::TextStyle::default())),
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
    let stroke = Stroke::solid(Color::from_rgba8(0, 0, 0, 255), px(2));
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
    let ResolvedKind::Ellipse { fill, stroke } = &out.elements[0].kind else {
        panic!("expected an ellipse");
    };
    assert_eq!(
        fill.as_ref().unwrap().first_color().rgba8(),
        [50, 0, 0, 255]
    );
    let stroke = stroke.as_ref().unwrap();
    assert_eq!(stroke.color.rgba8(), [150, 0, 0, 255]);
    assert_eq!(stroke.width, px(4));
}

#[test]
fn a_line_animates_its_stroke_width() {
    let stroke = Stroke::solid(Color::from_rgba8(0, 0, 0, 255), px(2));
    let line = Element::new(
        ElementId::new("path", 21),
        at(0, 0),
        ElementKind::Path(Path::line((px(10), px(0)), stroke)),
    )
    .with_track(Property::StrokeWidth, ramp(2.0, 6.0));
    let out = resolve(vec![line], 0, 500.0);
    let ResolvedKind::Path { stroke, .. } = &out.elements[0].kind else {
        panic!("expected a path");
    };
    assert_eq!(stroke.as_ref().unwrap().width, px(4));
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

fn two_segments_lifetime(from: Option<u64>, to: Option<u64>) -> fairyflow_core::Lifetime {
    fairyflow_core::Lifetime {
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
        ElementKind::Group(fairyflow_core::Group::run(
            fairyflow_core::Direction::Column,
            fairyflow_core::Ratio::from_ten_thousandths(0),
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

// Steps and progress (feature 022).

/// A scene of five segments where the fourth animates for a second, and one rect per
/// expression in `texts`, each placed at `x = <expression> * 1000`.
fn progress_scene(texts: &[&str]) -> Scene {
    use fairyflow_core::{Expr, PropKey};
    let mut elements: Vec<Element> = texts
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let expr = Expr::parse(&format!("({text}) * 1000"), PropKey::X)
                .unwrap_or_else(|e| panic!("{text}: {e}"));
            rect(i as u64 + 1, at(0, 0)).with_expr(PropKey::X, expr)
        })
        .collect();
    let id = texts.len() as u64 + 1;
    elements.push(
        rect(id, at(0, 0)).with_track(Property::Y, vec![number(4, 0, 0.0), number(4, 1000, 10.0)]),
    );
    let segments = (1..=5)
        .map(|n| Segment::new(SegmentId::new(n), None))
        .collect();
    let scene =
        Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), elements).with_segments(segments);
    scene.validate().unwrap();
    scene
}

fn reads(scene: &Scene, place: &fairyflow_core::Place, segment: usize, t: f64) -> Vec<f64> {
    let resolved = fairyflow_core::evaluate_with(
        scene,
        &Settings::default(),
        segment,
        t,
        &Fake,
        &fairyflow_core::NoCalls,
        place,
        false,
    );
    assert!(
        resolved.diagnostics.is_empty(),
        "{:?}",
        resolved.diagnostics
    );
    (1..)
        .map_while(|n| resolved.get(&rect_id(n)))
        .map(|e| e.local.x / 1000.0)
        .collect()
}

#[test]
fn scene_progress_moves_through_the_steps_and_during_an_animated_one() {
    let scene = progress_scene(&["scene.step", "scene.steps", "scene.progress"]);
    let place = fairyflow_core::Place::alone(&scene);
    let at = |segment, t| {
        let all = reads(&scene, &place, segment, t);
        (all[0], all[1], all[2])
    };
    assert_eq!(at(0, 0.0), (0.0, 5.0, 0.0));
    close(at(2, 0.0).2, 2.0 / 4.0);
    // Segment 3 (index 3) animates for 1000 ms: halfway, and at its end.
    close(at(3, 500.0).2, 2.5 / 4.0);
    close(at(3, 1000.0).2, 3.0 / 4.0);
    close(at(4, 0.0).2, 1.0);
}

#[test]
fn a_scene_of_one_step_is_at_full_progress() {
    let scene = Scene::new(
        SceneId::parse("a").unwrap(),
        "a".to_string(),
        vec![{
            let expr =
                fairyflow_core::Expr::parse("scene.progress * 1000", fairyflow_core::PropKey::X)
                    .unwrap();
            rect(1, at(0, 0)).with_expr(fairyflow_core::PropKey::X, expr)
        }],
    );
    let resolved = evaluate(&scene, &Settings::default(), 0, 0.0, &Fake);
    close(resolved.get(&rect_id(1)).unwrap().local.x, 1000.0);
}

#[test]
fn deck_values_count_across_scenes() {
    let scene = progress_scene(&[
        "deck.scene",
        "deck.scenes",
        "deck.step",
        "deck.steps",
        "deck.progress",
    ]);
    let place = fairyflow_core::Place {
        scene_index: 2,
        scene_count: 3,
        steps_before: 4,
        deck_steps: 8,
    };
    // The scene has five steps of its own; this is its first one.
    let all = reads(&scene, &place, 0, 0.0);
    assert_eq!(&all[..4], &[2.0, 3.0, 4.0, 8.0]);
    close(all[4], 4.0 / 7.0);
}

#[test]
fn a_misspelled_member_is_refused_when_the_expression_is_checked() {
    let scene = progress_scene(&[]);
    let id = rect_id(1);
    let error = fairyflow_core::expr::scope::check(
        &scene,
        &Settings::default(),
        &id,
        fairyflow_core::PropKey::X,
        "deck.progres * slide.w",
    )
    .unwrap_err();
    assert!(error.message.contains("progres"), "{}", error.message);
    // A progress is not a number by itself.
    assert!(
        fairyflow_core::expr::scope::check(
            &scene,
            &Settings::default(),
            &id,
            fairyflow_core::PropKey::X,
            "deck"
        )
        .is_err()
    );
}

#[test]
fn a_documents_place_counts_the_steps_of_earlier_scenes_in_manifest_order() {
    let scene = |name: &str, steps: u64| {
        let segments = (1..=steps)
            .map(|n| Segment::new(SegmentId::new(n), None))
            .collect();
        Scene::new(SceneId::parse(name).unwrap(), name.to_string(), vec![]).with_segments(segments)
    };
    let document = fairyflow_core::Document::new(
        Settings::default(),
        vec![scene("a", 2), scene("b", 3), scene("c", 1)],
    )
    .unwrap();
    let place = document.place_of(&SceneId::parse("c").unwrap()).unwrap();
    assert_eq!(
        (
            place.scene_index,
            place.scene_count,
            place.steps_before,
            place.deck_steps
        ),
        (2, 3, 5, 6)
    );
    assert!(document.place_of(&SceneId::parse("zz").unwrap()).is_none());
}

#[test]
fn a_dash_track_alone_gives_a_shape_no_stroke() {
    let element = rect(1, at(0, 0)).with_track(
        Property::Dash,
        vec![Key {
            seg: SegmentId::new(1),
            at: 0,
            v: Value::Dash([px(12), px(6)].into()),
            ease: Ease::Linear,
        }],
    );
    let out = resolve(vec![element], 0, 0.0);
    let ResolvedKind::Rect { stroke, .. } = &out.elements[0].kind else {
        panic!("expected a rect");
    };
    assert_eq!(*stroke, None);
}

#[test]
fn dashes_follow_their_keys_and_a_bound_offset() {
    use fairyflow_core::{Expr, PropKey};
    let stroke = Stroke {
        dash: vec![px(2), px(2)],
        ..Stroke::solid(Color::from_rgba8(0, 0, 0, 255), px(3))
    };
    let shape = |n: u64| {
        Element::new(
            ElementId::new("ellipse", n),
            at(0, 0),
            ElementKind::Ellipse(Ellipse::new((px(10), px(10)), None, Some(stroke.clone()))),
        )
    };
    let keyed = shape(1)
        .with_track(Property::DashOffset, ramp(0.0, 36.0))
        .with_track(
            Property::Dash,
            vec![Key {
                seg: SegmentId::new(1),
                at: 0,
                v: Value::Dash([px(12), px(6)].into()),
                ease: Ease::Linear,
            }],
        );
    // An offset may follow the element's own width, which is no cycle.
    let expr = Expr::parse(
        "self.stroke_width * 4 + ids.ellipse1.dash_offset",
        PropKey::DashOffset,
    );
    let bound = shape(2).with_expr(PropKey::DashOffset, expr.unwrap());
    let out = resolve(vec![keyed, bound], 0, 500.0);
    let drawn = |index: usize| out.elements[index].kind.stroke().unwrap().clone();
    assert_eq!(drawn(0).dash.to_vec(), [12.0, 6.0]);
    close(drawn(0).dash_offset, 18.0);
    close(drawn(1).dash_offset, 30.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
}

// ----- Carry (feature 035) -----

/// A component with a `theta` parameter of 7 and a carry from the previous segment, whose bake
/// holds `theta` = 10, 20, 30 and `label` = "a" at the three segments.
fn carry_scene(carry: &str, ty: fairyflow_core::VarType) -> Scene {
    use fairyflow_core::bake::TimePoint;
    use fairyflow_core::component::Output;
    use fairyflow_core::component::bake::{BakeSegment, ComponentBake, OutputRun, RunBody};
    use fairyflow_core::{Component, Expr, OutputValue, Param, VarType};
    let number = |n: f64| Value::Number(Ratio::from_f64(n).unwrap());
    let mut component = Component::new("gate", px(100), px(100));
    let mut param = Param::constant("theta", VarType::Number, number(7.0));
    param.carry = Some(Expr::parse_for_variable(carry, number(0.0)).unwrap());
    let _ = ty;
    component.params = vec![param];
    component.bake = Some(ComponentBake {
        segments: [10.0, 20.0, 30.0]
            .iter()
            .map(|n| BakeSegment {
                runs: vec![OutputRun {
                    start: TimePoint::Frame(0),
                    body: RunBody::Held {
                        output: Output {
                            values: vec![
                                OutputValue::new("label", Value::Str("a".into())),
                                OutputValue::new("theta", number(*n)),
                            ],
                            ..Output::default()
                        },
                    },
                }],
            })
            .collect(),
    });
    let element = Element::new(
        ElementId::new("component", 1),
        at(0, 0),
        ElementKind::Component(component),
    )
    .with_name("q");
    Scene::new(SceneId::parse("s").unwrap(), "s".to_string(), vec![element]).with_segments(vec![
        Segment::new(SegmentId::new(1), None),
        Segment::new(SegmentId::new(2), None),
        Segment::new(SegmentId::new(3), None),
    ])
}

fn theta_at(scene: &Scene, segment: usize) -> f64 {
    let inputs = fairyflow_core::eval::component_inputs(
        scene,
        &Settings::default(),
        segment,
        0.0,
        &Fake,
        &fairyflow_core::NoCalls,
        &fairyflow_core::Place::alone(scene),
        &ElementId::new("component", 1),
    )
    .unwrap();
    match &inputs.params[0].1 {
        fairyflow_core::component::ParamArg::Scalar(v) => v.as_number().unwrap(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_carry_wins_where_it_reads_something_and_the_own_value_stands_elsewhere() {
    let scene = carry_scene(
        "self.outputs.previous.theta",
        fairyflow_core::VarType::Number,
    );
    // Nothing before the first segment: the parameter's own value.
    assert_eq!(theta_at(&scene, 0), 7.0);
    assert_eq!(theta_at(&scene, 1), 10.0);
    assert_eq!(theta_at(&scene, 2), 20.0);
}

#[test]
fn a_carry_of_the_wrong_type_leaves_the_own_value() {
    let scene = carry_scene(
        "self.outputs.previous.label",
        fairyflow_core::VarType::Number,
    );
    assert_eq!(theta_at(&scene, 1), 7.0);
}
