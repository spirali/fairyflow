//! Group and ungroup in the core (feature 024, FR-012): the rules every entry point shares.

use fairyflow_core::layout::{group_ops, ungroup_ops};
use fairyflow_core::{
    Color, Coord, Direction, Document, Element, ElementId, ElementKind, Group, Placement, Property,
    Ratio, Rect, Scene, SceneId, Settings, Transaction, Value, evaluate,
};

mod support;
use support::px;

fn id(text: &str) -> ElementId {
    ElementId::parse(text).unwrap()
}

fn rect(n: u64, x: i32) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::at(px(x), px(0)),
        ElementKind::Rect(Rect::new(
            (px(50), px(20)),
            Color::from_rgba8(1, 2, 3, 255),
            None,
            Coord::ZERO,
        )),
    )
}

fn document(elements: Vec<Element>) -> Document {
    let scene = Scene::new(SceneId::parse("s").unwrap(), "s".to_string(), elements);
    Document::new(Settings::default(), vec![scene]).unwrap()
}

fn apply(doc: &mut Document, ops: Vec<fairyflow_core::Op>) {
    doc.apply_transaction(Transaction::new(ops)).unwrap();
}

#[test]
fn grouping_two_top_level_elements_keeps_them_where_they_are() {
    let mut doc = document(vec![rect(1, 10), rect(2, 200)]);
    let ops = group_ops(
        &doc.scenes()[0],
        &[id("rect2"), id("rect1")],
        id("group1"),
        None,
    )
    .unwrap();
    apply(&mut doc, ops);
    let scene = &doc.scenes()[0];
    assert_eq!(scene.elements().len(), 1);
    let group = scene.element(&id("group1")).unwrap();
    // Painting order is kept, whatever order the elements were named in.
    let order: Vec<_> = group
        .children()
        .iter()
        .map(|c| c.id().to_string())
        .collect();
    assert_eq!(order, ["rect1", "rect2"]);
}

#[test]
fn grouping_refuses_nothing_selected_other_parents_and_children_of_a_row() {
    let row = Element::new(
        id("group2"),
        Placement::at(px(0), px(0)),
        ElementKind::Group(Group::run(Direction::Row, Ratio::ZERO, Coord::ZERO, false)),
    )
    .with_children(vec![rect(2, 0), rect(3, 0)]);
    let doc = document(vec![rect(1, 0), row]);
    let scene = &doc.scenes()[0];
    let new = || id("group1");
    assert!(group_ops(scene, &[], new(), None).is_err());
    assert!(group_ops(scene, &[id("rect1"), id("rect2")], new(), None).is_err());
    let error = group_ops(scene, &[id("rect2"), id("rect3")], new(), None).unwrap_err();
    assert!(error.to_string().contains("row or column"), "{error}");
}

#[test]
fn ungrouping_puts_the_children_in_the_groups_place_and_position() {
    let group = Element::new(
        id("group1"),
        Placement::at(px(100), px(50)),
        ElementKind::Group(Group::default()),
    )
    .with_children(vec![rect(1, 10), rect(2, 70)]);
    let mut doc = document(vec![group]);
    let scene = doc.scenes()[0].clone();
    let resolved = evaluate(
        &scene,
        doc.settings(),
        0,
        0.0,
        &fairyflow_core::eval::NullMeasurer,
    );
    let ops = ungroup_ops(&scene, &resolved, &id("group1")).unwrap();
    apply(&mut doc, ops);
    let scene = &doc.scenes()[0];
    assert!(scene.element(&id("group1")).is_none());
    let resolved = evaluate(
        scene,
        doc.settings(),
        0,
        0.0,
        &fairyflow_core::eval::NullMeasurer,
    );
    assert_eq!(resolved.bounds_of(&id("rect1")).unwrap().x, 110.0);
    assert_eq!(resolved.bounds_of(&id("rect2")).unwrap().x, 170.0);
}

#[test]
fn a_scaled_or_animated_group_cannot_be_ungrouped() {
    let scaled = Element::new(
        id("group1"),
        Placement::at(px(0), px(0)),
        ElementKind::Group(Group::default()),
    )
    .with_children(vec![rect(1, 0)]);
    let mut doc = document(vec![scaled]);
    let scene_id = doc.scenes()[0].id().clone();
    apply(
        &mut doc,
        vec![fairyflow_core::Op::SetTransform {
            scene: scene_id,
            id: id("group1"),
            transform: fairyflow_core::Transform::new(
                Ratio::from_f64(2.0).unwrap(),
                Ratio::ONE,
                Coord::ZERO,
                Ratio::ONE,
            ),
        }],
    );
    let scene = doc.scenes()[0].clone();
    let resolved = evaluate(
        &scene,
        doc.settings(),
        0,
        0.0,
        &fairyflow_core::eval::NullMeasurer,
    );
    let error = ungroup_ops(&scene, &resolved, &id("group1")).unwrap_err();
    assert!(error.to_string().contains("scaled or rotated"), "{error}");

    let mut animated = document(vec![
        Element::new(
            id("group1"),
            Placement::at(px(0), px(0)),
            ElementKind::Group(Group::default()),
        )
        .with_children(vec![rect(1, 0)]),
    ]);
    let segment = animated.scenes()[0].segments()[0].id().clone();
    let scene_id = animated.scenes()[0].id().clone();
    apply(
        &mut animated,
        vec![fairyflow_core::Op::SetTrack {
            scene: scene_id,
            id: id("group1"),
            property: Property::Rotation,
            track: vec![fairyflow_core::Key {
                seg: segment,
                at: 0,
                v: Value::Number(Ratio::ZERO),
                ease: fairyflow_core::Ease::Linear,
            }],
        }],
    );
    let scene = animated.scenes()[0].clone();
    let resolved = evaluate(
        &scene,
        animated.settings(),
        0,
        0.0,
        &fairyflow_core::eval::NullMeasurer,
    );
    let error = ungroup_ops(&scene, &resolved, &id("group1")).unwrap_err();
    assert!(error.to_string().contains("animated group"), "{error}");
}
