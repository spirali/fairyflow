//! Feature 011, US4: turning a group's layout on and off (FR-007, R-11).

use fairyflow_core::layout::direction_ops;
use fairyflow_core::{
    Color, Coord, Direction, Document, Element, ElementId, ElementKind, Group, OpError, Placement,
    Ratio, Rect, Scene, SceneId, Settings, Transaction, evaluate,
};

mod support;
use support::px;

fn rect(n: u64, placement: Placement) -> Element {
    Element::new(
        ElementId::new("rect", n),
        placement,
        ElementKind::Rect(Rect::new(
            (px(100), px(20)),
            Color::from_rgba8(1, 2, 3, 255),
            None,
            Coord::ZERO,
        )),
    )
}

fn id(text: &str) -> ElementId {
    ElementId::parse(text).unwrap()
}

fn document(group: Group, children: Vec<Element>) -> Document {
    let element = Element::new(
        id("group1"),
        Placement::at(px(10), px(10)),
        ElementKind::Group(group),
    )
    .with_children(children);
    let scene = Scene::new(SceneId::parse("s").unwrap(), "s".to_string(), vec![element]);
    Document::new(Settings::default(), vec![scene]).unwrap()
}

fn apply(doc: &mut Document, direction: Option<Direction>) -> Result<usize, OpError> {
    let scene = doc.scenes()[0].clone();
    let resolved = evaluate(
        &scene,
        doc.settings(),
        0,
        0.0,
        &fairyflow_core::eval::NullMeasurer,
    );
    let (ops, dropped) = direction_ops(&scene, &resolved, &id("group1"), direction)?;
    doc.apply_transaction(Transaction::new(ops))?;
    Ok(dropped.len())
}

fn bounds(doc: &Document, element: &str) -> (f64, f64) {
    let scene = &doc.scenes()[0];
    let b = evaluate(
        scene,
        doc.settings(),
        0,
        0.0,
        &fairyflow_core::eval::NullMeasurer,
    )
    .bounds_of(&id(element))
    .unwrap();
    (b.x, b.y)
}

#[test]
fn turning_a_direction_off_keeps_the_children_where_they_are() {
    let column = Group::run(Direction::Column, Ratio::ZERO, px(5), true);
    let mut doc = document(
        column,
        vec![rect(1, Placement::origin()), rect(2, Placement::origin())],
    );
    let before = (bounds(&doc, "rect1"), bounds(&doc, "rect2"));
    assert_eq!(before.1, (10.0, 35.0));
    apply(&mut doc, None).unwrap();
    assert_eq!((bounds(&doc, "rect1"), bounds(&doc, "rect2")), before);
    let child = doc.scenes()[0].element(&id("rect2")).unwrap();
    assert_eq!(child.placement(), &Placement::at(px(0), px(25)));
}
