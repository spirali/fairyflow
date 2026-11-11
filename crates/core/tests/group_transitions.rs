//! Feature 011, US4: turning a group's layout on and off (FR-007, R-11).

use ff2_core::layout::direction_ops;
use ff2_core::{
    Anchor, Color, Coord, Direction, Document, Element, ElementId, ElementKind, Group, Key,
    OpError, Placement, Property, Ratio, Rect, Reference, Relative, Scene, SceneId, SegmentId,
    Settings, Transaction, Value, evaluate,
};

fn px(v: i32) -> Coord {
    Coord::from_pixels(v)
}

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
        &ff2_core::eval::NullMeasurer,
    );
    let (ops, dropped) = direction_ops(&scene, &resolved, &id("group1"), direction)?;
    doc.apply_transaction(Transaction::new(ops))?;
    Ok(dropped)
}

fn bounds(doc: &Document, element: &str) -> (f64, f64) {
    let scene = &doc.scenes()[0];
    let b = evaluate(scene, doc.settings(), 0, 0.0, &ff2_core::eval::NullMeasurer)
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

#[test]
fn turning_a_direction_on_drops_relations_and_refuses_position_keys() {
    let relation = Placement::Relative(Relative {
        own_anchor: Anchor::Left,
        reference: Reference::Element {
            id: id("rect1"),
            part: None,
        },
        anchor: Anchor::Right,
        dx: Coord::ZERO,
        dy: Coord::ZERO,
        held: None,
    });
    let mut doc = document(
        Group::default(),
        vec![rect(1, Placement::origin()), rect(2, relation)],
    );
    assert_eq!(apply(&mut doc, Some(Direction::Row)).unwrap(), 1);
    assert_eq!(bounds(&doc, "rect2"), (110.0, 10.0));
    assert!(matches!(
        doc.scenes()[0].element(&id("rect2")).unwrap().placement(),
        Placement::Auto { .. }
    ));

    let key = Key {
        seg: SegmentId::new(1),
        at: 0,
        v: Value::Number(Ratio::from_f64(5.0).unwrap()),
        ease: ff2_core::Ease::Linear,
    };
    let keyed = rect(1, Placement::origin()).with_track(Property::X, vec![key]);
    let mut doc = document(Group::default(), vec![keyed]);
    assert_eq!(
        apply(&mut doc, Some(Direction::Column)),
        Err(OpError::PlacementInStack)
    );
}
