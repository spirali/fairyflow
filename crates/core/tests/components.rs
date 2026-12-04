//! Programmable components (feature 023): the model, its validation, and stored output.

use fairyflow_core::{
    Anchor, Color, Component, Coord, Document, Ease, Element, ElementId, ElementKind, Expr, Group,
    Key, OpError, Param, ParamType, ParamValue, Placement, Port, PortAt, PropKey, Ratio, Rect,
    Scene, SceneId, Segment, SegmentId, Settings, Value, VarType, VarValue,
};

mod support;
use support::px;

fn rect(n: u64, name: &str) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::at(px(0), px(0)),
        ElementKind::Rect(Rect::new(
            (px(10), px(10)),
            Color::from_rgba8(0, 0, 0, 255),
            None,
            Coord::ZERO,
        )),
    )
    .with_name(name)
}

fn number(value: f64) -> Value {
    Value::Number(Ratio::from_f64(value).unwrap())
}

fn gap() -> Param {
    Param::constant("gap", VarType::Number, number(10.0))
}

fn items() -> Param {
    Param::list(
        "items",
        VarType::Str,
        vec![Value::Str("a".into()), Value::Str("b".into())],
    )
}

pub fn component(n: u64, component: Component, children: Vec<Element>) -> Element {
    Element::new(
        ElementId::new("component", n),
        Placement::at(px(100), px(100)),
        ElementKind::Component(component),
    )
    .with_name("s")
    .with_children(children)
}

fn stack() -> Component {
    let mut c = Component::new("stack", px(300), px(200));
    c.params = vec![gap(), items()];
    c.ports = vec![Port {
        name: "input".into(),
        at: PortAt::Anchor {
            child: vec!["cell1".into()],
            anchor: Anchor::Left,
        },
    }];
    c
}

fn scene_with(elements: Vec<Element>) -> Scene {
    Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), elements)
        .with_segments(vec![Segment::new(SegmentId::new(1), None)])
}

fn two_cells() -> Vec<Element> {
    vec![rect(1, "cell0"), rect(2, "cell1")]
}

#[test]
fn a_component_with_children_params_and_a_port_validates() {
    let scene = scene_with(vec![component(1, stack(), two_cells())]);
    scene.validate().unwrap();
    Document::new(Settings::default(), vec![scene]).unwrap();
}

fn refused(component_element: Element) -> OpError {
    scene_with(vec![component_element]).validate().unwrap_err()
}

#[test]
fn a_generator_must_be_a_valid_function_name() {
    let mut c = stack();
    c.generator = "not a name".into();
    assert!(matches!(
        refused(component(1, c, two_cells())),
        OpError::InvalidName(_)
    ));
}

#[test]
fn parameter_names_are_unique_and_differ_from_children() {
    let mut c = stack();
    c.params.push(gap());
    assert!(matches!(
        refused(component(1, c, two_cells())),
        OpError::InvalidName(name) if name == "gap"
    ));
    let mut c = stack();
    c.params
        .push(Param::constant("cell0", VarType::Number, number(1.0)));
    assert!(matches!(
        refused(component(1, c, two_cells())),
        OpError::InvalidName(name) if name == "cell0"
    ));
}

#[test]
fn a_list_parameter_is_constant() {
    let mut c = stack();
    c.params[1] = Param {
        name: "items".into(),
        ty: ParamType::List(VarType::Str),
        value: ParamValue::Scalar(VarValue::Const(Value::Str("a".into()))),
    };
    let error = refused(component(1, c, two_cells()));
    assert_eq!(
        error,
        OpError::InvalidBinding("A list parameter is constant".into())
    );
}

#[test]
fn no_descendant_is_a_component() {
    let inner = component(2, Component::new("stack", px(10), px(10)), vec![]).with_name("inner");
    let group = Element::new(
        ElementId::new("group", 1),
        Placement::origin(),
        ElementKind::Group(Group::default()),
    )
    .with_name("g")
    .with_children(vec![inner]);
    let mut c = stack();
    c.ports.clear();
    assert_eq!(
        refused(component(1, c, vec![group])),
        OpError::NestedComponent
    );
}

#[test]
fn child_names_are_unique() {
    let mut c = stack();
    c.ports.clear();
    let error = refused(component(1, c, vec![rect(1, "cell0"), rect(2, "cell0")]));
    assert!(matches!(error, OpError::NameCollision(_)));
}

#[test]
fn a_port_anchor_must_name_a_child() {
    let mut c = stack();
    c.ports = vec![Port {
        name: "input".into(),
        at: PortAt::Anchor {
            child: vec!["missing".into()],
            anchor: Anchor::Left,
        },
    }];
    assert!(matches!(
        refused(component(1, c, two_cells())),
        OpError::InvalidBinding(_)
    ));
}

#[test]
fn a_component_has_no_variables() {
    let element = component(1, stack(), two_cells()).with_var(
        "v",
        fairyflow_core::Variable::constant(VarType::Number, number(1.0)),
    );
    assert_eq!(
        refused(element),
        OpError::InvalidBinding("`vars` must be empty".into())
    );
}

#[test]
fn a_bake_has_one_entry_per_scene_segment() {
    let mut c = stack();
    c.bake = Some(fairyflow_core::component::ComponentBake { segments: vec![] });
    assert!(matches!(
        refused(component(1, c, two_cells())),
        OpError::InvalidBinding(_)
    ));
}

#[test]
fn a_child_expression_cannot_name_an_element_outside_the_component() {
    let outside = rect(9, "note");
    let bound =
        rect(3, "cell2").with_expr(PropKey::X, Expr::parse("note.right", PropKey::X).unwrap());
    let mut c = stack();
    c.ports.clear();
    let mut children = two_cells();
    children.push(bound);
    let error = scene_with(vec![outside, component(1, c, children)])
        .validate()
        .unwrap_err();
    assert!(
        matches!(&error, OpError::InvalidBinding(m) if m.starts_with("Expressions on descendants")),
        "{error:?}"
    );
}

#[test]
fn a_child_expression_may_name_params_siblings_and_parent() {
    let bound = rect(3, "cell2")
        .with_expr(
            PropKey::X,
            Expr::parse("cell0.right + params.gap", PropKey::X).unwrap(),
        )
        .with_expr(PropKey::W, Expr::parse("parent.w / 2", PropKey::W).unwrap());
    let mut c = stack();
    c.ports.clear();
    let mut children = two_cells();
    children.push(bound);
    scene_with(vec![component(1, c, children)])
        .validate()
        .unwrap();
}

#[test]
fn assign_ids_keeps_ids_by_name_path_and_gives_new_names_fresh_ones() {
    let previous = vec![rect(1, "cell0"), rect(2, "cell1")];
    let scene = scene_with(vec![component(1, stack(), previous.clone())]);
    let mut alloc = fairyflow_core::IdAllocator::default();
    // The next output has cell1 first, a new cell2, and cell0 removed.
    let mut output = vec![rect(11, "cell1"), rect(12, "cell2")];
    fairyflow_core::component::assign_ids(&[&previous], &mut output, &mut alloc, &scene);
    assert_eq!(output[0].id(), &ElementId::new("rect", 2));
    // Never an ID already in the scene, even the removed cell0's.
    assert_eq!(output[1].id(), &ElementId::new("rect", 3));
}

#[test]
fn assign_ids_reaches_into_nested_groups() {
    let inner = |n: u64| {
        Element::new(
            ElementId::new("group", n),
            Placement::origin(),
            ElementKind::Group(Group::default()),
        )
        .with_name("row")
        .with_children(vec![rect(n + 10, "label")])
    };
    let previous = vec![inner(1)];
    let scene = scene_with(vec![component(1, stack(), previous.clone())]);
    let mut alloc = fairyflow_core::IdAllocator::default();
    let mut output = vec![inner(5)];
    fairyflow_core::component::assign_ids(&[&previous], &mut output, &mut alloc, &scene);
    assert_eq!(output[0].id(), &ElementId::new("group", 1));
    assert_eq!(output[0].children()[0].id(), &ElementId::new("rect", 11));
}

#[test]
fn keyed_parameters_alone_give_the_segment_its_length() {
    let key = |at: u32, value: f64| Key {
        seg: SegmentId::new(1),
        at,
        v: number(value),
        ease: Ease::Linear,
    };
    let mut flip = Component::new("flip", px(300), px(200));
    let mut t = Param::constant("t", VarType::Number, number(0.0));
    t.value = ParamValue::Scalar(VarValue::Keys(vec![key(0, 0.0), key(1000, 1.0)]));
    flip.params = vec![t];
    let scene = scene_with(vec![component(1, flip, vec![rect(1, "face")])]);
    assert_eq!(scene.durations(), vec![1000]);
}
