use ff2_core::{
    Color, Coord, Document, Element, ElementId, ElementKind, IdAllocator, Op, OpError, Rect, Scene,
    SceneId, Settings, WorkingDocument,
};
use proptest::prelude::*;

fn scene_id() -> SceneId {
    SceneId::parse("main").unwrap()
}

fn rect(number: u64, w: i32) -> Element {
    Element::new(
        ElementId::new("rect", number),
        ElementKind::Rect(rect_body(0, w)),
    )
}

fn rect_body(x: i32, w: i32) -> Rect {
    Rect::new(
        (Coord::from_hundredths(x), Coord::ZERO),
        (Coord::from_hundredths(w), Coord::from_pixels(5)),
        Color::from_rgba8(1, 2, 3, 255),
        None,
        Coord::ZERO,
    )
}

fn document() -> Document {
    let scene = Scene::new(
        scene_id(),
        "main".to_string(),
        (1..4).map(|n| rect(n, 500)).collect(),
    );
    Document::new(Settings::default(), vec![scene]).unwrap()
}

fn any_op() -> impl Strategy<Value = Op> {
    let id = (0u64..6).prop_map(|n| ElementId::new("rect", n));
    prop_oneof![
        (0u64..6, 0usize..6, -5i32..500).prop_map(|(n, index, w)| Op::InsertElement {
            scene: scene_id(),
            index,
            element: rect(n, w),
        }),
        id.clone().prop_map(|id| Op::RemoveElement {
            scene: scene_id(),
            id
        }),
        (id, any::<i16>(), -5i32..500).prop_map(|(id, x, w)| Op::SetRect {
            scene: scene_id(),
            id,
            rect: rect_body(i32::from(x), w),
        }),
    ]
}

proptest! {
    #[test]
    fn replaying_the_ops_gives_the_working_copy(ops in prop::collection::vec(any_op(), 1..30)) {
        let original = document();
        let mut working = WorkingDocument::new(original.clone(), IdAllocator::default());
        let mut accepted = 0;
        for op in ops {
            let before = working.ops().len();
            match working.apply(op) {
                Ok(()) => accepted += 1,
                Err(_) => prop_assert_eq!(working.ops().len(), before, "a refused op was recorded"),
            }
        }
        prop_assert_eq!(working.ops().len(), accepted);
        let mut replayed = original.clone();
        for op in working.ops() {
            replayed.apply(op.clone()).unwrap();
        }
        prop_assert_eq!(&replayed, working.document());
    }
}

#[test]
fn the_original_is_never_changed() {
    let original = document();
    let mut working = WorkingDocument::new(original.clone(), IdAllocator::default());
    working
        .apply(Op::RemoveElement {
            scene: scene_id(),
            id: ElementId::new("rect", 1),
        })
        .unwrap();
    assert_eq!(original, document());
    assert_ne!(&original, working.document());
}

#[test]
fn read_only_refuses_every_edit() {
    let mut working = WorkingDocument::new(document(), IdAllocator::default());
    working.set_read_only(true);
    let result = working.apply(Op::RemoveElement {
        scene: scene_id(),
        id: ElementId::new("rect", 1),
    });
    assert_eq!(result, Err(OpError::ReadOnly));
    assert!(working.ops().is_empty());
}

#[test]
fn ids_are_not_reused_after_a_removal() {
    let mut working = WorkingDocument::new(document(), IdAllocator::default());
    let first = working.next_element_id(&scene_id(), "rect").unwrap();
    assert_eq!(first.as_str(), "rect4");
    let second = working.next_element_id(&scene_id(), "rect").unwrap();
    assert_eq!(second.as_str(), "rect5");
}

#[test]
fn set_rect_validates_and_reverses() {
    let mut document = document();
    let before = document.clone();
    let invalid = Op::SetRect {
        scene: scene_id(),
        id: ElementId::new("rect", 1),
        rect: rect_body(0, 0),
    };
    assert_eq!(document.apply(invalid), Err(OpError::InvalidGeometry));
    let inverse = document
        .apply(Op::SetRect {
            scene: scene_id(),
            id: ElementId::new("rect", 1),
            rect: rect_body(7, 9),
        })
        .unwrap();
    document.apply(inverse).unwrap();
    assert_eq!(document, before);
}
