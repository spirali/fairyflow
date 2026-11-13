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
    fn text(&self, _: &ff2_core::Text, _: &ff2_core::Settings) -> Arc<TextMetrics> {
        Arc::default()
    }
    fn code(&self, _: &Code, _: &ff2_core::Settings) -> Arc<TextMetrics> {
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
    let new = edit.moved_to.clone().expect("the playhead moves");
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

// ---- Feature 011: animated group size and alignment (clarification Q3) --------------------

fn card(tracks: Vec<(Property, Vec<Key>)>) -> Element {
    let group = ff2_core::Group::default().with_size(
        Some(Coord::from_pixels(200).into()),
        Some(Coord::from_pixels(100).into()),
    );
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
fn keying_an_unsized_groups_width_fixes_it_first_and_a_relative_size_is_refused() {
    use ff2_core::timeline::{EditContext, edit_properties};
    let mut group = card(vec![]);
    if let ElementKind::Group(g) = group.kind().clone() {
        group = Element::new(
            group.id().clone(),
            Placement::origin(),
            ElementKind::Group(g.with_size(None, None)),
        )
        .with_children(group.children().to_vec());
    }
    let scene = scene_of_two(group);
    let settings = Settings::default();
    let defaults = Defaults::default();
    let resolved = evaluate(&scene, &settings, 1, 0.0, &NoText);
    let context = EditContext {
        playhead: (1, 0.0),
        record: true,
        defaults: &defaults,
        colors: &[],
        preview: false,
        resolved: Some(&resolved),
    };
    let width = Value::Number(Ratio::from_f64(300.0).unwrap());
    let edit = edit_properties(
        &scene,
        &[(ElementId::new("group", 1), Property::W, width.clone())],
        context,
    )
    .unwrap();
    let mut doc = Document::new(settings.clone(), vec![scene.clone()]).unwrap();
    doc.apply_transaction(ff2_core::Transaction::new(edit.ops))
        .unwrap();
    let element = doc.scenes()[0]
        .element(&ElementId::new("group", 1))
        .unwrap();
    let ElementKind::Group(fixed) = element.kind() else {
        panic!()
    };
    assert_eq!(
        fixed.w(),
        Some(ff2_core::Length::Px(Coord::from_pixels(20))),
        "fixed at its content width"
    );
    assert!(element.track(Property::W).is_some());

    let relative = card(vec![]);
    let ElementKind::Group(g) = relative.kind().clone() else {
        panic!()
    };
    let relative = Element::new(
        relative.id().clone(),
        Placement::origin(),
        ElementKind::Group(g.with_size(Some(ff2_core::Length::FILL), None)),
    )
    .with_children(relative.children().to_vec());
    let scene = scene_of_two(relative);
    let context = EditContext {
        playhead: (1, 0.0),
        record: true,
        defaults: &defaults,
        colors: &[],
        preview: false,
        resolved: None,
    };
    assert!(
        edit_properties(
            &scene,
            &[(ElementId::new("group", 1), Property::W, width)],
            context
        )
        .is_err()
    );
}

#[test]
fn padding_has_no_track_property() {
    assert!(Property::ALL.iter().all(|p| p.name() != "padding"));
    assert!(Property::W.applies_to(&ElementKind::Group(ff2_core::Group::default())));
    assert!(
        !Property::W.applies_to(&ElementKind::Text(ff2_core::Text::new(
            "x",
            ff2_core::TextStyle::builtin_text()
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

fn set_fade(document: &mut Document, side: ff2_core::timeline::FadeSide, ms: Option<u32>) {
    let element = scene(document)
        .element(&ElementId::new("rect", 1))
        .unwrap()
        .clone();
    let ops =
        ff2_core::timeline::set_fade(scene(document), &element, side, ms, &Defaults::default())
            .unwrap();
    apply(document, ops);
}

fn fade(document: &Document, side: ff2_core::timeline::FadeSide) -> ff2_core::timeline::FadeState {
    let element = scene(document).element(&ElementId::new("rect", 1)).unwrap();
    ff2_core::timeline::fade_state(scene(document), element, side)
}

#[test]
fn a_fade_in_round_trips_through_its_keys() {
    use ff2_core::timeline::{FadeSide, FadeState};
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
    use ff2_core::timeline::{FadeSide, FadeState};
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
    use ff2_core::timeline::FadeSide;
    let mut document = one_segment(vec![rect(1)]);
    set_fade(&mut document, FadeSide::Out, Some(500));
    assert_eq!(opacity_keys(&document), [(0, 1.0), (500, 0.0)]);
}

#[test]
fn other_opacity_animation_is_custom_and_refused() {
    use ff2_core::timeline::{FadeSide, FadeState};
    let animated = rect(1).with_track(Property::Opacity, vec![key(1, 200, 0.5), key(1, 1000, 0.8)]);
    let document = one_segment(vec![animated]);
    assert_eq!(fade(&document, FadeSide::In), FadeState::Custom);
    let element = scene(&document)
        .element(&ElementId::new("rect", 1))
        .unwrap();
    assert!(matches!(
        ff2_core::timeline::set_fade(
            scene(&document),
            element,
            FadeSide::In,
            Some(300),
            &Defaults::default()
        ),
        Err(OpError::InvalidRelation(_))
    ));
}

#[test]
fn times_round_to_whole_frames_and_never_below_zero() {
    use ff2_core::timeline::round_to_frame;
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
    use ff2_core::timeline::insert_time;
    let mut doc = moving();
    let ops = insert_time(doc.scene(&id()).unwrap(), &[], 0, 1000.0, 500.0).unwrap();
    apply(&mut doc, ops);
    assert_eq!(x_keys(&doc), vec![(0, 0.0), (1000, 100.0)]);
    assert_eq!(doc.scene(&id()).unwrap().durations(), vec![1500]);
}

#[test]
fn inserting_time_in_a_motion_pauses_it() {
    use ff2_core::timeline::insert_time;
    let mut doc = moving();
    let ops = insert_time(doc.scene(&id()).unwrap(), &[], 0, 500.0, 500.0).unwrap();
    apply(&mut doc, ops);
    assert_eq!(x_keys(&doc), vec![(0, 0.0), (500, 50.0), (1500, 100.0)]);
    assert_eq!(doc.scene(&id()).unwrap().durations(), vec![1500]);
    assert_eq!(doc.scene(&id()).unwrap().segments()[0].min_ms(), None);
}

#[test]
fn inserting_time_on_a_key_leaves_it_in_place() {
    use ff2_core::timeline::insert_time;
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
    use ff2_core::timeline::insert_time;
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
    use ff2_core::timeline::remove_time;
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
    use ff2_core::timeline::{insert_time, remove_time};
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
    use ff2_core::timeline::remove_time;
    let doc = moving();
    assert_eq!(
        remove_time(doc.scene(&id()).unwrap(), 0, 1000.0, 500.0),
        Err(OpError::NoTimeToRemove)
    );
}
