//! Adding and deleting cues keeps the animation around them.

use fairyflow_core::NullMeasurer as NoText;
use fairyflow_core::timeline::{add_cue, delete_cue};
use fairyflow_core::{
    Color, Coord, Document, Ease, Element, ElementId, ElementKind, Key, Lifetime, Op, OpError,
    Placement, Property, Ratio, Rect, Scene, SceneId, Segment, SegmentId, Settings, Value,
    evaluate,
};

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
        .apply_transaction(fairyflow_core::Transaction::new(ops))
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
    let edit = add_cue(scene(&doc), &[], 0, 400.0, Some("mid".to_string())).unwrap();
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
    let edit = add_cue(scene(&doc), &[], 0, 500.0, None).unwrap();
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
    let edit = add_cue(scene(&doc), &[], 0, 0.0, Some("a".to_string())).unwrap();
    let new = edit.moved_to.expect("the playhead moves");
    apply(&mut doc, edit.ops);
    assert_eq!(scene(&doc).segments()[1].id(), &new);
    assert_eq!(scene(&doc).segments()[0].cue(), Some("a"));
    assert_eq!(scene(&doc).segments()[1].cue(), None);
}

#[test]
fn a_segment_in_the_middle_can_be_added_after() {
    let mut doc = two_segments(vec![rect(1)]);
    let edit = add_cue(scene(&doc), &[], 0, 0.0, Some("second".to_string())).unwrap();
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
        add_cue(scene(&doc), &[], 0, 0.0, None),
        Err(OpError::CueAtSegmentStart)
    );
}

#[test]
fn a_duplicate_cue_name_is_refused() {
    let mut doc = two_segments(vec![rect(1)]);
    let edit = add_cue(scene(&doc), &[], 1, 0.0, Some("first".to_string())).unwrap();
    assert!(
        doc.apply_transaction(fairyflow_core::Transaction::new(edit.ops))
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
    let edit = add_cue(scene(&doc), &[], 0, 500.0, None).unwrap();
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
    assert_eq!(scene(&doc).elements()[0].lifetime().from, Some(kept));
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

// ---- Feature 011: animated group size and alignment (clarification Q3) --------------------

fn card(tracks: Vec<(Property, Vec<Key>)>) -> Element {
    let group = fairyflow_core::Group::default()
        .with_size(Some(Coord::from_pixels(200)), Some(Coord::from_pixels(100)));
    let mut element = Element::new(
        ElementId::new("group", 1),
        Placement::origin(),
        ElementKind::Group(group),
    )
    .with_children(vec![Element::new(
        ElementId::new("rect", 1),
        Placement::Auto { align: None },
        ElementKind::Rect(Rect::new(
            (Coord::from_pixels(20), Coord::from_pixels(10)),
            Color::from_rgba8(0, 0, 0, 255),
            None,
            Coord::ZERO,
        )),
    )]);
    for (property, keys) in tracks {
        element = element.with_track(property, keys);
    }
    element
}

fn scene_of_two(element: Element) -> Scene {
    Scene::new(SceneId::parse("s").unwrap(), "s".to_string(), vec![element]).with_segments(vec![
        Segment::new(SegmentId::new(1), Some("one".to_string())),
        Segment::new(SegmentId::new(2), None),
    ])
}

#[test]
fn group_size_and_alignment_animate_and_children_follow() {
    let element = card(vec![
        (Property::W, vec![key(2, 0, 200.0), key(2, 1000, 600.0)]),
        (Property::AlignX, vec![key(2, 0, 0.5), key(2, 1000, 1.0)]),
    ]);
    let scene = scene_of_two(element);
    let settings = Settings::default();
    let at = |t: f64| evaluate(&scene, &settings, 1, t, &NoText);
    let half = at(500.0);
    let group = half.bounds_of(&ElementId::new("group", 1)).unwrap();
    assert!((group.w - 400.0).abs() < 1e-6, "{group:?}");
    let child = half.bounds_of(&ElementId::new("rect", 1)).unwrap();
    // Halfway: 400 wide, aligned at 0.75: x = 0.75 × (400 − 20) = 285.
    assert!((child.x - 285.0).abs() < 1e-6, "{child:?}");
    let end = at(1000.0).bounds_of(&ElementId::new("rect", 1)).unwrap();
    assert!((end.x - 580.0).abs() < 1e-6, "{end:?}");
}

#[test]
fn padding_has_no_track_property() {
    assert!(Property::ALL.iter().all(|p| p.name() != "padding"));
    assert!(Property::W.applies_to(&ElementKind::Group(fairyflow_core::Group::default())));
    assert!(
        !Property::W.applies_to(&ElementKind::Text(fairyflow_core::Text::new(
            "x",
            fairyflow_core::TextStyle::default()
        )))
    );
}

// ---- fades as opacity keys (feature 009, research R-07) ---------------------------------------

fn opacity_keys(document: &Document) -> Vec<(u32, f64)> {
    scene(document)
        .element(&ElementId::new("rect", 1))
        .unwrap()
        .track(Property::Opacity)
        .unwrap_or_default()
        .iter()
        .map(|k| (k.at, k.v.as_number().unwrap()))
        .collect()
}

fn set_fade(document: &mut Document, side: fairyflow_core::timeline::FadeSide, ms: Option<u32>) {
    let element = scene(document)
        .element(&ElementId::new("rect", 1))
        .unwrap()
        .clone();
    let ops = fairyflow_core::timeline::set_fade(
        scene(document),
        &element,
        side,
        ms,
        &fairyflow_core::Settings::default(),
    )
    .unwrap();
    apply(document, ops);
}

fn fade(
    document: &Document,
    side: fairyflow_core::timeline::FadeSide,
) -> fairyflow_core::timeline::FadeState {
    let element = scene(document).element(&ElementId::new("rect", 1)).unwrap();
    fairyflow_core::timeline::fade_state(scene(document), element, side)
}

#[test]
fn a_fade_in_round_trips_through_its_keys() {
    use fairyflow_core::timeline::{FadeSide, FadeState};
    let mut document = one_segment(vec![rect(1)]);
    assert_eq!(fade(&document, FadeSide::In), FadeState::None);
    set_fade(&mut document, FadeSide::In, Some(300));
    assert_eq!(opacity_keys(&document), [(0, 0.0), (300, 1.0)]);
    assert_eq!(fade(&document, FadeSide::In), FadeState::Ms(300));
    assert_eq!(fade(&document, FadeSide::Out), FadeState::None);
    set_fade(&mut document, FadeSide::In, None);
    assert!(opacity_keys(&document).is_empty());
}

#[test]
fn a_fade_out_ends_at_the_segment_without_its_own_keys() {
    use fairyflow_core::timeline::{FadeSide, FadeState};
    let mut other = rect(2);
    other = other.with_track(Property::X, vec![key(1, 0, 0.0), key(1, 2000, 100.0)]);
    let mut document = one_segment(vec![rect(1), other]);
    set_fade(&mut document, FadeSide::Out, Some(400));
    assert_eq!(opacity_keys(&document), [(1600, 1.0), (2000, 0.0)]);
    assert_eq!(fade(&document, FadeSide::Out), FadeState::Ms(400));
    // Setting it again does not grow the segment by its own keys.
    set_fade(&mut document, FadeSide::Out, Some(400));
    assert_eq!(opacity_keys(&document), [(1600, 1.0), (2000, 0.0)]);
    // With a fade-in in the same segment, both are read back.
    set_fade(&mut document, FadeSide::In, Some(300));
    assert_eq!(fade(&document, FadeSide::In), FadeState::Ms(300));
    assert_eq!(fade(&document, FadeSide::Out), FadeState::Ms(400));
}

#[test]
fn a_fade_out_on_an_empty_segment_makes_it_that_long() {
    use fairyflow_core::timeline::FadeSide;
    let mut document = one_segment(vec![rect(1)]);
    set_fade(&mut document, FadeSide::Out, Some(500));
    assert_eq!(opacity_keys(&document), [(0, 1.0), (500, 0.0)]);
}

#[test]
fn times_round_to_whole_frames_and_never_below_zero() {
    use fairyflow_core::timeline::round_to_frame;
    assert_eq!(round_to_frame(0.0), 0);
    assert_eq!(round_to_frame(16.0), 0);
    assert_eq!(round_to_frame(17.0), 33);
    assert_eq!(round_to_frame(1000.0), 1000);
    assert_eq!(round_to_frame(1010.0), 1000);
    assert_eq!(round_to_frame(-40.0), 0);
    assert_eq!(round_to_frame(f64::NAN), 0);
}

fn x_keys(document: &Document) -> Vec<(u32, f64)> {
    document
        .scene(&id())
        .unwrap()
        .element(&ElementId::new("rect", 1))
        .unwrap()
        .track(Property::X)
        .unwrap()
        .iter()
        .map(|k| (k.at, k.v.as_number().unwrap()))
        .collect()
}

fn moving() -> Document {
    one_segment(vec![
        rect(1).with_track(Property::X, vec![key(1, 0, 0.0), key(1, 1000, 100.0)]),
    ])
}

#[test]
fn inserting_time_at_the_end_makes_the_segment_longer() {
    use fairyflow_core::timeline::insert_time;
    let mut doc = moving();
    let ops = insert_time(doc.scene(&id()).unwrap(), &[], 0, 1000.0, 500.0).unwrap();
    apply(&mut doc, ops);
    assert_eq!(x_keys(&doc), vec![(0, 0.0), (1000, 100.0)]);
    assert_eq!(doc.scene(&id()).unwrap().durations(), vec![1500]);
}

#[test]
fn inserting_time_in_a_motion_pauses_it() {
    use fairyflow_core::timeline::insert_time;
    let mut doc = moving();
    let ops = insert_time(doc.scene(&id()).unwrap(), &[], 0, 500.0, 500.0).unwrap();
    apply(&mut doc, ops);
    assert_eq!(x_keys(&doc), vec![(0, 0.0), (500, 50.0), (1500, 100.0)]);
    assert_eq!(doc.scene(&id()).unwrap().durations(), vec![1500]);
    assert_eq!(doc.scene(&id()).unwrap().segments()[0].min_ms(), None);
}

#[test]
fn inserting_time_on_a_key_leaves_it_in_place() {
    use fairyflow_core::timeline::insert_time;
    let mut doc = one_segment(vec![rect(1).with_track(
        Property::X,
        vec![key(1, 0, 0.0), key(1, 500, 50.0), key(1, 1000, 100.0)],
    )]);
    let ops = insert_time(doc.scene(&id()).unwrap(), &[], 0, 500.0, 300.0).unwrap();
    apply(&mut doc, ops);
    assert_eq!(x_keys(&doc), vec![(0, 0.0), (500, 50.0), (1300, 100.0)]);
}

#[test]
fn inserting_time_leaves_other_segments_alone() {
    use fairyflow_core::timeline::insert_time;
    let mut doc = two_segments(vec![
        rect(1).with_track(Property::X, vec![key(1, 0, 0.0), key(2, 800, 100.0)]),
    ]);
    let ops = insert_time(doc.scene(&id()).unwrap(), &[], 0, 0.0, 400.0).unwrap();
    apply(&mut doc, ops);
    assert_eq!(x_keys(&doc), vec![(0, 0.0), (800, 100.0)]);
    assert_eq!(doc.scene(&id()).unwrap().durations(), vec![400, 800]);
}

#[test]
fn removing_time_deletes_keys_inside_and_moves_later_ones() {
    use fairyflow_core::timeline::remove_time;
    let mut doc = one_segment(vec![rect(1).with_track(
        Property::X,
        vec![key(1, 0, 0.0), key(1, 500, 50.0), key(1, 1000, 100.0)],
    )]);
    let ops = remove_time(doc.scene(&id()).unwrap(), 0, 200.0, 600.0).unwrap();
    apply(&mut doc, ops);
    assert_eq!(x_keys(&doc), vec![(0, 0.0), (400, 100.0)]);
}

#[test]
fn removing_time_stops_at_the_segment_end_and_undoes_a_wait() {
    use fairyflow_core::timeline::{insert_time, remove_time};
    let mut doc = moving();
    let ops = insert_time(doc.scene(&id()).unwrap(), &[], 0, 1000.0, 500.0).unwrap();
    apply(&mut doc, ops);
    let ops = remove_time(doc.scene(&id()).unwrap(), 0, 1000.0, 5000.0).unwrap();
    apply(&mut doc, ops);
    assert_eq!(doc.scene(&id()).unwrap().durations(), vec![1000]);
    assert_eq!(x_keys(&doc), vec![(0, 0.0), (1000, 100.0)]);
}

#[test]
fn removing_time_with_nothing_after_the_playhead_is_refused() {
    use fairyflow_core::timeline::remove_time;
    let doc = moving();
    assert_eq!(
        remove_time(doc.scene(&id()).unwrap(), 0, 1000.0, 500.0),
        Err(OpError::NoTimeToRemove)
    );
}

// Feature 034: retiming a segment.

fn retimed(doc: &mut Document, index: usize, ms: f64) -> Result<(), OpError> {
    use fairyflow_core::timeline::set_duration;
    let ops = set_duration(doc.scene(&id()).unwrap(), index, ms)?;
    apply(doc, ops);
    Ok(())
}

fn three_keys() -> Document {
    one_segment(vec![rect(1).with_track(
        Property::X,
        vec![key(1, 0, 0.0), key(1, 233, 50.0), key(1, 500, 100.0)],
    )])
}

#[test]
fn setting_a_duration_scales_the_keys_to_whole_frames() {
    let mut doc = three_keys();
    retimed(&mut doc, 0, 1500.0).unwrap();
    assert_eq!(x_keys(&doc), vec![(0, 0.0), (700, 50.0), (1500, 100.0)]);
    assert_eq!(scene(&doc).durations(), vec![1500]);
    assert_eq!(scene(&doc).segments()[0].min_ms(), None);
}

#[test]
fn a_typed_duration_is_rounded_to_a_frame() {
    let mut doc = moving();
    retimed(&mut doc, 0, 1234.0).unwrap();
    let frame = fairyflow_core::timeline::round_to_frame(1234.0);
    assert_eq!(scene(&doc).durations(), vec![frame]);
    assert_eq!(x_keys(&doc), vec![(0, 0.0), (frame, 100.0)]);
}

#[test]
fn an_idle_tail_scales_with_the_keys_and_stays_idle() {
    let mut doc = moving();
    let ops = fairyflow_core::timeline::insert_time(scene(&doc), &[], 0, 1000.0, 1000.0).unwrap();
    apply(&mut doc, ops);
    assert_eq!(scene(&doc).durations(), vec![2000]);
    retimed(&mut doc, 0, 1000.0).unwrap();
    assert_eq!(x_keys(&doc), vec![(0, 0.0), (500, 100.0)]);
    assert_eq!(scene(&doc).segments()[0].min_ms(), Some(1000));
}

#[test]
fn shortening_keys_onto_one_frame_keeps_the_later_value() {
    let mut doc = one_segment(vec![rect(1).with_track(
        Property::X,
        vec![key(1, 0, 0.0), key(1, 1000, 50.0), key(1, 1033, 100.0)],
    )]);
    retimed(&mut doc, 0, 100.0).unwrap();
    let keys = x_keys(&doc);
    assert_eq!(keys.first(), Some(&(0, 0.0)));
    assert_eq!(keys.last(), Some(&(100, 100.0)));
    assert!(keys.windows(2).all(|w| w[0].0 < w[1].0));
}

#[test]
fn retiming_leaves_other_segments_alone() {
    let mut doc = two_segments(vec![rect(1).with_track(
        Property::X,
        vec![key(1, 0, 0.0), key(1, 500, 50.0), key(2, 800, 100.0)],
    )]);
    retimed(&mut doc, 0, 1000.0).unwrap();
    assert_eq!(x_keys(&doc), vec![(0, 0.0), (1000, 50.0), (800, 100.0)]);
    assert_eq!(scene(&doc).durations(), vec![1000, 800]);
}

#[test]
fn retiming_scales_slide_variables_too() {
    use fairyflow_core::{VarType, VarValue, Variable};
    let mut doc = moving();
    let var = Variable {
        ty: VarType::Number,
        value: VarValue::Keys(vec![key(1, 0, 0.0), key(1, 1000, 1.0)]),
    };
    let op = Op::SetVariable {
        scene: id(),
        owner: None,
        name: "v".to_string(),
        var: Some(var),
    };
    apply(&mut doc, vec![op]);
    retimed(&mut doc, 0, 2000.0).unwrap();
    let VarValue::Keys(keys) = &scene(&doc).vars()["v"].value else {
        panic!("still keyed");
    };
    assert_eq!(keys.iter().map(|k| k.at).collect::<Vec<_>>(), vec![0, 2000]);
}

#[test]
fn an_empty_segment_just_gets_the_length() {
    use fairyflow_core::timeline::set_duration;
    let doc = one_segment(vec![rect(1)]);
    let ops = set_duration(scene(&doc), 0, 1500.0).unwrap();
    assert!(matches!(
        ops.as_slice(),
        [Op::SetSegmentLength {
            min_ms: Some(1500),
            ..
        }]
    ));
}

#[test]
fn an_unchanged_duration_gives_no_ops() {
    use fairyflow_core::timeline::set_duration;
    let doc = moving();
    assert!(set_duration(scene(&doc), 0, 1000.0).unwrap().is_empty());
    let empty = one_segment(vec![rect(1)]);
    assert!(set_duration(scene(&empty), 0, 0.0).unwrap().is_empty());
}

#[test]
fn bad_durations_are_refused() {
    use fairyflow_core::timeline::set_duration;
    let doc = moving();
    for ms in [0.0, 10.0] {
        assert_eq!(
            set_duration(scene(&doc), 0, ms),
            Err(OpError::DurationTooShort)
        );
    }
    for ms in [-1.0, f64::NAN, f64::INFINITY] {
        let error = set_duration(scene(&doc), 0, ms).unwrap_err();
        assert!(error.to_string().contains("0 or more seconds"), "{error}");
    }
    assert_eq!(
        set_duration(scene(&doc), 5, 500.0),
        Err(OpError::IndexOutOfRange)
    );
}

#[test]
fn retiming_undoes_in_one_step() {
    use fairyflow_core::timeline::set_duration;
    let mut doc = three_keys();
    let before = doc.clone();
    let ops = set_duration(scene(&doc), 0, 1500.0).unwrap();
    let inverse = doc
        .apply_transaction(fairyflow_core::Transaction::new(ops))
        .unwrap();
    doc.apply_transaction(inverse).unwrap();
    assert_eq!(doc, before);
}

/// A scene whose slide camera zooms from 1 to 3 over the first second of `segment` (feature 036).
fn camera_moving_in(segment: u64) -> Document {
    let camera = fairyflow_core::SceneCamera {
        tracks: [(
            Property::Zoom,
            vec![key(segment, 0, 1.0), key(segment, 1000, 3.0)],
        )]
        .into_iter()
        .collect(),
        ..Default::default()
    };
    let scene = Scene::new(id(), "a".to_string(), vec![rect(1)])
        .with_segments(vec![
            Segment::new(SegmentId::new(1), Some("first".to_string())),
            Segment::new(SegmentId::new(2), None),
        ])
        .with_camera(camera);
    Document::new(Settings::default(), vec![scene]).unwrap()
}

fn camera_moving() -> Document {
    camera_moving_in(1)
}

fn camera_keys(doc: &Document) -> Vec<(u64, u32, f64)> {
    doc.scene(&id())
        .unwrap()
        .camera()
        .tracks
        .get(&Property::Zoom)
        .map(|keys| {
            keys.iter()
                .map(|k| {
                    let seg = doc.scene(&id()).unwrap().segment_index(&k.seg).unwrap() as u64 + 1;
                    (seg, k.at, k.v.as_number().unwrap())
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn inserting_and_removing_time_move_the_slide_camera_keys() {
    use fairyflow_core::timeline::{insert_time, remove_time, set_duration};
    let mut doc = camera_moving();
    // Halfway the zoom is √3; inserting time there holds it.
    let ops = insert_time(doc.scene(&id()).unwrap(), &[], 0, 500.0, 500.0).unwrap();
    apply(&mut doc, ops);
    let keys = camera_keys(&doc);
    assert_eq!(keys.iter().map(|k| k.1).collect::<Vec<_>>(), [0, 500, 1500]);
    assert!((keys[1].2 - 3f64.sqrt()).abs() < 0.01, "{keys:?}");
    assert_eq!(doc.scene(&id()).unwrap().durations()[0], 1500);

    let ops = remove_time(doc.scene(&id()).unwrap(), 0, 500.0, 500.0).unwrap();
    apply(&mut doc, ops);
    assert_eq!(
        camera_keys(&doc).iter().map(|k| k.1).collect::<Vec<_>>(),
        [0, 500, 1000]
    );

    let ops = set_duration(doc.scene(&id()).unwrap(), 0, 2000.0).unwrap();
    apply(&mut doc, ops);
    assert_eq!(
        camera_keys(&doc).iter().map(|k| k.1).collect::<Vec<_>>(),
        [0, 1000, 2000]
    );
}

#[test]
fn deleting_a_cue_carries_the_slide_camera_keys_over() {
    let mut doc = camera_moving_in(2);
    let ops = delete_cue(doc.scene(&id()).unwrap(), 0).unwrap();
    apply(&mut doc, ops);
    assert_eq!(doc.scene(&id()).unwrap().segments().len(), 1);
    let keys = camera_keys(&doc);
    assert_eq!(keys.len(), 2);
    assert!(keys.iter().all(|k| k.0 == 1), "{keys:?}");
}
