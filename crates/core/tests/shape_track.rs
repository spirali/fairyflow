//! Shapes as keyframed values: sampling, validation and the editing rules.

use ff2_core::eval::NullMeasurer;
use ff2_core::model::Defaults;
use ff2_core::timeline::{EditContext, edit_properties};
use ff2_core::{
    Color, Coord, Document, Ease, Element, ElementId, ElementKind, Key, Node, OpError, Path,
    Placement, Property, ResolvedKind, Scene, SceneId, Segment, SegmentId, Settings, Shape,
    Transaction, Value, evaluate,
};
use std::sync::Arc;

fn c(v: f64) -> Coord {
    Coord::from_f64(v).unwrap()
}

fn line(y: f64) -> Shape {
    Shape::new(
        vec![Node::corner(c(0.0), c(y)), Node::corner(c(100.0), c(y))],
        false,
    )
}

fn shape_key(at: u32, shape: Shape, ease: Ease) -> Key {
    Key {
        seg: SegmentId::new(1),
        at,
        v: Value::Shape(Arc::new(shape)),
        ease,
    }
}

fn id() -> ElementId {
    ElementId::new("path", 1)
}

fn path(keys: Vec<Key>) -> Element {
    let element = Element::new(
        id(),
        Placement::origin(),
        ElementKind::Path(Path::new(
            line(0.0),
            None,
            Some(ff2_core::Stroke {
                color: Color::from_rgba8(255, 255, 255, 255).into(),
                width: c(2.0),
            }),
        )),
    );
    if keys.is_empty() {
        element
    } else {
        element.with_track(Property::Shape, keys)
    }
}

fn document(element: Element) -> Result<Document, OpError> {
    let scene = Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), vec![element])
        .with_segments(vec![Segment::new(SegmentId::new(1), None)]);
    Document::new(Settings::default(), vec![scene])
}

fn first_node_y(doc: &Document, t: f64) -> f64 {
    let resolved = evaluate(&doc.scenes()[0], doc.settings(), 0, t, &NullMeasurer);
    let ResolvedKind::Path { segments, .. } = &resolved.elements[0].kind else {
        panic!("not a path");
    };
    segments[0].p0.y
}

#[test]
fn a_shape_blends_between_keys() {
    let doc = document(path(vec![
        shape_key(0, line(0.0), Ease::Linear),
        shape_key(1000, line(100.0), Ease::Linear),
    ]))
    .unwrap();
    assert!((first_node_y(&doc, 500.0) - 50.0).abs() < 0.01);
    assert!((first_node_y(&doc, 1000.0) - 100.0).abs() < 0.01);
}

#[test]
fn a_step_key_holds_the_earlier_shape() {
    let doc = document(path(vec![
        shape_key(0, line(0.0), Ease::Linear),
        shape_key(1000, line(100.0), Ease::Step),
    ]))
    .unwrap();
    assert!((first_node_y(&doc, 999.0) - 0.0).abs() < 0.01);
}

#[test]
fn a_key_with_another_node_count_is_refused() {
    let three = line(0.0).subdivide(0, 0.5).unwrap();
    let result = document(path(vec![
        shape_key(0, line(0.0), Ease::Linear),
        shape_key(1000, three, Ease::Linear),
    ]));
    assert_eq!(
        result.err(),
        Some(OpError::ShapeMismatch("path1".to_string()))
    );
}

#[test]
fn a_shape_key_on_another_kind_is_refused() {
    let rect = Element::new(
        ElementId::new("rect", 1),
        Placement::origin(),
        ElementKind::Rect(ff2_core::Rect::new(
            (c(10.0), c(10.0)),
            Color::from_rgba8(0, 0, 0, 255),
            None,
            Coord::ZERO,
        )),
    )
    .with_track(Property::Shape, vec![shape_key(0, line(0.0), Ease::Linear)]);
    assert!(matches!(
        document(rect),
        Err(OpError::PropertyNotOnKind(..))
    ));
}

fn edit(element: Element, value: Shape, at: f64, record: bool) -> (Document, Option<String>) {
    let mut doc = document(element).unwrap();
    let defaults = Defaults::default();
    let context = EditContext {
        playhead: (0, at),
        record,
        defaults: &defaults,
        colors: &[],
        preview: false,
        resolved: None,
    };
    let done = edit_properties(
        &doc.scenes()[0],
        &[(id(), Property::Shape, Value::Shape(Arc::new(value)))],
        context,
    )
    .unwrap();
    doc.apply_transaction(Transaction::new(done.ops)).unwrap();
    (doc, done.hint)
}

fn key_ys(doc: &Document) -> Vec<f64> {
    doc.scenes()[0].elements()[0]
        .track(Property::Shape)
        .unwrap()
        .iter()
        .map(|k| k.v.as_shape().unwrap().nodes()[0].y().to_f64())
        .collect()
}

#[test]
fn between_keys_with_record_off_every_key_shifts_by_the_same_moves() {
    let element = path(vec![
        shape_key(0, line(0.0), Ease::Linear),
        shape_key(1000, line(100.0), Ease::Linear),
    ]);
    // At the middle the shape is line(50); the author moves it to line(72).
    let (doc, hint) = edit(element, line(72.0), 500.0, false);
    assert_eq!(key_ys(&doc), vec![22.0, 122.0]);
    assert!(
        hint.as_deref()
            .is_some_and(|h| h.starts_with("Moving all keyframes of shape (2 keyframes) by +22,")),
        "{hint:?}"
    );
}

#[test]
fn with_record_on_a_shape_key_is_added_at_the_playhead() {
    let element = path(vec![
        shape_key(0, line(0.0), Ease::Linear),
        shape_key(1000, line(100.0), Ease::Linear),
    ]);
    let (doc, _) = edit(element, line(10.0), 500.0, true);
    assert_eq!(key_ys(&doc), vec![0.0, 10.0, 100.0]);
}

#[test]
fn without_keys_the_static_shape_changes() {
    let (doc, _) = edit(path(Vec::new()), line(30.0), 0.0, false);
    let ElementKind::Path(p) = doc.scenes()[0].elements()[0].kind() else {
        panic!();
    };
    assert_eq!(p.shape(), &line(30.0));
}
