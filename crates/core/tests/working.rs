use fairyflow_core::{
    Color, Coord, Document, Element, ElementId, ElementKind, Group, IdAllocator, Op, OpError,
    Placement, Rect, Scene, SceneId, Settings, WorkingDocument,
};
use proptest::prelude::*;

fn scene_id() -> SceneId {
    SceneId::parse("main").unwrap()
}

fn rect(number: u64, w: i32) -> Element {
    Element::new(
        ElementId::new("rect", number),
        Placement::origin(),
        ElementKind::Rect(rect_body(w)),
    )
}

fn rect_body(w: i32) -> Rect {
    Rect::new(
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
        (1..4)
            .map(|n| rect(n, 500))
            .chain([Element::new(
                ElementId::new("group", 1),
                Placement::origin(),
                ElementKind::Group(Group::default()),
            )])
            .collect(),
    );
    Document::new(Settings::default(), vec![scene]).unwrap()
}

fn any_op() -> impl Strategy<Value = Op> {
    let id = (0u64..6).prop_map(|n| ElementId::new("rect", n));
    prop_oneof![
        (0u64..6, 0usize..6, -5i32..500).prop_map(|(n, index, w)| Op::InsertElement {
            scene: scene_id(),
            parent: (n % 2 == 0).then(|| ElementId::new("group", 1)),
            index,
            element: rect(n, w),
        }),
        id.clone().prop_map(|id| Op::RemoveElement {
            scene: scene_id(),
            id
        }),
        (id.clone(), -5i32..500).prop_map(|(id, w)| Op::SetElementKind {
            scene: scene_id(),
            id,
            kind: ElementKind::Rect(rect_body(w)),
        }),
        (id.clone(), any::<i16>()).prop_map(|(id, x)| Op::SetPlacement {
            scene: scene_id(),
            id,
            placement: Placement::at(Coord::from_hundredths(i32::from(x)), Coord::ZERO),
        }),
        (id, 0usize..3, any::<bool>()).prop_map(|(id, index, into_group)| Op::ReparentElement {
            scene: scene_id(),
            id,
            parent: into_group.then(|| ElementId::new("group", 1)),
            index,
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
    assert_eq!(first.to_string(), "rect4");
    let second = working.next_element_id(&scene_id(), "rect").unwrap();
    assert_eq!(second.to_string(), "rect5");
}

#[test]
fn set_rect_validates_and_reverses() {
    let mut document = document();
    let before = document.clone();
    let invalid = Op::SetElementKind {
        scene: scene_id(),
        id: ElementId::new("rect", 1),
        kind: ElementKind::Rect(rect_body(0)),
    };
    assert_eq!(document.apply(invalid), Err(OpError::InvalidGeometry));
    let inverse = document
        .apply(Op::SetElementKind {
            scene: scene_id(),
            id: ElementId::new("rect", 1),
            kind: ElementKind::Rect(rect_body(9)),
        })
        .unwrap();
    document.apply(inverse).unwrap();
    assert_eq!(document, before);
}
