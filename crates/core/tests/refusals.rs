//! Ops that would make a document invalid are refused, and leave the document as it was.

use fairyflow_core::{
    Color, Component, Coord, Document, Ease, Element, ElementId, ElementKind, Group, Key, Lifetime,
    Op, OpError, Placement, Property, Ratio, Rect, Scene, SceneId, Segment, SegmentId, Settings,
    Value,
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
        ElementKind::Text(fairyflow_core::Text::new(
            markup,
            fairyflow_core::TextStyle::default(),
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
    // A text cannot have the properties set on the rectangle it replaces.
    doc.apply(Op::SetElementStyle {
        scene: scene_id(),
        id: ElementId::new("rect", 2),
        style: None,
        own: Default::default(),
    })
    .unwrap();
    doc.apply(set(text("a {sin(1)} {not an expression} b")))
        .unwrap();
}

// ----- Components: the inside is locked (feature 023, research R-02) -----

fn component_document() -> Document {
    let component = Element::new(
        ElementId::new("component", 1),
        Placement::origin(),
        ElementKind::Component(Component::new(
            "stack",
            Coord::from_pixels(200),
            Coord::from_pixels(100),
        )),
    )
    .with_name("s")
    .with_children(vec![rect(1)]);
    let scene =
        Scene::new(scene_id(), "a".to_string(), vec![component, rect(2)]).with_segments(vec![
            Segment::new(SegmentId::new(1), Some("first".to_string())),
            Segment::new(SegmentId::new(2), None),
        ]);
    Document::new(Settings::default(), vec![scene]).unwrap()
}

fn inside() -> OpError {
    OpError::InsideComponent("s".to_string())
}

fn locked(op: Op) {
    let mut doc = component_document();
    let before = doc.clone();
    assert_eq!(doc.apply(op).unwrap_err(), inside());
    assert_eq!(doc, before);
}

fn child() -> ElementId {
    ElementId::new("rect", 1)
}

fn component_id() -> ElementId {
    ElementId::new("component", 1)
}

#[test]
fn ops_aimed_at_a_child_of_a_component_are_refused() {
    let scene = scene_id();
    locked(Op::SetPlacement {
        scene: scene.clone(),
        id: child(),
        placement: Placement::at(Coord::from_pixels(5), Coord::from_pixels(5)),
    });
    locked(Op::RemoveElement {
        scene: scene.clone(),
        id: child(),
    });
    locked(Op::RenameElement {
        scene: scene.clone(),
        id: child(),
        name: Some("other".to_string()),
    });
    locked(Op::SetElementKind {
        scene: scene.clone(),
        id: child(),
        kind: rect_kind(),
    });
    locked(Op::SetTransform {
        scene: scene.clone(),
        id: child(),
        transform: fairyflow_core::Transform::identity(),
    });
    locked(Op::SetLifetime {
        scene: scene.clone(),
        id: child(),
        lifetime: Lifetime::default(),
    });
    locked(Op::SetTrack {
        scene: scene.clone(),
        id: child(),
        property: Property::X,
        track: vec![],
    });
    locked(Op::SetExpression {
        scene: scene.clone(),
        element: child(),
        key: fairyflow_core::PropKey::X,
        expr: None,
    });
    locked(Op::SetVariable {
        scene: scene.clone(),
        owner: Some(child()),
        name: "v".to_string(),
        var: None,
    });
}

#[test]
fn nothing_can_be_inserted_into_or_moved_through_a_component() {
    let scene = scene_id();
    locked(Op::InsertElement {
        scene: scene.clone(),
        parent: Some(component_id()),
        index: 0,
        element: rect(3),
    });
}

#[test]
fn reparenting_into_or_out_of_a_component_is_refused() {
    let scene = scene_id();
    locked(Op::ReparentElement {
        scene: scene.clone(),
        id: ElementId::new("rect", 2),
        parent: Some(component_id()),
        index: 0,
    });
    locked(Op::ReparentElement {
        scene,
        id: child(),
        parent: None,
        index: 0,
    });
}

#[test]
fn the_component_itself_can_be_changed_and_its_output_replaced() {
    let mut doc = component_document();
    let scene = scene_id();
    doc.apply(Op::SetPlacement {
        scene: scene.clone(),
        id: component_id(),
        placement: Placement::at(Coord::from_pixels(5), Coord::from_pixels(5)),
    })
    .unwrap();
    doc.apply(Op::SetLifetime {
        scene: scene.clone(),
        id: component_id(),
        lifetime: Lifetime::default(),
    })
    .unwrap();
    let inverse = doc
        .apply(Op::SetComponentOutput {
            scene: scene.clone(),
            id: component_id(),
            children: vec![rect(7)],
            ports: vec![],
            outputs: vec![],
            bake: None,
        })
        .unwrap();
    let component = doc.scene(&scene).unwrap().element(&component_id()).unwrap();
    assert_eq!(component.children().len(), 1);
    assert_eq!(component.children()[0].id(), &ElementId::new("rect", 7));
    doc.apply(inverse).unwrap();
    let component = doc.scene(&scene).unwrap().element(&component_id()).unwrap();
    assert_eq!(component.children()[0].id(), &child());
}

/// A rename that makes an expression read its own element is refused, so the document never
/// holds a cycle (found by the op round-trip property test): `rect1` names the unnamed
/// rectangle by its ID until the path takes that name.
#[test]
fn a_rename_that_closes_a_cycle_is_refused() {
    use fairyflow_core::{Expr, PropKey};
    let rect = Element::new(
        ElementId::new("rect", 1),
        Placement::at(Coord::from_pixels(100), Coord::from_pixels(100)),
        rect_kind(),
    );
    let path = Element::new(
        ElementId::new("path", 1),
        Placement::at(Coord::ZERO, Coord::ZERO),
        ElementKind::Path(
            fairyflow_core::Path::line(
                (Coord::from_pixels(10), Coord::from_pixels(0)),
                fairyflow_core::Stroke::solid(
                    Color::from_rgba8(0, 0, 0, 255),
                    Coord::from_pixels(2),
                ),
            )
            .with_end(Some(fairyflow_core::path_end::PathEnd::at(
                Coord::from_pixels(10),
                Coord::ZERO,
            ))),
        ),
    )
    .with_expr(
        PropKey::End,
        Expr::parse("rect1.center", PropKey::End).unwrap(),
    );
    let scene = Scene::new(
        SceneId::parse("s").unwrap(),
        "s".to_string(),
        vec![rect, path],
    );
    let id = scene.id().clone();
    let mut document = Document::new(Settings::default(), vec![scene]).unwrap();
    let before = document.clone();
    let error = document
        .apply(Op::RenameElement {
            scene: id,
            id: ElementId::new("path", 1),
            name: Some("rect1".into()),
        })
        .unwrap_err();
    assert!(matches!(error, OpError::ReferenceCycle(_)), "{error:?}");
    assert_eq!(document, before);
}

#[test]
fn negative_dash_lengths_are_refused_in_strokes_and_keys() {
    let mut document = document();
    let before = document.clone();
    let stroke = fairyflow_core::Stroke {
        dash: vec![Coord::from_pixels(4), Coord::from_pixels(-2)],
        ..fairyflow_core::Stroke::solid(Color::from_rgba8(0, 0, 0, 255), Coord::from_pixels(2))
    };
    let id = ElementId::new("rect", 2);
    let error = document
        .apply(Op::SetElementKind {
            scene: scene_id(),
            id,
            kind: rect_kind().with_stroke(Some(stroke.clone())).unwrap(),
        })
        .unwrap_err();
    assert!(
        matches!(error, OpError::InvalidValue { member: "dash", .. }),
        "{error:?}"
    );
    for value in [
        Value::Dash(stroke.dash.into()),
        Value::Point(Coord::from_pixels(4), Coord::from_pixels(2)),
    ] {
        let error = document
            .apply(Op::SetTrack {
                scene: scene_id(),
                id,
                property: Property::Dash,
                track: vec![Key {
                    seg: SegmentId::new(1),
                    at: 0,
                    v: value,
                    ease: Ease::Linear,
                }],
            })
            .unwrap_err();
        assert!(matches!(error, OpError::InvalidKey(_)), "{error:?}");
    }
    assert_eq!(document, before);
}

/// Gradients are fills only: strokes, text colors and keys of other colors refuse them, and an
/// invalid gradient is refused naming `fill` (feature 033, FR-012, FR-013).
#[test]
fn gradients_are_refused_outside_fills_and_when_invalid() {
    use fairyflow_core::edit::{MemberValue, SetContext, set_member};
    use fairyflow_core::{Gradient, StyleProps};
    let gradient = |stops: serde_json::Value| -> serde_json::Value {
        serde_json::json!({"linear": {"angle": 90, "stops": stops}})
    };
    let good = gradient(serde_json::json!([[0, "red"], [1, "blue"]]));
    let parsed: Gradient = serde_json::from_value(good.clone()).unwrap();
    let doc = document();
    let scene = &doc.scenes()[0];
    let context = SetContext {
        playhead: (0, 0.0),
        record: false,
        settings: doc.settings(),
        resolved: None,
        preview: false,
    };
    let set = |member, value: &MemberValue| {
        set_member(scene, &[ElementId::new("rect", 2)], member, value, &context)
            .map(|_| ())
            .unwrap_err()
    };
    let not_a_color = |member| OpError::InvalidValue {
        member,
        reason: "expected a color, not a gradient".to_string(),
    };
    assert_eq!(
        set("stroke_color", &MemberValue::Gradient(parsed.clone())),
        not_a_color("stroke_color")
    );
    let mut too_far = parsed.clone();
    too_far.stops[1].pos = Ratio::from_f64(1.4).unwrap();
    assert_eq!(
        set("fill", &MemberValue::Gradient(too_far)),
        OpError::InvalidValue {
            member: "fill",
            reason: "stop 2 position must be from 0 to 1, got 1.4".to_string(),
        }
    );
    for member in ["stroke_color", "color"] {
        let mut props = StyleProps::default();
        assert_eq!(
            props.set(member, good.clone()).unwrap_err(),
            not_a_color(member)
        );
        assert!(props.is_empty());
    }
    let key = Key {
        seg: SegmentId::new(1),
        at: 0,
        v: Value::Linear(std::sync::Arc::new(parsed)),
        ease: Ease::Linear,
    };
    refused(
        Op::SetTrack {
            scene: scene_id(),
            id: ElementId::new("rect", 2),
            property: Property::StrokeColor,
            track: vec![key],
        },
        OpError::InvalidKey("stroke_color".to_string()),
    );
}
