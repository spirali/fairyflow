//! The resolver with bound properties and variables (feature 017).

use fairyflow_core::eval::{NullMeasurer, evaluate_with};
use fairyflow_core::expr::EvalValue;
use fairyflow_core::expr::{Expr, Problem};
use fairyflow_core::path_end::{Head, PathEnd, straight_body};
use fairyflow_core::{CallSite, Calls, Moment, NoCalls, Reader, SiteOwner};
use fairyflow_core::{
    Color, Coord, Diagnostic, Direction, Document, Ease, Element, ElementId, ElementKind, Group,
    Key, Lifetime, Op, OpError, Origin, Path, Place, Placement, PropKey, Property, Ratio, Rect,
    ResolvedScene, Scene, SceneId, Segment, SegmentId, Settings, Stroke, Transform, Value, VarType,
    VarValue, Variable, evaluate,
};
use std::cell::RefCell;

mod support;
use support::px;

fn ratio(value: f64) -> Ratio {
    Ratio::from_f64(value).unwrap()
}

fn number(value: f64) -> Value {
    Value::Number(ratio(value))
}

fn rect(n: u64, x: i32, y: i32, w: i32, h: i32) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::at(px(x), px(y)),
        ElementKind::Rect(Rect::new(
            (px(w), px(h)),
            Color::from_rgba8(1, 2, 3, 255),
            None,
            Coord::ZERO,
        )),
    )
    .with_name(format!("r{n}"))
}

fn auto_rect(n: u64, w: i32, h: i32) -> Element {
    rect(n, 0, 0, w, h).with_placement(Placement::Auto { align: None })
}

fn group(n: u64, x: i32, y: i32, group: Group, children: Vec<Element>) -> Element {
    Element::new(
        ElementId::new("group", n),
        Placement::at(px(x), px(y)),
        ElementKind::Group(group),
    )
    .with_name(format!("g{n}"))
    .with_children(children)
}

/// A bound property; `fallback` is what a failing expression falls back to.
fn bind(element: Element, key: PropKey, text: &str, fallback: f64) -> Element {
    let expr = Expr::parse(text, key)
        .unwrap_or_else(|e| panic!("{text}: {e}"))
        .with_fallback(number(fallback));
    element.with_expr(key, expr)
}

fn bind_point(element: Element, key: PropKey, text: &str, fallback: (i32, i32)) -> Element {
    let expr = Expr::parse(text, key)
        .unwrap()
        .with_fallback(Value::Point(px(fallback.0), px(fallback.1)));
    element.with_expr(key, expr)
}

fn keys(points: &[(u32, f64)]) -> Vec<Key> {
    points
        .iter()
        .map(|(at, v)| Key {
            seg: SegmentId::new(1),
            at: *at,
            v: number(*v),
            ease: Ease::Linear,
        })
        .collect()
}

fn scene(elements: Vec<Element>) -> Scene {
    Scene::new(SceneId::parse("s").unwrap(), "s".to_string(), elements)
}

fn eval_at(scene: &Scene, t: f64) -> ResolvedScene {
    evaluate(scene, &Settings::default(), 0, t, &NullMeasurer)
}

fn local(resolved: &ResolvedScene, id: &ElementId) -> (f64, f64) {
    let e = resolved.get(id).unwrap();
    (e.local.x, e.local.y)
}

fn rect_id(n: u64) -> ElementId {
    ElementId::new("rect", n)
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 0.01,
        "{actual} is not {expected}"
    );
}

fn problems(resolved: &ResolvedScene) -> Vec<(String, String, Problem)> {
    resolved
        .diagnostics
        .iter()
        .filter_map(|d| match d {
            Diagnostic::Expression {
                element,
                property,
                problem,
            } => Some((
                element.as_ref().map_or(String::new(), ToString::to_string),
                property.clone(),
                problem.clone(),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn a_property_follows_another_elements_keyed_property() {
    let title = rect(1, 0, 100, 10, 10).with_track(
        Property::Y,
        keys(&[(0, 100.0), (1000, 300.0), (2000, 200.0)]),
    );
    let label = bind(rect(2, 0, 0, 10, 10), PropKey::Y, "r1.y + 50", 150.0);
    let scene = scene(vec![title, label]);
    for (t, expected) in [
        (0.0, 150.0),
        (500.0, 250.0),
        (1000.0, 350.0),
        (1500.0, 300.0),
    ] {
        let resolved = eval_at(&scene, t);
        close(local(&resolved, &rect_id(2)).1, expected);
        assert!(problems(&resolved).is_empty());
    }
}

#[test]
fn a_size_can_read_itself_without_a_cycle() {
    let r = bind(rect(1, 0, 0, 80, 10), PropKey::X, "r1.w / 2", 0.0);
    let resolved = eval_at(&scene(vec![r]), 0.0);
    close(local(&resolved, &rect_id(1)).0, 40.0);
    assert!(problems(&resolved).is_empty());
}

#[test]
fn two_properties_that_read_each_other_are_a_cycle_that_uses_the_fallbacks() {
    let a = bind(rect(1, 0, 0, 10, 10), PropKey::X, "r2.x", 7.0);
    let b = bind(rect(2, 0, 0, 10, 10), PropKey::X, "r1.x", 9.0);
    let scene = scene(vec![a, b]);
    let resolved = eval_at(&scene, 0.0);
    let found = problems(&resolved);
    assert!(
        found
            .iter()
            .any(|(e, p, pr)| e == "rect1" && p == "x" && *pr == Problem::Cycle),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|(e, p, pr)| e == "rect2" && p == "x" && *pr == Problem::Cycle),
        "{found:?}"
    );
    close(local(&resolved, &rect_id(1)).0, 7.0);
    close(local(&resolved, &rect_id(2)).0, 9.0);
    let error = scene.validate().unwrap_err();
    let text = error.to_string();
    assert!(text.contains("r1.x") && text.contains("r2.x"), "{text}");
}

#[test]
fn a_cycle_through_edges_and_positions_is_found_too() {
    // x depends on the other's right edge, which depends on its own x.
    let a = bind(rect(1, 0, 0, 10, 10), PropKey::X, "r2.right", 1.0);
    let b = bind(rect(2, 0, 0, 10, 10), PropKey::X, "r1.left", 2.0);
    let resolved = eval_at(&scene(vec![a, b]), 0.0);
    assert!(
        problems(&resolved)
            .iter()
            .any(|(_, _, problem)| *problem == Problem::Cycle)
    );
}

#[test]
fn a_child_sized_by_its_parent_is_a_cycle_in_an_auto_sized_group_only() {
    let child = |n| bind(auto_rect(n, 10, 10), PropKey::W, "fill", 55.0);
    let auto_sized = group(1, 0, 0, Group::default(), vec![child(1)]);
    let resolved = eval_at(&scene(vec![auto_sized]), 0.0);
    assert!(
        problems(&resolved)
            .iter()
            .any(|(e, _, p)| e == "rect1" && *p == Problem::Cycle),
        "{:?}",
        problems(&resolved)
    );

    let fixed = group(
        1,
        0,
        0,
        Group::default()
            .with_size(Some(px(300)), Some(px(100)))
            .with_padding(px(20)),
        vec![child(1)],
    );
    let resolved = eval_at(&scene(vec![fixed]), 0.0);
    assert!(problems(&resolved).is_empty(), "{:?}", problems(&resolved));
    let size = resolved.get(&rect_id(1)).unwrap().local_bounds;
    close(size.w, 260.0);
}

#[test]
fn geometry_is_read_in_the_readers_parent_coordinates() {
    // `box` sits in a group turned a quarter turn about its own origin; `badge` is a sibling
    // of that group and reads the box's top right corner on the slide.
    let boxed = rect(1, 10, 20, 100, 40);
    let turned = group(1, 200, 100, Group::default(), vec![boxed]).with_transform(
        Transform::new(Ratio::ONE, Ratio::ONE, px(90), Ratio::ONE)
            .with_pivot((ratio(0.0), ratio(0.0))),
    );
    let badge = bind_point(rect(2, 0, 0, 4, 4), PropKey::Pos, "g1.r1.top_right", (0, 0));
    let resolved = eval_at(&scene(vec![turned, badge]), 0.0);
    // The corner is at (110, 20) in the group. The group turns a quarter about the top left of
    // its content, (10, 20): that corner lands at (10, 120), and the group sits at (200, 100).
    let (x, y) = local(&resolved, &rect_id(2));
    close(x, 210.0);
    close(y, 220.0);
}

#[test]
fn a_dead_element_is_read_as_if_alive() {
    let dead = rect(1, 0, 0, 10, 10)
        .with_lifetime(Lifetime {
            from: Some(SegmentId::new(2)),
            to: None,
        })
        .with_track(Property::X, keys(&[(0, 40.0), (800, 60.0)]));
    let reader = bind(rect(2, 0, 0, 10, 10), PropKey::X, "r1.x", 1.0);
    let scene = scene(vec![dead, reader]).with_segments(vec![
        Segment::new(SegmentId::new(1), Some("a".to_string())),
        Segment::new(SegmentId::new(2), None),
    ]);
    // In segment 1 the first rect is not alive, and the reader still sees its keyed value.
    let resolved = evaluate(&scene, &Settings::default(), 0, 400.0, &NullMeasurer);
    assert!(!resolved.get(&rect_id(1)).unwrap().alive);
    close(local(&resolved, &rect_id(2)).0, 50.0);
    assert!(problems(&resolved).is_empty());
}

#[test]
fn a_failing_expression_uses_its_fallback_and_says_why() {
    let cases = [
        ("nosuch.x", Problem::Unresolved("nosuch".to_string())),
        ("1 / 0", Problem::NonFinite),
        ("sqrt(-1)", Problem::NonFinite),
    ];
    for (text, expected) in cases {
        let r = bind(rect(1, 0, 0, 10, 10), PropKey::X, text, 33.0);
        let resolved = eval_at(&scene(vec![r]), 0.0);
        close(local(&resolved, &rect_id(1)).0, 33.0);
        assert_eq!(
            problems(&resolved),
            vec![("rect1".to_string(), "x".to_string(), expected)],
            "{text}"
        );
    }
}

#[test]
fn a_result_out_of_range_is_clamped_with_a_diagnostic() {
    let r = bind(rect(1, 0, 0, 10, 10), PropKey::Opacity, "1.4", 1.0);
    let resolved = eval_at(&scene(vec![r]), 0.0);
    close(resolved.get(&rect_id(1)).unwrap().local.opacity, 1.0);
    assert_eq!(
        problems(&resolved),
        vec![("rect1".to_string(), "opacity".to_string(), Problem::Clamped)]
    );
}

#[test]
fn a_binding_of_the_wrong_type_is_reported() {
    let r = bind_point(rect(1, 0, 0, 10, 10), PropKey::Pos, "5", (9, 9));
    let resolved = eval_at(&scene(vec![r]), 0.0);
    close(local(&resolved, &rect_id(1)).0, 9.0);
    assert!(matches!(problems(&resolved)[0].2, Problem::Type(_)));
}

#[test]
fn the_origin_decides_which_point_x_places() {
    let plain = rect(1, 100, 0, 40, 10);
    let centered = rect(2, 100, 0, 40, 10).with_transform(
        Transform::identity().with_origin(Some(Origin::Fraction(ratio(0.5), ratio(0.5)))),
    );
    let resolved = eval_at(&scene(vec![plain, centered]), 0.0);
    close(resolved.get(&rect_id(1)).unwrap().bounds.x, 100.0);
    close(resolved.get(&rect_id(2)).unwrap().bounds.x, 80.0);
    close(resolved.get(&rect_id(2)).unwrap().bounds.y, -5.0);
}

#[test]
fn a_bound_x_follows_the_origin_too() {
    let centered = bind(rect(1, 0, 0, 40, 10), PropKey::X, "100", 0.0).with_transform(
        Transform::identity().with_origin(Some(Origin::Fraction(ratio(0.5), ratio(0.0)))),
    );
    let resolved = eval_at(&scene(vec![centered]), 0.0);
    close(resolved.get(&rect_id(1)).unwrap().bounds.x, 80.0);
    // Other elements read the position of the origin, not the box.
    let reader = bind(rect(2, 0, 0, 1, 1), PropKey::X, "r1.x", 0.0);
    let centered = bind(rect(1, 0, 0, 40, 10), PropKey::X, "100", 0.0).with_transform(
        Transform::identity().with_origin(Some(Origin::Fraction(ratio(0.5), ratio(0.0)))),
    );
    let resolved = eval_at(&scene(vec![centered, reader]), 0.0);
    close(local(&resolved, &rect_id(2)).0, 100.0);
}

#[test]
fn rotation_turns_about_the_pivot_fractions() {
    let turned = |pivot: (f64, f64)| {
        rect(1, 0, 0, 100, 100).with_transform(
            Transform::new(Ratio::ONE, Ratio::ONE, px(90), Ratio::ONE)
                .with_pivot((ratio(pivot.0), ratio(pivot.1))),
        )
    };
    let about_center = eval_at(&scene(vec![turned((0.5, 0.5))]), 0.0);
    let b = about_center.get(&rect_id(1)).unwrap().bounds;
    close(b.x, 0.0);
    close(b.y, 0.0);
    let about_corner = eval_at(&scene(vec![turned((0.0, 0.0))]), 0.0);
    let b = about_corner.get(&rect_id(1)).unwrap().bounds;
    close(b.x, -100.0);
    close(b.y, 0.0);
}

#[test]
fn a_pivot_expression_reads_geometry_in_the_elements_own_coordinates() {
    // An open path turned about its own start node, inside a moved and turned group.
    let shape = fairyflow_core::Shape::new(
        vec![
            fairyflow_core::Node::corner(px(10), px(20)),
            fairyflow_core::Node::corner(px(110), px(20)),
        ],
        false,
    );
    let hand = Element::new(
        ElementId::new("path", 1),
        Placement::at(px(0), px(0)),
        ElementKind::Path(Path::new(
            shape,
            None::<fairyflow_core::Paint>,
            Some(Stroke::solid(Color::from_rgba8(1, 1, 1, 255), px(2))),
        )),
    )
    .with_name("hand")
    .with_transform(Transform::new(Ratio::ONE, Ratio::ONE, px(90), Ratio::ONE));
    let hand = bind_point(hand, PropKey::Pivot, "self.start", (0, 0));
    let outer = group(1, 300, 200, Group::default(), vec![hand]).with_transform(Transform::new(
        Ratio::ONE,
        Ratio::ONE,
        px(30),
        Ratio::ONE,
    ));
    let resolved = eval_at(&scene(vec![outer]), 0.0);
    let element = resolved.get(&ElementId::new("path", 1)).unwrap();
    // The pivot is the start node (10, 20) in the path's own coordinates.
    close(element.local.pivot_x, 10.0);
    close(element.local.pivot_y, 20.0);
    // The start node stays where it was while the path turns about it: in the group it is
    // still at (10, 20), so on the slide it is where the group puts that point.
    let start = element.transform.apply(10.0, 20.0);
    let expected = resolved
        .get(&ElementId::new("group", 1))
        .unwrap()
        .transform
        .apply(10.0, 20.0);
    close(start.0, expected.0);
    close(start.1, expected.1);
    // And the far end really turned: a quarter turn about the start, then the group's turn.
    let far = element.transform.apply(110.0, 20.0);
    let far_expected = resolved
        .get(&ElementId::new("group", 1))
        .unwrap()
        .transform
        .apply(10.0, 120.0);
    close(far.0, far_expected.0);
    close(far.1, far_expected.1);
}

#[test]
fn only_a_bound_axis_leaves_the_other_automatic() {
    let parent = |child: Element| {
        group(
            1,
            0,
            0,
            Group::default()
                .with_size(Some(px(400)), Some(px(200)))
                .with_align((ratio(0.5), ratio(0.5))),
            vec![child],
        )
    };
    // Automatic: centered in the 400 by 200 box.
    let free = eval_at(&scene(vec![parent(auto_rect(1, 100, 50))]), 0.0);
    assert_eq!(local(&free, &rect_id(1)), (150.0, 75.0));
    // Only x is bound; y stays automatic.
    let only_x = bind(auto_rect(1, 100, 50), PropKey::X, "10", 0.0);
    let resolved = eval_at(&scene(vec![parent(only_x)]), 0.0);
    assert_eq!(local(&resolved, &rect_id(1)), (10.0, 75.0));
    // A bound position pair takes both axes.
    let both = bind_point(auto_rect(1, 100, 50), PropKey::Pos, "(10, 20)", (0, 0));
    let resolved = eval_at(&scene(vec![parent(both)]), 0.0);
    assert_eq!(local(&resolved, &rect_id(1)), (10.0, 20.0));
}

#[test]
fn layout_settings_can_follow_a_variable_that_is_keyed() {
    let column = Group::run(Direction::Column, ratio(0.0), Coord::ZERO, true);
    let gap_from_var = bind(
        group(
            1,
            0,
            0,
            column,
            vec![auto_rect(1, 10, 10), auto_rect(2, 10, 10)],
        ),
        PropKey::Gap,
        "vars.spacing",
        0.0,
    );
    let wrapper = group(2, 0, 0, Group::default(), vec![gap_from_var]).with_var(
        "spacing",
        Variable {
            ty: VarType::Number,
            value: VarValue::Keys(keys(&[(0, 10.0), (1000, 30.0)])),
        },
    );
    // `vars` reads the variables of the group that contains the element: here the wrapper.
    let wrapper = {
        let mut w = wrapper;
        // Spell it with the explicit parent so the lookup is not by bare name.
        let inner = w.children()[0].clone();
        let inner = bind(inner, PropKey::Gap, "parent.vars.spacing", 0.0);
        w = w.with_children(vec![inner]);
        w
    };
    let scene = scene(vec![wrapper]);
    for (t, gap) in [(0.0, 10.0), (500.0, 20.0), (1000.0, 30.0)] {
        let resolved = eval_at(&scene, t);
        close(local(&resolved, &rect_id(2)).1, 10.0 + gap);
    }
}

#[test]
fn padding_can_be_bound() {
    let g = bind(
        group(
            1,
            0,
            0,
            Group::default().with_size(Some(px(100)), Some(px(100))),
            vec![auto_rect(1, 20, 20)],
        ),
        PropKey::Padding,
        "10 + 5",
        0.0,
    );
    let resolved = eval_at(&scene(vec![g]), 0.0);
    // Centered in the content box, which starts at the padding.
    close(local(&resolved, &rect_id(1)).0, 40.0);
}

#[test]
fn an_expression_can_read_where_a_row_put_its_child() {
    let row = Group::run(Direction::Row, ratio(0.0), px(10), true);
    let g = group(
        1,
        100,
        0,
        row,
        vec![auto_rect(1, 30, 10), auto_rect(2, 30, 10)],
    );
    let follower = bind(rect(3, 0, 0, 5, 5), PropKey::X, "g1.r2.x", 0.0);
    let resolved = eval_at(&scene(vec![g, follower]), 0.0);
    // The second child is at 40 inside the row, which sits at 100.
    close(local(&resolved, &rect_id(3)).0, 140.0);
}

#[test]
fn variables_are_read_by_name_through_enclosing_groups() {
    let child = bind(rect(1, 0, 0, 10, 10), PropKey::X, "hours * 10", 0.0);
    let clock = group(1, 0, 0, Group::default(), vec![child])
        .with_var("hours", Variable::constant(VarType::Number, number(3.0)));
    let outside = bind(rect(2, 0, 0, 10, 10), PropKey::X, "g1.vars.hours + 1", 0.0);
    let resolved = eval_at(&scene(vec![clock, outside]), 0.0);
    close(local(&resolved, &rect_id(1)).0, 30.0);
    close(local(&resolved, &rect_id(2)).0, 4.0);
}

#[test]
fn a_variable_can_be_an_expression_over_another() {
    let g = group(1, 0, 0, Group::default(), vec![])
        .with_var("a", Variable::constant(VarType::Number, number(2.0)))
        .with_var(
            "b",
            Variable {
                ty: VarType::Number,
                value: VarValue::Expr(Expr::parse_for_variable("a * 5", number(0.0)).unwrap()),
            },
        );
    let reader = bind(rect(1, 0, 0, 1, 1), PropKey::X, "g1.vars.b", 0.0);
    let resolved = eval_at(&scene(vec![g, reader]), 0.0);
    close(local(&resolved, &rect_id(1)).0, 10.0);
}

#[test]
fn slide_variables_are_the_outermost_scope() {
    let reader = bind(rect(1, 0, 0, 1, 1), PropKey::X, "margin * 2", 0.0);
    let scene = scene(vec![reader]).with_vars(
        [(
            "margin".to_string(),
            Variable::constant(VarType::Number, number(40.0)),
        )]
        .into(),
    );
    let resolved = eval_at(&scene, 0.0);
    close(local(&resolved, &rect_id(1)).0, 80.0);
}

#[test]
fn the_innermost_name_wins() {
    let inner = group(
        2,
        0,
        0,
        Group::default(),
        vec![bind(rect(1, 0, 0, 1, 1), PropKey::X, "n", 0.0)],
    )
    .with_var("n", Variable::constant(VarType::Number, number(2.0)));
    let outer = group(1, 0, 0, Group::default(), vec![inner])
        .with_var("n", Variable::constant(VarType::Number, number(1.0)));
    let resolved = eval_at(&scene(vec![outer]), 0.0);
    close(local(&resolved, &rect_id(1)).0, 2.0);
}

#[test]
fn a_variable_cycle_uses_the_fallback() {
    let variable = |text: &str| Variable {
        ty: VarType::Number,
        value: VarValue::Expr(Expr::parse_for_variable(text, number(5.0)).unwrap()),
    };
    let g = group(1, 0, 0, Group::default(), vec![])
        .with_var("a", variable("b"))
        .with_var("b", variable("a"));
    let reader = bind(rect(1, 0, 0, 1, 1), PropKey::X, "g1.vars.a", 0.0);
    let resolved = eval_at(&scene(vec![g, reader]), 0.0);
    close(local(&resolved, &rect_id(1)).0, 5.0);
    assert!(resolved.diagnostics.iter().any(|d| matches!(
        d,
        Diagnostic::Expression {
            problem: Problem::Cycle,
            ..
        }
    )));
}

fn document(elements: Vec<Element>) -> Document {
    Document::new(Settings::default(), vec![scene(elements)]).unwrap()
}

#[test]
fn ops_that_close_a_cycle_are_refused_and_name_both_properties() {
    let mut doc = document(vec![rect(1, 0, 0, 1, 1), rect(2, 0, 0, 1, 1)]);
    let scene_id = doc.scenes()[0].id().clone();
    let set = |n: u64, text: &str| Op::SetExpression {
        scene: scene_id.clone(),
        element: rect_id(n),
        key: PropKey::X,
        expr: Some(
            Expr::parse(text, PropKey::X)
                .unwrap()
                .with_fallback(number(0.0)),
        ),
    };
    doc.apply(set(1, "r2.x")).unwrap();
    let before = doc.clone();
    let error = doc.apply(set(2, "r1.x")).unwrap_err();
    let OpError::ReferenceCycle(names) = error else {
        panic!("{error:?}");
    };
    assert!(names.contains("r1.x") && names.contains("r2.x"), "{names}");
    assert_eq!(doc, before);
}

#[test]
fn a_file_with_a_cycle_loads_and_evaluates_with_fallbacks() {
    let a = bind(rect(1, 0, 0, 1, 1), PropKey::X, "r2.x", 3.0);
    let b = bind(rect(2, 0, 0, 1, 1), PropKey::X, "r1.x", 4.0);
    let text = fairyflow_core::format::write_scene(&scene(vec![a, b]));
    let loaded = fairyflow_core::format::parse_scene("s", &text).unwrap();
    let resolved = eval_at(&loaded, 0.0);
    close(local(&resolved, &rect_id(1)).0, 3.0);
    close(local(&resolved, &rect_id(2)).0, 4.0);
    assert!(!problems(&resolved).is_empty());
}

#[test]
fn expressions_and_keys_exclude_each_other() {
    let mut doc = document(vec![
        rect(1, 0, 0, 1, 1).with_track(Property::X, keys(&[(0, 1.0)])),
    ]);
    let scene_id = doc.scenes()[0].id().clone();
    let error = doc
        .apply(Op::SetExpression {
            scene: scene_id,
            element: rect_id(1),
            key: PropKey::X,
            expr: Some(
                Expr::parse("5", PropKey::X)
                    .unwrap()
                    .with_fallback(number(0.0)),
            ),
        })
        .unwrap_err();
    assert!(matches!(error, OpError::InvalidBinding(_)), "{error:?}");
}

#[test]
fn a_pinned_paths_end_can_be_bound() {
    let arrow = Element::new(
        ElementId::new("path", 11),
        Placement::at(px(0), px(0)),
        ElementKind::Path(Path::arrow(
            PathEnd::at(px(100), px(0)),
            straight_body(),
            Stroke::solid(Color::from_rgba8(1, 1, 1, 255), px(2)),
            Head::none(),
            Head::none(),
        )),
    );
    let arrow = bind_point(arrow, PropKey::End, "r1.center", (100, 0));
    let target = rect(1, 300, 200, 100, 40);
    let resolved = eval_at(&scene(vec![arrow, target]), 0.0);
    let element = resolved.get(&ElementId::new("path", 11)).unwrap();
    let fairyflow_core::ResolvedKind::Path {
        ends: Some(ends), ..
    } = &element.kind
    else {
        panic!("a path with ends");
    };
    let end = element.transform.apply(ends.end.0, ends.end.1);
    close(end.0, 350.0);
    close(end.1, 220.0);
}

#[test]
fn evaluating_twice_gives_the_same_result() {
    let a = bind(rect(1, 0, 0, 10, 10), PropKey::X, "r2.right + 5", 0.0);
    let b = rect(2, 50, 0, 10, 10).with_track(Property::X, keys(&[(0, 0.0), (1000, 80.0)]));
    let scene = scene(vec![a, b]);
    assert_eq!(eval_at(&scene, 333.0), eval_at(&scene, 333.0));
}

fn variable_keys(ty: VarType, points: &[(u32, Value, Ease)]) -> Variable {
    Variable {
        ty,
        value: VarValue::Keys(
            points
                .iter()
                .map(|(at, v, ease)| Key {
                    seg: SegmentId::new(1),
                    at: *at,
                    v: v.clone(),
                    ease: *ease,
                })
                .collect(),
        ),
    }
}

#[test]
fn point_variables_blend_per_component_and_the_others_step() {
    let at = |x, y| Value::Point(px(x), px(y));
    let g = group(1, 0, 0, Group::default(), vec![])
        .with_var(
            "p",
            variable_keys(
                VarType::Point,
                &[
                    (0, at(0, 100), Ease::Linear),
                    (1000, at(100, 0), Ease::Linear),
                ],
            ),
        )
        .with_var(
            "on",
            variable_keys(
                VarType::Bool,
                &[
                    (0, Value::Bool(false), Ease::Linear),
                    (1000, Value::Bool(true), Ease::Linear),
                ],
            ),
        )
        .with_var(
            "word",
            variable_keys(
                VarType::Str,
                &[
                    (0, Value::Str("a".to_string()), Ease::EaseInOut),
                    (1000, Value::Str("bb".to_string()), Ease::EaseInOut),
                ],
            ),
        );
    let reader = bind_point(rect(1, 0, 0, 1, 1), PropKey::Pos, "g1.vars.p", (0, 0));
    let steps = bind(
        rect(2, 0, 0, 1, 1),
        PropKey::X,
        "if(g1.vars.on, 10, 20) + if(g1.vars.word == \"a\", 1, 2)",
        0.0,
    );
    let scene = scene(vec![g, reader, steps]);
    let mid = eval_at(&scene, 500.0);
    assert_eq!(local(&mid, &rect_id(1)), (50.0, 50.0));
    // Booleans and strings hold their earlier value until the next key.
    close(local(&mid, &rect_id(2)).0, 21.0);
    let end = eval_at(&scene, 1000.0);
    close(local(&end, &rect_id(2)).0, 12.0);
}

fn text_element(markup: &str) -> Element {
    Element::new(
        ElementId::new("text", 1),
        Placement::at(px(0), px(0)),
        ElementKind::Text(fairyflow_core::Text::new(
            markup,
            fairyflow_core::TextStyle::default(),
        )),
    )
    .with_name("readout")
}

fn shown_text(resolved: &ResolvedScene) -> String {
    match &resolved.get(&ElementId::new("text", 1)).unwrap().kind {
        fairyflow_core::ResolvedKind::Text { text } => text.markup().to_string(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn text_substitutions_show_variables_with_their_formats() {
    let clock = group(
        1,
        0,
        0,
        Group::default(),
        vec![text_element("{hours:02}:{minutes:.0f} of {total}")],
    )
    .with_var(
        "hours",
        variable_keys(
            VarType::Number,
            &[
                (0, number(3.0), Ease::Linear),
                (1000, number(6.0), Ease::Linear),
            ],
        ),
    )
    .with_var("minutes", Variable::constant(VarType::Number, number(30.4)))
    .with_var(
        "total",
        Variable::constant(VarType::Str, Value::Str("12".to_string())),
    );
    let scene = scene(vec![clock]);
    assert_eq!(shown_text(&eval_at(&scene, 0.0)), "03:30 of 12");
    assert_eq!(shown_text(&eval_at(&scene, 500.0)), "05:30 of 12");
    assert_eq!(shown_text(&eval_at(&scene, 1000.0)), "06:30 of 12");
}

#[test]
fn doubled_braces_are_braces_and_failures_keep_the_text_and_report() {
    let text = text_element("{{literal}} {nosuch}");
    let resolved = eval_at(&scene(vec![text]), 0.0);
    assert_eq!(shown_text(&resolved), "{literal} {nosuch}");
    assert!(
        problems(&resolved)
            .iter()
            .any(|(e, p, pr)| e == "text1" && p == "text" && matches!(pr, Problem::Unresolved(_)))
    );
}

#[test]
fn braces_in_code_survive_unless_they_name_something() {
    let code = Element::new(
        ElementId::new("code", 1),
        Placement::at(px(0), px(0)),
        ElementKind::Code(fairyflow_core::Code::new(
            "fn main() { let x = {n}; }",
            "rust",
            "base16-ocean.dark",
            fairyflow_core::style::code_text_style(),
        )),
    );
    let holder = group(1, 0, 0, Group::default(), vec![code])
        .with_var("n", Variable::constant(VarType::Number, number(7.0)));
    let resolved = eval_at(&scene(vec![holder]), 0.0);
    let fairyflow_core::ResolvedKind::Code { code } =
        &resolved.get(&ElementId::new("code", 1)).unwrap().kind
    else {
        panic!("code");
    };
    assert_eq!(code.source(), "fn main() { let x = 7; }");
}

// ---- User Story 4: points on paths and edges ------------------------------------

fn curved_path() -> Element {
    let shape = fairyflow_core::Shape::new(
        vec![
            fairyflow_core::Node::corner(px(0), px(0)),
            fairyflow_core::Node::new(
                (px(200), px(0)),
                Some((px(-60), px(0))),
                Some((px(60), px(0))),
                true,
            ),
            fairyflow_core::Node::corner(px(200), px(200)),
        ],
        false,
    );
    Element::new(
        ElementId::new("path", 1),
        Placement::at(px(50), px(40)),
        ElementKind::Path(Path::new(
            shape,
            None::<fairyflow_core::Paint>,
            Some(Stroke::solid(Color::from_rgba8(1, 1, 1, 255), px(2))),
        )),
    )
    .with_name("route")
}

fn read_point(resolved: &ResolvedScene, n: u64) -> (f64, f64) {
    let b = resolved.get(&rect_id(n)).unwrap().bounds;
    (b.x, b.y)
}

#[test]
fn at_follows_the_path_and_tangent_is_a_unit_vector() {
    let dots: Vec<Element> = (0..=50)
        .map(|i| {
            bind_point(
                rect(100 + i as u64, 0, 0, 1, 1),
                PropKey::Pos,
                &format!("route.at({})", i as f64 / 50.0),
                (0, 0),
            )
        })
        .collect();
    let aim = bind_point(
        rect(1, 0, 0, 1, 1),
        PropKey::Pos,
        "route.tangent(0.3)",
        (0, 0),
    );
    let mut elements = vec![curved_path(), aim];
    elements.extend(dots);
    let resolved = eval_at(&scene(elements), 0.0);
    assert!(
        resolved.diagnostics.is_empty(),
        "{:?}",
        resolved.diagnostics
    );
    // Every sampled point lies on the path (within half a pixel) and the ends are the ends.
    let start = read_point(&resolved, 100);
    close(start.0, 50.0);
    close(start.1, 40.0);
    let end = read_point(&resolved, 150);
    close(end.0, 250.0);
    close(end.1, 240.0);
    let segments = fairyflow_core::Shape::new(
        vec![
            fairyflow_core::Node::corner(px(0), px(0)),
            fairyflow_core::Node::new(
                (px(200), px(0)),
                Some((px(-60), px(0))),
                Some((px(60), px(0))),
                true,
            ),
            fairyflow_core::Node::corner(px(200), px(200)),
        ],
        false,
    )
    .segments();
    for n in 100..=150 {
        let (x, y) = read_point(&resolved, n);
        let near = segments
            .iter()
            .map(|s| {
                kurbo::ParamCurveNearest::nearest(s, kurbo::Point::new(x - 50.0, y - 40.0), 1e-3)
                    .distance_sq
                    .sqrt()
            })
            .fold(f64::MAX, f64::min);
        assert!(near < 0.5, "sample {n} is {near} px off the path");
    }
    let (tx, ty) = read_point(&resolved, 1);
    close((tx * tx + ty * ty).sqrt(), 1.0);
}

#[test]
fn edge_toward_from_inside_falls_back_with_a_diagnostic() {
    let target = rect(2, 0, 0, 100, 50);
    let arrow = bind_point(
        rect(1, 0, 0, 1, 1),
        PropKey::Pos,
        "r2.edge_toward(r2.center, 8)",
        (7, 9),
    );
    let resolved = eval_at(&scene(vec![target, arrow]), 0.0);
    assert_eq!(read_point(&resolved, 1), (7.0, 9.0));
    assert!(
        problems(&resolved)
            .iter()
            .any(|(e, p, pr)| e == "rect1" && p == "pos" && matches!(pr, Problem::Domain(_)))
    );
}

#[test]
fn ends_reading_the_other_end_cycle_but_reading_centers_does_not() {
    let make = |start: &str, end: &str| {
        let arrow = Element::new(
            ElementId::new("path", 1),
            Placement::at(px(0), px(0)),
            ElementKind::Path(Path::new(
                fairyflow_core::Shape::new(
                    vec![
                        fairyflow_core::Node::corner(px(0), px(0)),
                        fairyflow_core::Node::corner(px(10), px(10)),
                    ],
                    false,
                ),
                None::<fairyflow_core::Paint>,
                Some(Stroke::solid(Color::from_rgba8(1, 1, 1, 255), px(2))),
            )),
        )
        .with_name("arrow");
        let arrow = bind_point(arrow, PropKey::Pos, start, (0, 0));
        bind_point(arrow, PropKey::End, end, (10, 10))
    };
    let free = eval_at(
        &scene(vec![
            rect(2, 100, 100, 100, 50),
            rect(3, 500, 100, 100, 50),
            make(
                "r2.edge_toward(r3.center, 8)",
                "r3.edge_toward(r2.center, 8)",
            ),
        ]),
        0.0,
    );
    assert!(free.diagnostics.is_empty(), "{:?}", free.diagnostics);
    let cyclic = Scene::new(
        SceneId::parse("s").unwrap(),
        "s".to_string(),
        vec![make("arrow.end", "arrow.start")],
    );
    assert!(
        Document::new(Settings::default(), vec![cyclic]).is_err() || {
            let resolved = eval_at(&scene(vec![make("arrow.end", "arrow.start")]), 0.0);
            !resolved.diagnostics.is_empty()
        }
    );
}

/// A pinned path from `(0, 125)` to `(1000, 125)`, named `arrow`.
fn pinned_arrow() -> Element {
    Element::new(
        ElementId::new("path", 1),
        Placement::at(px(0), px(125)),
        ElementKind::Path(Path::arrow(
            PathEnd::at(px(1000), px(125)),
            straight_body(),
            Stroke::solid(Color::from_rgba8(1, 1, 1, 255), px(2)),
            Head::none(),
            Head::triangle(),
        )),
    )
    .with_name("arrow")
}

/// The start and end of `pinned_arrow` on the slide.
fn arrow_ends(resolved: &ResolvedScene) -> ((f64, f64), (f64, f64)) {
    let arrow = resolved.get(&ElementId::new("path", 1)).unwrap();
    let fairyflow_core::ResolvedKind::Path {
        ends: Some(ends), ..
    } = &arrow.kind
    else {
        panic!("the arrow is an open path");
    };
    let on_slide = |(x, y): (f64, f64)| arrow.transform.apply(x, y);
    (on_slide(ends.start), on_slide(ends.end))
}

#[test]
fn one_end_of_a_pinned_path_can_aim_at_the_other() {
    // The box spans x 500 to 600 around the line, so an end aimed at the other stops 8 pixels
    // outside the side facing it. This is what releasing an arrow end over an element binds.
    let cases = [
        (PropKey::End, "arrow.start", ((0.0, 125.0), (492.0, 125.0))),
        (PropKey::Pos, "arrow.end", ((608.0, 125.0), (1000.0, 125.0))),
    ];
    for (key, other, ends) in cases {
        let text = format!("r2.edge_toward({other}, 8)");
        let arrow = bind_point(pinned_arrow(), key, &text, (7, 9));
        let scene = scene(vec![rect(2, 500, 100, 100, 50), arrow]);
        assert_eq!(scene.validate(), Ok(()), "{key:?}");
        let resolved = eval_at(&scene, 0.0);
        assert!(
            resolved.diagnostics.is_empty(),
            "{:?}",
            resolved.diagnostics
        );
        let (start, end) = arrow_ends(&resolved);
        close(start.0, ends.0.0);
        close(start.1, ends.0.1);
        close(end.0, ends.1.0);
        close(end.1, ends.1.1);
    }
}

#[test]
fn an_end_can_aim_at_another_end_that_aims_at_an_element() {
    // The start is attached toward the end's box, and the end toward the start.
    let arrow = bind_point(
        pinned_arrow(),
        PropKey::Pos,
        "r2.edge_toward(r3.center, 8)",
        (7, 9),
    );
    let arrow = bind_point(
        arrow,
        PropKey::End,
        "r3.edge_toward(arrow.start, 8)",
        (7, 9),
    );
    let scene = scene(vec![
        rect(2, 100, 100, 100, 50),
        rect(3, 500, 100, 100, 50),
        arrow,
    ]);
    assert_eq!(scene.validate(), Ok(()));
    let (start, end) = arrow_ends(&eval_at(&scene, 0.0));
    close(start.0, 208.0);
    close(end.0, 492.0);
}

#[test]
fn pinned_path_ends_that_aim_at_each_other_are_still_a_cycle() {
    let arrow = bind_point(
        pinned_arrow(),
        PropKey::Pos,
        "r2.edge_toward(arrow.end, 8)",
        (7, 9),
    );
    let arrow = bind_point(
        arrow,
        PropKey::End,
        "r3.edge_toward(arrow.start, 8)",
        (7, 9),
    );
    let scene = scene(vec![
        rect(2, 100, 100, 100, 50),
        rect(3, 500, 100, 100, 50),
        arrow,
    ]);
    assert!(matches!(scene.validate(), Err(OpError::ReferenceCycle(_))));
}

// ----- Calls (feature 021) -----

/// Doubles its first number argument, and records every site it is called from.
#[derive(Default)]
struct Doubler {
    seen: RefCell<Vec<(CallSite, String)>>,
}

impl Calls for Doubler {
    fn call(
        &self,
        site: &CallSite,
        name: &str,
        args: &[EvalValue],
        _: Moment,
        _: &mut dyn Reader,
    ) -> Result<EvalValue, Problem> {
        self.seen
            .borrow_mut()
            .push((site.clone(), name.to_string()));
        match args {
            [EvalValue::Number(n)] => Ok(EvalValue::Number(n * 2.0)),
            _ => Err(Problem::Function("needs one number".to_string())),
        }
    }
    fn has(&self, _: &str) -> bool {
        true
    }
}

/// Fails the test if it is ever called.
struct Forbidden;

impl Calls for Forbidden {
    fn call(
        &self,
        _: &CallSite,
        name: &str,
        _: &[EvalValue],
        _: Moment,
        _: &mut dyn Reader,
    ) -> Result<EvalValue, Problem> {
        panic!("`{name}` must not be called");
    }
    fn has(&self, _: &str) -> bool {
        false
    }
}

fn with_calls(scene: &Scene, calls: &dyn Calls) -> ResolvedScene {
    evaluate_with(
        scene,
        &Settings::default(),
        0,
        0.0,
        &NullMeasurer,
        calls,
        &Place::alone(scene),
        false,
    )
}

/// A binding made without type checking, as a file with a call in it would load.
fn bound_y(text: &str) -> Scene {
    scene(vec![bind(rect(1, 0, 0, 10, 10), PropKey::Y, text, 7.0)])
}

#[test]
fn a_call_without_a_host_takes_the_fallback_with_a_missing_function_problem() {
    let scene = bound_y("wave(3)");
    let resolved = with_calls(&scene, &NoCalls);
    close(local(&resolved, &rect_id(1)).1, 7.0);
    assert_eq!(
        problems(&resolved),
        vec![(
            "rect1".to_string(),
            "y".to_string(),
            Problem::MissingFunction("wave".to_string())
        )]
    );
    // The plain `evaluate` has no host either.
    let plain = eval_at(&scene, 0.0);
    assert_eq!(problems(&plain), problems(&resolved));
}

#[test]
fn a_host_supplies_the_value() {
    let scene = bound_y("wave(3)");
    let host = Doubler::default();
    let resolved = with_calls(&scene, &host);
    close(local(&resolved, &rect_id(1)).1, 6.0);
    assert!(problems(&resolved).is_empty());
}

#[test]
fn calls_get_their_owner_and_pre_order_ordinal() {
    let scene = bound_y("f(g(1))");
    let host = Doubler::default();
    let resolved = with_calls(&scene, &host);
    close(local(&resolved, &rect_id(1)).1, 4.0);
    let owner = SiteOwner::Prop(rect_id(1), PropKey::Y);
    let seen = host.seen.borrow();
    // The inner call runs first, but ordinals follow the tree: outer 0, inner 1.
    assert_eq!(
        *seen,
        vec![
            (
                CallSite {
                    owner: owner.clone(),
                    ordinal: 1
                },
                "g".to_string()
            ),
            (CallSite { owner, ordinal: 0 }, "f".to_string()),
        ]
    );
}

#[test]
fn a_call_in_an_untaken_branch_is_never_made() {
    let scene = bound_y("if(false, f(1), 2)");
    let resolved = with_calls(&scene, &Forbidden);
    close(local(&resolved, &rect_id(1)).1, 2.0);
    assert!(problems(&resolved).is_empty());
}

#[test]
fn an_expression_without_external_calls_never_reaches_the_host() {
    let scene = bound_y("sin(0) + max(1, 2) * 3");
    let resolved = with_calls(&scene, &Forbidden);
    close(local(&resolved, &rect_id(1)).1, 6.0);
}

#[test]
fn a_function_error_is_a_problem_and_takes_the_fallback() {
    let scene = bound_y("wave((1, 2))");
    let resolved = with_calls(&scene, &Doubler::default());
    close(local(&resolved, &rect_id(1)).1, 7.0);
    assert_eq!(
        problems(&resolved)[0].2,
        Problem::Function("needs one number".to_string())
    );
}

// ----- Cycles through element arguments (feature 021) -----

type ReadRule = dyn Fn(&str, &[EvalValue], Moment, &mut dyn Reader) -> Result<EvalValue, Problem>;

struct Reading(Box<ReadRule>);

impl Calls for Reading {
    fn call(
        &self,
        _: &CallSite,
        name: &str,
        args: &[EvalValue],
        moment: Moment,
        reader: &mut dyn Reader,
    ) -> Result<EvalValue, Problem> {
        (self.0)(name, args, moment, reader)
    }
    fn has(&self, _: &str) -> bool {
        true
    }
}

fn reading(member: &'static str) -> Reading {
    Reading(Box::new(move |_, args, _, reader| match args {
        [EvalValue::Element(index)] => reader.member(*index, member, &[]),
        _ => Err(Problem::Function("one element".into())),
    }))
}

fn cycles(resolved: &ResolvedScene) -> Vec<String> {
    problems(resolved)
        .into_iter()
        .filter(|(_, _, p)| *p == Problem::Cycle)
        .map(|(e, p, _)| format!("{e}.{p}"))
        .collect()
}

#[test]
fn a_function_that_reads_its_own_elements_bottom_is_a_cycle() {
    let scene = scene(vec![bind(
        rect(1, 0, 100, 10, 10),
        PropKey::Y,
        "f(r1)",
        7.0,
    )]);
    let resolved = with_calls(&scene, &reading("bottom"));
    assert_eq!(cycles(&resolved), vec!["rect1.y".to_string()]);
    close(local(&resolved, &rect_id(1)).1, 7.0);
}

#[test]
fn reading_the_siblings_and_not_the_containers_size_is_not_a_cycle() {
    let row = group(
        1,
        0,
        0,
        Group::default(),
        vec![
            rect(1, 0, 0, 50, 10),
            bind(rect(2, 0, 0, 10, 10), PropKey::X, "f(g1.r1)", 7.0),
        ],
    );
    // `f` reads the first child's width, which depends on nothing in the row.
    let host = Reading(Box::new(|_, args, _, reader| match args {
        [EvalValue::Element(index)] => reader.member(*index, "w", &[]),
        _ => Err(Problem::Function("one element".into())),
    }));
    let resolved = with_calls(&scene(vec![row]), &host);
    assert!(cycles(&resolved).is_empty(), "{:?}", problems(&resolved));
    close(local(&resolved, &rect_id(2)).0, 50.0);
}

#[test]
fn reading_the_width_of_a_container_sized_by_its_children_is_a_cycle() {
    let row = group(
        1,
        0,
        0,
        Group::default(),
        vec![
            rect(1, 0, 0, 50, 10),
            bind(rect(2, 0, 0, 10, 10), PropKey::X, "f(parent)", 7.0),
        ],
    );
    let resolved = with_calls(&scene(vec![row]), &reading("w"));
    assert_eq!(cycles(&resolved), vec!["rect2.x".to_string()]);
    close(local(&resolved, &rect_id(2)).0, 7.0);
}

#[test]
fn a_function_that_reads_bottom_only_late_is_clean_early_and_a_cycle_later() {
    let host = Reading(Box::new(|_, args, moment, reader| match args {
        [EvalValue::Element(index)] if moment.t > 1000.0 => reader.member(*index, "bottom", &[]),
        _ => Ok(EvalValue::Number(1.0)),
    }));
    let scene = scene(vec![bind(
        rect(1, 0, 100, 10, 10),
        PropKey::Y,
        "f(r1)",
        7.0,
    )]);
    let place = Place::alone(&scene);
    let early = evaluate_with(
        &scene,
        &Settings::default(),
        0,
        0.0,
        &NullMeasurer,
        &host,
        &place,
        false,
    );
    assert!(cycles(&early).is_empty());
    let late = evaluate_with(
        &scene,
        &Settings::default(),
        0,
        1500.0,
        &NullMeasurer,
        &host,
        &place,
        false,
    );
    assert_eq!(cycles(&late), vec!["rect1.y".to_string()]);
}

fn stretched() -> Vec<Element> {
    vec![
        bind(auto_rect(1, 30, 10), PropKey::H, "fill", 55.0),
        auto_rect(2, 30, 40),
    ]
}

fn bounds_of(resolved: &ResolvedScene, id: &ElementId) -> (f64, f64) {
    let b = resolved.get(id).unwrap().local_bounds;
    (b.w, b.h)
}

#[test]
fn fill_across_a_row_needs_only_its_cross_size() {
    // Only the height is set: the width of the row is still measured from its children.
    let row = Group::run(Direction::Row, ratio(0.0), px(10), true).with_size(None, Some(px(100)));
    let resolved = eval_at(&scene(vec![group(1, 0, 0, row, stretched())]), 0.0);
    assert!(problems(&resolved).is_empty(), "{:?}", problems(&resolved));
    close(bounds_of(&resolved, &rect_id(1)).1, 100.0);

    let sized = Group::run(Direction::Row, ratio(0.0), px(10), true)
        .with_size(Some(px(200)), Some(px(100)));
    let resolved = eval_at(&scene(vec![group(1, 0, 0, sized, stretched())]), 0.0);
    assert!(problems(&resolved).is_empty(), "{:?}", problems(&resolved));
    close(bounds_of(&resolved, &rect_id(1)).1, 100.0);
}

#[test]
fn a_stretched_child_matches_its_tallest_sibling_in_an_unsized_row() {
    let row = Group::run(Direction::Row, ratio(0.0), px(10), true);
    let resolved = eval_at(&scene(vec![group(1, 0, 0, row, stretched())]), 0.0);
    assert!(problems(&resolved).is_empty(), "{:?}", problems(&resolved));
    close(bounds_of(&resolved, &rect_id(1)).1, 40.0);
}

#[test]
fn a_stretched_child_in_a_column_matches_the_widest_and_padding_is_not_added() {
    let children = vec![
        bind(auto_rect(1, 10, 30), PropKey::W, "fill", 0.0),
        auto_rect(2, 70, 30),
    ];
    let column = Group::run(Direction::Column, ratio(0.0), px(10), true).with_padding(px(10));
    let resolved = eval_at(&scene(vec![group(1, 0, 0, column, children)]), 0.0);
    assert!(problems(&resolved).is_empty(), "{:?}", problems(&resolved));
    close(bounds_of(&resolved, &rect_id(1)).0, 70.0);
    // Sized: the room is the box minus the padding on both sides.
    let children = vec![bind(auto_rect(1, 10, 30), PropKey::W, "fill", 0.0)];
    let column = Group::run(Direction::Column, ratio(0.0), px(10), true)
        .with_padding(px(10))
        .with_size(Some(px(200)), None);
    let resolved = eval_at(&scene(vec![group(1, 0, 0, column, children)]), 0.0);
    assert!(problems(&resolved).is_empty(), "{:?}", problems(&resolved));
    close(bounds_of(&resolved, &rect_id(1)).0, 180.0);
}

#[test]
fn rel_across_a_run_gives_a_share_of_the_extent() {
    let children = vec![
        bind(auto_rect(1, 30, 10), PropKey::H, "rel(0.5)", 0.0),
        auto_rect(2, 30, 40),
    ];
    let row = Group::run(Direction::Row, ratio(0.0), px(10), true);
    let resolved = eval_at(&scene(vec![group(1, 0, 0, row, children)]), 0.0);
    assert!(problems(&resolved).is_empty(), "{:?}", problems(&resolved));
    close(bounds_of(&resolved, &rect_id(1)).1, 20.0);
}

#[test]
fn when_every_child_stretches_the_fallbacks_decide_the_extent() {
    let children = vec![
        bind(auto_rect(1, 30, 10), PropKey::H, "fill", 55.0),
        bind(auto_rect(2, 30, 10), PropKey::H, "fill", 25.0),
    ];
    let row = Group::run(Direction::Row, ratio(0.0), px(10), true);
    let resolved = eval_at(&scene(vec![group(1, 0, 0, row, children)]), 0.0);
    assert!(problems(&resolved).is_empty(), "{:?}", problems(&resolved));
    close(bounds_of(&resolved, &rect_id(1)).1, 55.0);
    close(bounds_of(&resolved, &rect_id(2)).1, 55.0);
}

#[test]
fn reading_the_height_of_an_unsized_row_is_still_a_cycle() {
    let children = vec![
        bind(auto_rect(1, 30, 10), PropKey::H, "parent.h", 55.0),
        auto_rect(2, 30, 40),
    ];
    let row = Group::run(Direction::Row, ratio(0.0), px(10), true);
    let resolved = eval_at(&scene(vec![group(1, 0, 0, row, children)]), 0.0);
    assert_eq!(
        problems(&resolved),
        vec![("rect1".to_string(), "h".to_string(), Problem::Cycle)]
    );
}

#[test]
fn fill_along_a_row_is_still_the_whole_room() {
    let children = vec![
        bind(auto_rect(1, 30, 10), PropKey::W, "fill", 0.0),
        auto_rect(2, 30, 40),
    ];
    let row = Group::run(Direction::Row, ratio(0.0), px(10), true).with_size(Some(px(200)), None);
    let resolved = eval_at(&scene(vec![group(1, 0, 0, row, children)]), 0.0);
    assert!(problems(&resolved).is_empty(), "{:?}", problems(&resolved));
    close(bounds_of(&resolved, &rect_id(1)).0, 200.0);
}

#[test]
fn an_automatic_image_width_follows_a_stretched_height_and_the_row_grows() {
    use fairyflow_core::Image;
    let image = Element::new(
        ElementId::new("img", 21),
        Placement::Auto { align: None },
        ElementKind::Image(Image::new("a.png", None, None)),
    );
    let image = bind(image, PropKey::H, "fill", 0.0);
    let children = vec![image, auto_rect(2, 30, 40)];
    let row = Group::run(Direction::Row, ratio(0.0), px(10), true);
    let resolved = eval_at(&scene(vec![group(1, 0, 0, row, children)]), 0.0);
    assert!(problems(&resolved).is_empty(), "{:?}", problems(&resolved));
    // The measurer reports a square image, so a height of 40 gives a width of 40.
    let (w, h) = bounds_of(&resolved, &ElementId::new("img", 21));
    close(h, 40.0);
    close(w, 40.0);
    close(
        resolved
            .get(&ElementId::new("group", 1))
            .unwrap()
            .local_bounds
            .w,
        40.0 + 10.0 + 30.0,
    );
}

// ----- Components (feature 023) -----

fn component_element(children: Vec<Element>) -> Element {
    use fairyflow_core::{Anchor, Component, Param, Port, PortAt};
    let mut component = Component::new("stack", px(300), px(200));
    component.params = vec![
        Param::constant("gap", VarType::Number, number(12.0)),
        Param::list("items", VarType::Str, vec![Value::Str("a".into())]),
    ];
    component.ports = vec![
        Port {
            name: "input".into(),
            at: PortAt::Point {
                at: (px(0), px(50)),
            },
        },
        Port {
            name: "first".into(),
            at: PortAt::Anchor {
                child: vec!["r1".into()],
                anchor: Anchor::Right,
            },
        },
    ];
    Element::new(
        ElementId::new("component", 1),
        Placement::at(px(100), px(100)),
        ElementKind::Component(component),
    )
    .with_name("s")
    .with_children(children)
}

fn two_children() -> Vec<Element> {
    vec![rect(1, 0, 0, 40, 20), rect(2, 50, 0, 40, 20)]
}

#[test]
fn a_component_child_is_read_by_name_from_outside() {
    let reader = bind(rect(5, 0, 0, 5, 5), PropKey::X, "s.r2.x", -1.0);
    let scene = scene(vec![component_element(two_children()), reader]);
    let resolved = eval_at(&scene, 0.0);
    assert!(problems(&resolved).is_empty(), "{:?}", problems(&resolved));
    close(local(&resolved, &rect_id(5)).0, 150.0);
}

#[test]
fn a_parameter_is_read_as_a_value_and_a_list_is_a_type_error() {
    let gap = bind(rect(5, 0, 0, 5, 5), PropKey::X, "s.params.gap", -1.0);
    let items = bind(rect(6, 0, 0, 5, 5), PropKey::Y, "s.params.items", -1.0);
    let scene = scene(vec![component_element(two_children()), gap, items]);
    let resolved = eval_at(&scene, 0.0);
    close(local(&resolved, &rect_id(5)).0, 12.0);
    let found = problems(&resolved);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        found[0].2,
        Problem::Type("Lists are not readable from expressions".into())
    );
    // The fallback stands in.
    close(local(&resolved, &rect_id(6)).1, -1.0);
}

#[test]
fn a_port_is_a_point_on_the_slide() {
    let at_input = bind_point(rect(5, 0, 0, 5, 5), PropKey::Pos, "s.ports.input", (0, 0));
    let at_first = bind_point(rect(6, 0, 0, 5, 5), PropKey::Pos, "s.ports.first", (0, 0));
    let scene = scene(vec![component_element(two_children()), at_input, at_first]);
    let resolved = eval_at(&scene, 0.0);
    assert!(problems(&resolved).is_empty(), "{:?}", problems(&resolved));
    let (x, y) = local(&resolved, &rect_id(5));
    close(x, 100.0);
    close(y, 150.0);
    // The right-middle of r1 (x 0..40, y 0..20) inside a component at (100, 100).
    let (x, y) = local(&resolved, &rect_id(6));
    close(x, 140.0);
    close(y, 110.0);
}

#[test]
fn inside_a_component_params_and_parent_read_the_component_and_names_stop_at_it() {
    let inside = bind(rect(3, 0, 0, 5, 5), PropKey::X, "params.gap * 2", -1.0);
    let sized = bind(rect(4, 0, 0, 5, 5), PropKey::Y, "parent.w", -1.0);
    let escaping = bind(rect(7, 0, 0, 5, 5), PropKey::Y, "note.x", -1.0);
    let mut children = two_children();
    children.extend([inside, sized]);
    let escaped = scene(vec![
        rect(9, 0, 0, 5, 5).with_name("note"),
        component_element(vec![escaping]),
    ]);
    let found = problems(&eval_at(&escaped, 0.0));
    assert!(
        found
            .iter()
            .any(|(_, _, p)| matches!(p, Problem::Unresolved(name) if name == "note")),
        "{found:?}"
    );
    let scene = scene(vec![component_element(children)]);
    let resolved = eval_at(&scene, 0.0);
    assert!(problems(&resolved).is_empty(), "{:?}", problems(&resolved));
    close(local(&resolved, &rect_id(3)).0, 24.0);
    close(local(&resolved, &rect_id(4)).1, 300.0);
}

// ---- Feature 031, US5: a formula's box and baseline -----------------------------

/// Every formula is 200 by 80 with its baseline 50 down, and every text has a tag `x` whose
/// baseline is 30 down.
struct Fixed;

impl fairyflow_core::Measurer for Fixed {
    fn text(
        &self,
        _: &fairyflow_core::Text,
        _: &Settings,
    ) -> std::sync::Arc<fairyflow_core::TextMetrics> {
        std::sync::Arc::new(fairyflow_core::TextMetrics {
            w: 100.0,
            h: 40.0,
            tags: vec![fairyflow_core::eval::TagMetrics {
                name: "x".to_string(),
                bounds: fairyflow_core::Bounds::new(10.0, 0.0, 20.0, 40.0),
                baseline: 30.0,
            }],
            ..Default::default()
        })
    }
    fn code(
        &self,
        _: &fairyflow_core::Code,
        _: &Settings,
    ) -> std::sync::Arc<fairyflow_core::TextMetrics> {
        Default::default()
    }
    fn math(
        &self,
        _: &fairyflow_core::Math,
        _: &Settings,
    ) -> std::sync::Arc<fairyflow_core::MathMetrics> {
        std::sync::Arc::new(fairyflow_core::MathMetrics {
            w: 200.0,
            h: 80.0,
            baseline: 50.0,
            error: None,
        })
    }
    fn image_size(&self, _: &str) -> Result<(f64, f64), String> {
        Ok((1.0, 1.0))
    }
}

fn formula(x: i32, y: i32) -> Element {
    Element::new(
        ElementId::new("math", 1),
        Placement::at(px(x), px(y)),
        ElementKind::Math(fairyflow_core::Math::new("x", Default::default())),
    )
    .with_name("m")
}

#[test]
fn a_formulas_baseline_ascent_and_edges_are_read_from_its_box() {
    let readers = [
        ("m.baseline", 350.0),
        ("m.ascent", 50.0),
        ("m.left", 100.0),
        ("m.right", 300.0),
        ("m.top", 300.0),
        ("m.bottom", 380.0),
        ("m.center_x", 200.0),
        ("m.center_y", 340.0),
    ];
    let mut elements = vec![formula(100, 300)];
    for (n, (text, _)) in readers.iter().enumerate() {
        elements.push(bind(rect(n as u64 + 1, 0, 0, 1, 1), PropKey::X, text, -1.0));
    }
    // A rectangle has no baseline.
    elements.push(bind(rect(20, 0, 0, 1, 1), PropKey::X, "r1.baseline", -1.0));
    let scene = scene(elements);
    let resolved = evaluate(&scene, &Settings::default(), 0, 0.0, &Fixed);
    for (n, (text, expected)) in readers.iter().enumerate() {
        let (x, _) = local(&resolved, &rect_id(n as u64 + 1));
        assert!((x - expected).abs() < 0.01, "{text}: {x}");
    }
    let [(element, _, problem)] = &problems(&resolved)[..] else {
        panic!("{:?}", resolved.diagnostics);
    };
    assert_eq!(element, "rect20");
    assert!(
        matches!(problem, Problem::Domain(text)
            if text == "only a tag or a math element has a baseline"),
        "{problem:?}"
    );
}

#[test]
fn a_formula_sits_on_a_tags_baseline_without_a_cycle() {
    let text = Element::new(
        ElementId::new("text", 1),
        Placement::at(px(40), px(200)),
        ElementKind::Text(fairyflow_core::Text::new("«x:a»", Default::default())),
    )
    .with_name("t");
    let placed = bind(
        formula(400, 0),
        PropKey::Y,
        r#"t.tag("x").baseline - self.ascent"#,
        0.0,
    );
    let scene = scene(vec![text, placed]);
    let resolved = evaluate(&scene, &Settings::default(), 0, 0.0, &Fixed);
    assert!(
        resolved.diagnostics.is_empty(),
        "{:?}",
        resolved.diagnostics
    );
    // The tag's baseline is at 230, and the formula's is 50 below its top.
    assert_eq!(local(&resolved, &ElementId::new("math", 1)), (400.0, 180.0));
}

#[test]
fn a_ports_baseline_anchor_is_on_a_formulas_baseline() {
    use fairyflow_core::{Anchor, Port, PortAt};
    let mut component = fairyflow_core::model::Component::new("g", px(300), px(200));
    component.ports = vec![Port {
        name: "mark".to_string(),
        at: PortAt::Anchor {
            child: vec!["m".to_string()],
            anchor: Anchor::Baseline,
        },
    }];
    let holder = Element::new(
        ElementId::new("component", 1),
        Placement::at(px(100), px(100)),
        ElementKind::Component(component),
    )
    .with_name("c")
    .with_children(vec![formula(10, 20)]);
    let at = bind_point(rect(1, 0, 0, 1, 1), PropKey::Pos, "c.ports.mark", (0, 0));
    let scene = scene(vec![holder, at]);
    let resolved = evaluate(&scene, &Settings::default(), 0, 0.0, &Fixed);
    assert_eq!(local(&resolved, &rect_id(1)), (210.0, 170.0));
}

/// Reading a gradient fill in an expression is a type problem; the binding draws its fallback
/// rather than one of the stops (feature 033, R-06).
#[test]
fn reading_a_gradient_fill_is_a_problem_and_the_fallback_is_drawn() {
    let gradient: fairyflow_core::Gradient = serde_json::from_value(serde_json::json!(
        {"linear": {"angle": 90, "stops": [[0, "red"], [1, "blue"]]}}
    ))
    .unwrap();
    let a = Element::new(
        ElementId::new("rect", 1),
        Placement::at(px(0), px(0)),
        ElementKind::Rect(Rect::new((px(10), px(10)), gradient, None, Coord::ZERO)),
    )
    .with_name("a".to_string());
    let fallback = Color::from_rgba8(0, 200, 0, 255);
    let expr = Expr::parse("a.fill", PropKey::Fill)
        .unwrap()
        .with_fallback(Value::Color(fallback.into()));
    let b = rect(2, 20, 0, 10, 10).with_expr(PropKey::Fill, expr);
    let resolved = eval_at(&scene(vec![a, b]), 0.0);
    assert_eq!(
        problems(&resolved),
        [(
            "rect2".to_string(),
            "fill".to_string(),
            Problem::Type("fill of a is a gradient, not a color".to_string())
        )]
    );
    let fairyflow_core::ResolvedKind::Rect { fill, .. } = &resolved.get(&rect_id(2)).unwrap().kind
    else {
        panic!("a rect");
    };
    assert_eq!(fill, &Some(fairyflow_core::ResolvedFill::Solid(fallback)));
}

// ----- Component outputs (feature 035) -----

/// A component with outputs: `theta` is 5 in its base output, and 10, 20 and 30 at the three
/// segments of its bake.
fn outputs_scene(readers: Vec<Element>) -> Scene {
    use fairyflow_core::bake::TimePoint;
    use fairyflow_core::component::Output;
    use fairyflow_core::component::bake::{BakeSegment, ComponentBake, OutputRun, RunBody};
    use fairyflow_core::{Component, OutputValue};
    let theta = |n: f64| vec![OutputValue::new("theta", number(n))];
    let mut component = Component::new("gate", px(100), px(100));
    component.outputs = theta(5.0);
    component.bake = Some(ComponentBake {
        segments: [10.0, 20.0, 30.0]
            .iter()
            .map(|n| BakeSegment {
                runs: vec![OutputRun {
                    start: TimePoint::Frame(0),
                    body: RunBody::Held {
                        output: Output {
                            values: theta(*n),
                            ..Output::default()
                        },
                    },
                }],
            })
            .collect(),
    });
    let element = Element::new(
        ElementId::new("component", 1),
        Placement::at(px(0), px(0)),
        ElementKind::Component(component),
    )
    .with_name("q");
    let mut elements = vec![element];
    elements.extend(readers);
    scene(elements).with_segments(vec![
        Segment::new(SegmentId::new(1), None),
        Segment::new(SegmentId::new(2), Some("gate1".to_string())),
        Segment::new(SegmentId::new(3), None),
    ])
}

fn read_x(n: u64, text: &str) -> Element {
    bind(rect(n, 0, 0, 5, 5), PropKey::X, text, -1.0)
}

fn x_in(scene: &Scene, segment: usize, n: u64) -> f64 {
    let resolved = evaluate(scene, &Settings::default(), segment, 0.0, &NullMeasurer);
    local(&resolved, &rect_id(n)).0
}

#[test]
fn an_output_reads_as_a_value_at_the_moment() {
    let scene = outputs_scene(vec![read_x(5, "q.outputs.theta")]);
    close(x_in(&scene, 0, 5), 10.0);
    close(x_in(&scene, 2, 5), 30.0);
}

#[test]
fn a_missing_output_is_unresolved_and_the_fallback_stands_in() {
    let scene = outputs_scene(vec![read_x(5, "q.outputs.nope")]);
    let resolved = evaluate(&scene, &Settings::default(), 0, 0.0, &NullMeasurer);
    close(local(&resolved, &rect_id(5)).0, -1.0);
    assert!(
        problems(&resolved)
            .iter()
            .any(|(_, _, p)| matches!(p, Problem::Unresolved(name) if name == "nope"))
    );
}

#[test]
fn previous_and_at_end_read_the_last_frame_of_earlier_segments() {
    let scene = outputs_scene(vec![
        read_x(5, "q.outputs.previous.theta"),
        read_x(6, "q.outputs.at_end(1).theta"),
        read_x(7, "q.outputs.at_end(\"gate1\").theta"),
        read_x(8, "q.outputs.at_end(3).theta"),
    ]);
    // In segment 3: previous is segment 2's.
    close(x_in(&scene, 2, 5), 20.0);
    close(x_in(&scene, 1, 5), 10.0);
    // Numbers count from 1, cues by name, and any segment can be named.
    close(x_in(&scene, 2, 6), 10.0);
    close(x_in(&scene, 2, 7), 20.0);
    close(x_in(&scene, 0, 8), 30.0);
    // Nothing before the first segment: absent, not a problem.
    let resolved = evaluate(&scene, &Settings::default(), 0, 0.0, &NullMeasurer);
    assert!(problems(&resolved).is_empty(), "{:?}", problems(&resolved));
}

#[test]
fn at_end_counts_from_one() {
    let scene = outputs_scene(vec![read_x(5, "q.outputs.at_end(0).theta")]);
    let resolved = evaluate(&scene, &Settings::default(), 1, 0.0, &NullMeasurer);
    assert!(
        problems(&resolved)
            .iter()
            .any(|(_, _, p)| matches!(p, Problem::Type(m) if m.contains("count from 1"))),
        "{:?}",
        problems(&resolved)
    );
}

#[test]
fn outputs_is_reserved_as_an_element_name() {
    assert!(fairyflow_core::ids::RESERVED.contains(&"outputs"));
}
