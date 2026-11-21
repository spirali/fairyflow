//! Ops that would make a document invalid are refused, and leave the document as it was.

use ff2_core::{
    Color, Coord, Document, Ease, Element, ElementId, ElementKind, Group, Key, Lifetime, Op,
    OpError, Placement, Property, Ratio, Rect, Scene, SceneId, Segment, SegmentId, Settings, Value,
};

fn rect_kind() -> ElementKind {
    ElementKind::Rect(Rect::new(
        (Coord::from_pixels(10), Coord::from_pixels(10)),
        Color::from_rgba8(0, 0, 0, 255),
        None,
        Coord::ZERO,
    ))
}

fn rect(n: u64) -> Element {
    Element::new(ElementId::new("rect", n), Placement::origin(), rect_kind())
}

fn scene_id() -> SceneId {
    SceneId::parse("a").unwrap()
}

/// One scene with two segments, holding `group1` (with `rect1` inside) and `rect2`.
fn document() -> Document {
    let group = Element::new(
        ElementId::new("group", 1),
        Placement::origin(),
        ElementKind::Group(Group::default()),
    )
    .with_children(vec![rect(1)]);
    let scene = Scene::new(scene_id(), "a".to_string(), vec![group, rect(2)]).with_segments(vec![
        Segment::new(SegmentId::new(1), Some("first".to_string())),
        Segment::new(SegmentId::new(2), None),
    ]);
    Document::new(Settings::default(), vec![scene]).unwrap()
}

/// Applies `op`, expecting `expected`, and checks that nothing changed.
fn refused(op: Op, expected: OpError) {
    let mut doc = document();
    let before = doc.clone();
    assert_eq!(doc.apply(op).unwrap_err(), expected);
    assert_eq!(doc, before);
}

#[test]
fn an_element_cannot_move_inside_itself() {
    refused(
        Op::ReparentElement {
            scene: scene_id(),
            id: ElementId::new("group", 1),
            parent: Some(ElementId::new("rect", 1)),
            index: 0,
        },
        OpError::IntoItself,
    );
}

#[test]
fn a_group_with_children_cannot_become_a_rectangle() {
    refused(
        Op::SetElementKind {
            scene: scene_id(),
            id: ElementId::new("group", 1),
            kind: rect_kind(),
        },
        OpError::CannotHaveChildren("rect".to_string()),
    );
}

#[test]
fn an_element_cannot_die_before_it_is_born() {
    refused(
        Op::SetLifetime {
            scene: scene_id(),
            id: ElementId::new("rect", 2),
            lifetime: Lifetime {
                from: Some(SegmentId::new(2)),
                to: Some(SegmentId::new(1)),
            },
        },
        OpError::LifetimeOutOfOrder,
    );
}

#[test]
fn keys_must_be_in_time_order() {
    let key = |segment: u64, at: u32| Key {
        seg: SegmentId::new(segment),
        at,
        v: Value::Number(Ratio::from_f64(1.0).unwrap()),
        ease: Ease::Linear,
    };
    for track in [vec![key(1, 500), key(1, 100)], vec![key(2, 0), key(1, 100)]] {
        refused(
            Op::SetTrack {
                scene: scene_id(),
                id: ElementId::new("rect", 2),
                property: Property::Opacity,
                track,
            },
            OpError::KeysOutOfOrder("opacity".to_string()),
        );
    }
}

#[test]
fn the_last_scene_cannot_be_removed() {
    refused(Op::RemoveScene { id: scene_id() }, OpError::LastScene);
}

#[test]
fn a_scene_id_cannot_be_used_twice() {
    let copy = Scene::new(scene_id(), "b".to_string(), vec![]);
    refused(
        Op::InsertScene {
            index: 1,
            scene: copy,
        },
        OpError::DuplicateScene("a".to_string()),
    );
}

#[test]
fn the_last_segment_has_no_cue() {
    let scene = Scene::new(scene_id(), "a".to_string(), vec![]).with_segments(vec![Segment::new(
        SegmentId::new(1),
        Some("end".to_string()),
    )]);
    assert_eq!(
        Document::new(Settings::default(), vec![scene]).unwrap_err(),
        OpError::CueOnLastSegment
    );
}

#[test]
fn a_text_substitution_cannot_call_a_function() {
    let text = |markup: &str| {
        ElementKind::Text(ff2_core::Text::new(
            markup,
            ff2_core::TextStyle::builtin_text(),
        ))
    };
    let set = |kind| Op::SetElementKind {
        scene: scene_id(),
        id: ElementId::new("rect", 2),
        kind,
    };
    refused(
        set(text("a {wave(1)} b")),
        OpError::InvalidBinding(
            "Python functions can only be used in property and variable expressions".to_string(),
        ),
    );
    // Built-in functions and plain braces are still fine.
    let mut doc = document();
    doc.apply(set(text("a {sin(1)} {not an expression} b")))
        .unwrap();
}
