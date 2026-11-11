//! Feature 011, US3: a relative length along a row or column needs a fixed length (FR-021a).

use ff2_core::{
    Color, Coord, Direction, Document, Element, ElementId, ElementKind, Group, Length, Op, OpError,
    Placement, Ratio, Rect, Scene, SceneId, Settings,
};

fn px(v: i32) -> Coord {
    Coord::from_pixels(v)
}

fn rect(n: u64, w: Length) -> ElementKind {
    let _ = n;
    ElementKind::Rect(Rect::new(
        (w, px(10)),
        Color::from_rgba8(1, 2, 3, 255),
        None,
        Coord::ZERO,
    ))
}

fn document(group: Group, child_width: Length) -> Document {
    let element = Element::new(
        ElementId::new("row", 1),
        Placement::origin(),
        ElementKind::Group(group),
    )
    .with_children(vec![Element::new(
        ElementId::new("rect", 1),
        Placement::origin(),
        rect(1, child_width),
    )]);
    let scene = Scene::new(SceneId::parse("s").unwrap(), "s".to_string(), vec![element]);
    Document::new(Settings::default(), vec![scene]).unwrap()
}

fn half() -> Length {
    Length::Rel {
        fraction: Ratio::from_ten_thousandths(5000),
        offset: Coord::ZERO,
    }
}

fn row() -> Group {
    Group::run(Direction::Row, Ratio::ZERO, Coord::ZERO, true)
}

#[test]
fn a_relative_width_in_an_unsized_row_is_refused() {
    let mut doc = document(row(), px(50).into());
    let scene = doc.scenes()[0].id().clone();
    let error = doc
        .apply(Op::SetElementKind {
            scene,
            id: ElementId::new("rect", 1),
            kind: rect(1, half()),
        })
        .unwrap_err();
    assert_eq!(error, OpError::NeedsFixedSize("row1".to_string()));
}

#[test]
fn a_sized_row_accepts_it_and_turning_a_direction_on_checks_again() {
    let mut doc = document(row().with_size(Some(px(400).into()), None), px(50).into());
    let scene = doc.scenes()[0].id().clone();
    doc.apply(Op::SetElementKind {
        scene: scene.clone(),
        id: ElementId::new("rect", 1),
        kind: rect(1, half()),
    })
    .unwrap();
    // A free group with that child cannot become an unsized row.
    let mut doc = document(Group::default(), half());
    let error = doc
        .apply(Op::SetElementKind {
            scene: doc.scenes()[0].id().clone(),
            id: ElementId::new("row", 1),
            kind: ElementKind::Group(row()),
        })
        .unwrap_err();
    assert_eq!(error, OpError::NeedsFixedSize("row1".to_string()));
}
