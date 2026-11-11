//! Feature 011, US2: children placed relative to their own group (FR-011, SC-005).

use ff2_core::{
    Anchor, Color, Coord, Document, Element, ElementId, ElementKind, Group, Op, OpError, Placement,
    Rect, Reference, Relative, Scene, SceneId, Settings,
};

fn px(v: i32) -> Coord {
    Coord::from_pixels(v)
}

fn rect(n: u64, placement: Placement) -> Element {
    Element::new(
        ElementId::new("rect", n),
        placement,
        ElementKind::Rect(Rect::new(
            (px(50), px(20)),
            Color::from_rgba8(1, 2, 3, 255),
            None,
            Coord::ZERO,
        )),
    )
}

fn to_group(anchor: Anchor) -> Placement {
    Placement::Relative(Relative {
        own_anchor: anchor,
        reference: Reference::Element {
            id: ElementId::new("group", 1),
            part: None,
        },
        anchor,
        dx: Coord::ZERO,
        dy: Coord::ZERO,
        held: None,
    })
}

fn document(group: Group) -> Document {
    let element = Element::new(
        ElementId::new("group", 1),
        Placement::at(px(100), px(100)),
        ElementKind::Group(group),
    )
    .with_children(vec![rect(1, Placement::at(px(0), px(0)))]);
    let scene = Scene::new(SceneId::parse("s").unwrap(), "s".to_string(), vec![element]);
    Document::new(Settings::default(), vec![scene]).unwrap()
}

fn place_child(doc: &mut Document) -> Result<Op, OpError> {
    let scene = doc.scenes()[0].id().clone();
    doc.apply(Op::SetPlacement {
        scene,
        id: ElementId::new("rect", 1),
        placement: to_group(Anchor::BottomRight),
    })
}

#[test]
fn a_child_can_relate_to_its_sized_group() {
    let sized = Group::default().with_size(Some(px(800).into()), Some(px(400).into()));
    let mut doc = document(sized);
    place_child(&mut doc).unwrap();
    let scene = &doc.scenes()[0];
    let out = ff2_core::evaluate(scene, doc.settings(), 0, 0.0, &ff2_core::eval::NullMeasurer);
    let b = out.bounds_of(&ElementId::new("rect", 1)).unwrap();
    assert_eq!((b.x, b.y), (850.0, 480.0));
}

#[test]
fn relating_to_an_unsized_group_names_the_fix() {
    let mut doc = document(Group::default());
    let error = place_child(&mut doc).unwrap_err();
    assert_eq!(error, OpError::NeedsFixedSize("group1".to_string()));
    assert_eq!(
        error.to_string(),
        "give group1 a fixed size (w and h) to place, align or size its children by it"
    );
    let half = Group::default().with_size(Some(px(800).into()), None);
    let mut doc = document(half);
    assert!(matches!(
        place_child(&mut doc),
        Err(OpError::NeedsFixedSize(_))
    ));
}
