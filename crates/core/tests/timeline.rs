//! Adding and deleting cues keeps the animation around them.

use ff2_core::eval::Measurer;
use ff2_core::model::Defaults;
use ff2_core::timeline::{add_cue, delete_cue};
use ff2_core::{
    Code, Color, Coord, Document, Ease, Element, ElementId, ElementKind, Key, Lifetime, Op,
    OpError, Placement, Property, Ratio, Rect, Scene, SceneId, Segment, SegmentId, Settings,
    TextMetrics, Value, evaluate,
};
use std::sync::Arc;

struct NoText;

impl Measurer for NoText {
    fn text(&self, _: &str, _: &Defaults) -> Arc<TextMetrics> {
        Arc::default()
    }
    fn code(&self, _: &Code, _: &Defaults) -> Arc<TextMetrics> {
        Arc::default()
    }
    fn image_size(&self, _: &str) -> Result<(f64, f64), String> {
        Ok((1.0, 1.0))
    }
}

fn key(segment: u64, at: u32, value: f64) -> Key {
    Key {
        seg: SegmentId::new(segment),
        at,
        v: Value::Number(Ratio::from_f64(value).unwrap()),
        ease: Ease::Linear,
    }
}

fn rect(n: u64) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::origin(),
        ElementKind::Rect(Rect::new(
            (Coord::from_pixels(10), Coord::from_pixels(10)),
            Color::from_rgba8(0, 0, 0, 255),
            None,
            Coord::ZERO,
        )),
    )
}

fn id() -> SceneId {
    SceneId::parse("a").unwrap()
}

fn document(segments: Vec<Segment>, elements: Vec<Element>) -> Document {
    let scene = Scene::new(id(), "a".to_string(), elements).with_segments(segments);
    Document::new(Settings::default(), vec![scene]).unwrap()
}

fn one_segment(elements: Vec<Element>) -> Document {
    document(vec![Segment::new(SegmentId::new(1), None)], elements)
}

fn two_segments(elements: Vec<Element>) -> Document {
    document(
        vec![
            Segment::new(SegmentId::new(1), Some("first".to_string())),
            Segment::new(SegmentId::new(2), None),
        ],
        elements,
    )
}

fn apply(document: &mut Document, ops: Vec<Op>) {
    let inverse = document
        .apply_transaction(ff2_core::Transaction::new(ops))
        .unwrap();
    // Each compound edit must also reverse cleanly.
    let mut undone = document.clone();
    undone.apply_transaction(inverse).unwrap();
}

fn x_at(document: &Document, segment: usize, t: f64) -> f64 {
    let scene = &document.scenes()[0];
    evaluate(scene, document.settings(), segment, t, &NoText).elements[0]
        .bounds
        .x
}

fn scene(document: &Document) -> &Scene {
    &document.scenes()[0]
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 0.01,
        "{actual} is not {expected}"
    );
}

#[test]
fn a_cue_inside_a_segment_splits_it_and_keeps_timing() {
    let ramp = vec![key(1, 0, 0.0), key(1, 400, 40.0), key(1, 1000, 100.0)];
    let mut doc = one_segment(vec![rect(1).with_track(Property::X, ramp)]);
    let edit = add_cue(scene(&doc), 0, 400.0, Some("mid".to_string())).unwrap();
    assert_eq!(edit.moved_to, None);
    apply(&mut doc, edit.ops);
    assert_eq!(scene(&doc).segments().len(), 2);
    assert_eq!(scene(&doc).segments()[0].cue(), Some("mid"));
    assert_eq!(scene(&doc).durations(), vec![400, 600]);
    close(x_at(&doc, 0, 200.0), 20.0);
    close(x_at(&doc, 1, 300.0), 70.0);
    close(x_at(&doc, 1, 600.0), 100.0);
}

#[test]
fn a_transition_crossing_the_split_keeps_moving() {
    let mut doc = one_segment(vec![
        rect(1).with_track(Property::X, vec![key(1, 0, 0.0), key(1, 1000, 100.0)]),
    ]);
    let edit = add_cue(scene(&doc), 0, 500.0, None).unwrap();
    apply(&mut doc, edit.ops);
    close(x_at(&doc, 0, 250.0), 25.0);
    close(x_at(&doc, 0, 500.0), 50.0);
    close(x_at(&doc, 1, 0.0), 50.0);
    close(x_at(&doc, 1, 250.0), 75.0);
    close(x_at(&doc, 1, 500.0), 100.0);
}

#[test]
fn at_a_segments_end_a_cue_adds_an_empty_segment_and_moves_there() {
    let mut doc = one_segment(vec![rect(1)]);
    let edit = add_cue(scene(&doc), 0, 0.0, Some("a".to_string())).unwrap();
    let new = edit.moved_to.clone().expect("the playhead moves");
    apply(&mut doc, edit.ops);
    assert_eq!(scene(&doc).segments()[1].id(), &new);
    assert_eq!(scene(&doc).segments()[0].cue(), Some("a"));
    assert_eq!(scene(&doc).segments()[1].cue(), None);
}

#[test]
fn a_segment_in_the_middle_can_be_added_after() {
    let mut doc = two_segments(vec![rect(1)]);
    let edit = add_cue(scene(&doc), 0, 0.0, Some("second".to_string())).unwrap();
    apply(&mut doc, edit.ops);
    let cues: Vec<_> = scene(&doc).segments().iter().map(Segment::cue).collect();
    assert_eq!(cues, vec![Some("second"), Some("first"), None]);
}

#[test]
fn a_cue_at_the_start_of_an_animated_segment_is_refused() {
    let doc = one_segment(vec![
        rect(1).with_track(Property::X, vec![key(1, 0, 0.0), key(1, 1000, 1.0)]),
    ]);
    assert_eq!(
        add_cue(scene(&doc), 0, 0.0, None),
        Err(OpError::CueAtSegmentStart)
    );
}

#[test]
fn a_duplicate_cue_name_is_refused() {
    let mut doc = two_segments(vec![rect(1)]);
    let edit = add_cue(scene(&doc), 1, 0.0, Some("first".to_string())).unwrap();
    assert!(
        doc.apply_transaction(ff2_core::Transaction::new(edit.ops))
            .is_err()
    );
}

#[test]
fn a_lifetime_continues_across_a_split() {
    let life = Lifetime {
        from: Some(SegmentId::new(1)),
        to: Some(SegmentId::new(1)),
    };
    let mut doc = two_segments(vec![
        rect(1)
            .with_track(Property::X, vec![key(1, 0, 0.0), key(1, 1000, 1.0)])
            .with_lifetime(life),
    ]);
    let edit = add_cue(scene(&doc), 0, 500.0, None).unwrap();
    apply(&mut doc, edit.ops);
    let lifetime = scene(&doc).elements()[0].lifetime();
    let (first, last) = scene(&doc).lifetime_range(lifetime);
    assert_eq!((first, last), (0, 1));
}

#[test]
fn deleting_a_cue_merges_and_keeps_order() {
    let track = vec![
        key(1, 0, 0.0),
        key(1, 500, 50.0),
        key(2, 0, 50.0),
        key(2, 500, 100.0),
    ];
    let mut doc = two_segments(vec![rect(1).with_track(Property::X, track)]);
    let ops = delete_cue(scene(&doc), 0).unwrap();
    apply(&mut doc, ops);
    assert_eq!(scene(&doc).segments().len(), 1);
    assert_eq!(scene(&doc).durations(), vec![1000]);
    close(x_at(&doc, 0, 750.0), 75.0);
}

#[test]
fn deleting_a_cue_remaps_lifetimes() {
    let born_later = rect(1).with_lifetime(Lifetime {
        from: Some(SegmentId::new(2)),
        to: None,
    });
    let dies_earlier = rect(2).with_lifetime(Lifetime {
        from: None,
        to: Some(SegmentId::new(1)),
    });
    let mut doc = two_segments(vec![born_later, dies_earlier]);
    let ops = delete_cue(scene(&doc), 0).unwrap();
    apply(&mut doc, ops);
    let kept = SegmentId::new(1);
    assert_eq!(
        scene(&doc).elements()[0].lifetime().from,
        Some(kept.clone())
    );
    assert_eq!(scene(&doc).elements()[1].lifetime().to, Some(kept));
}

#[test]
fn the_last_segment_has_no_cue_to_delete() {
    let doc = two_segments(vec![rect(1)]);
    assert_eq!(delete_cue(scene(&doc), 1), Err(OpError::NoCueHere));
}

#[test]
fn the_only_segment_cannot_be_removed() {
    let mut doc = one_segment(vec![rect(1)]);
    let result = doc.apply(Op::RemoveSegment {
        scene: id(),
        id: SegmentId::new(1),
    });
    assert_eq!(result, Err(OpError::LastSegment));
}

#[test]
fn a_segment_in_use_cannot_be_removed() {
    let mut doc = two_segments(vec![rect(1).with_track(Property::X, vec![key(2, 0, 1.0)])]);
    let result = doc.apply(Op::RemoveSegment {
        scene: id(),
        id: SegmentId::new(2),
    });
    assert!(matches!(result, Err(OpError::SegmentInUse(..))));
}
