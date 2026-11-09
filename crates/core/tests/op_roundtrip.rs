//! Any sequence of ops, followed by its inverses, restores the document exactly.
//! Set `PROPTEST_CASES=10000` for the full SC-002 run.

use ff2_core::format::write_scene;
use ff2_core::model::Defaults;
use ff2_core::{
    Color, Coord, Document, Element, ElementId, ElementKind, History, Op, Rect, Scene, SceneId,
    Settings, Transaction,
};
use proptest::prelude::*;

fn rect_element(number: u64, x: i32, y: i32) -> Element {
    let rect = Rect::new(
        (Coord::from_hundredths(x), Coord::from_hundredths(y)),
        (Coord::from_pixels(10), Coord::from_pixels(10)),
        Color::from_rgba8(1, 2, 3, 255),
        None,
        Coord::ZERO,
    );
    Element::new(ElementId::new("rect", number), ElementKind::Rect(rect))
}

fn scene_id(n: u8) -> SceneId {
    SceneId::parse(&format!("s{}", n % 4)).unwrap()
}

fn base_document() -> Document {
    let scenes = (0..3u8)
        .map(|n| {
            Scene::new(
                scene_id(n),
                format!("name{n}"),
                (0..4).map(|i| rect_element(i, 100, 100)).collect(),
            )
        })
        .collect();
    Document::new(Settings::default(), scenes).unwrap()
}

fn any_op() -> impl Strategy<Value = Op> {
    let scene = any::<u8>().prop_map(scene_id);
    let element = (0u64..8).prop_map(|n| ElementId::new("rect", n));
    let set_rect_id = (0u64..8).prop_map(|n| ElementId::new("rect", n));
    let name = prop_oneof![
        Just(None),
        Just(Some("title".to_string())),
        Just(Some("rect1".to_string())),
        Just(Some("class".to_string())),
    ];
    let scene_name = prop_oneof![
        Just("name0".to_string()),
        Just("other".to_string()),
        Just("bad name".to_string()),
    ];
    prop_oneof![
        (scene.clone(), 0usize..8, 0u64..8, any::<i32>()).prop_map(|(scene, index, n, x)| {
            Op::InsertElement {
                scene,
                index,
                element: rect_element(n, x, 5),
            }
        }),
        (scene.clone(), element.clone()).prop_map(|(scene, id)| Op::RemoveElement { scene, id }),
        (scene.clone(), element.clone(), any::<i32>(), any::<i32>()).prop_map(
            |(scene, id, x, y)| Op::SetElementPosition {
                scene,
                id,
                x: Coord::from_hundredths(x),
                y: Coord::from_hundredths(y),
            }
        ),
        (scene.clone(), element, name).prop_map(|(scene, id, name)| Op::RenameElement {
            scene,
            id,
            name
        }),
        (0usize..5, any::<u8>()).prop_map(|(index, n)| Op::InsertScene {
            index,
            scene: Scene::new(
                SceneId::parse(&format!("n{}", n % 3)).unwrap(),
                format!("new{}", n % 3),
                vec![rect_element(1, 0, 0)],
            ),
        }),
        scene.clone().prop_map(|id| Op::RemoveScene { id }),
        (scene.clone(), 0usize..5).prop_map(|(id, index)| Op::MoveScene { id, index }),
        (scene.clone(), scene_name).prop_map(|(id, name)| Op::RenameScene { id, name }),
        (any::<u8>(), any::<i32>()).prop_map(|(n, x)| Op::ReplaceScene {
            scene: Scene::new(
                scene_id(n),
                format!("name{}", n % 4),
                vec![rect_element(9, x, 9)],
            ),
        }),
        (scene.clone(), set_rect_id, any::<i16>(), -3i32..500).prop_map(|(scene, id, x, w)| {
            Op::SetRect {
                scene,
                id,
                rect: Rect::new(
                    (Coord::from_hundredths(i32::from(x)), Coord::ZERO),
                    (Coord::from_hundredths(w), Coord::from_pixels(5)),
                    Color::from_rgba8(9, 9, 9, 255),
                    None,
                    Coord::ZERO,
                ),
            }
        }),
        (1u32..5000).prop_map(|w| Op::SetProjectSettings {
            settings: Settings {
                resolution: (w, 1080),
                defaults: Defaults::default(),
                font_paths: vec![format!("/fonts/{w}")],
            },
        }),
    ]
}

fn serialized(document: &Document) -> Vec<String> {
    document.scenes().iter().map(write_scene).collect()
}

proptest! {
    #[test]
    fn op_roundtrip_inverses_restore_the_document(ops in prop::collection::vec(any_op(), 1..30)) {
        let mut document = base_document();
        let original = document.clone();
        let original_text = serialized(&document);
        let mut inverses = Vec::new();
        for op in ops {
            let before = document.clone();
            match document.apply(op) {
                Ok(inverse) => inverses.push(inverse),
                Err(_) => prop_assert_eq!(&document, &before, "a failed op changed the document"),
            }
        }
        for inverse in inverses.into_iter().rev() {
            document.apply(inverse).unwrap();
        }
        prop_assert_eq!(&document, &original);
        prop_assert_eq!(serialized(&document), original_text);
    }

    #[test]
    fn op_roundtrip_through_history(batches in prop::collection::vec(
        prop::collection::vec(any_op(), 1..4), 1..12)
    ) {
        let mut document = base_document();
        let original = document.clone();
        let mut history = History::new();
        let mut commits = 0;
        for ops in batches {
            let before = document.clone();
            match history.commit(&mut document, Transaction::new(ops)) {
                Ok(()) => commits += 1,
                Err(_) => prop_assert_eq!(&document, &before, "a failed transaction left changes"),
            }
        }
        let finished = document.clone();
        for _ in 0..commits {
            history.undo(&mut document).unwrap().unwrap();
        }
        prop_assert_eq!(&document, &original);
        prop_assert!(!history.can_undo());
        for _ in 0..commits {
            history.redo(&mut document).unwrap().unwrap();
        }
        prop_assert_eq!(&document, &finished);
    }
}
