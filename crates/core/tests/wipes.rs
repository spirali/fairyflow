//! Wipes and reveals are clip keys, and are read back from them (feature 032).

use fairyflow_core::NullMeasurer as NoText;
use fairyflow_core::timeline::{
    FadeSide, FadeState, WipeDirection, WipeState, fade_state, reveal_keys, set_fade, set_wipe,
    wipe_state,
};
use fairyflow_core::{
    Color, Coord, Document, Ease, Element, ElementId, ElementKind, Key, Lifetime, Op, OpError,
    Placement, Property, Ratio, Rect, Scene, SceneId, Segment, SegmentId, Settings, Transaction,
    Value, evaluate,
};

const W: f64 = 100.0;
const H: f64 = 50.0;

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
            (Coord::from_pixels(W as i32), Coord::from_pixels(H as i32)),
            Color::from_rgba8(0, 0, 0, 255),
            None,
            Coord::ZERO,
        )),
    )
}

fn id() -> SceneId {
    SceneId::parse("a").unwrap()
}

fn settings() -> Settings {
    Settings {
        transition_ease: Ease::Linear,
        ..Settings::default()
    }
}

/// `segments` segments, with `rect1` wiped and a second rect whose X keys make the first
/// segment `length` ms long.
fn document(segments: u64, length: u32, first: Element) -> Document {
    let pacer = rect(2).with_track(Property::X, vec![key(1, 0, 0.0), key(1, length, 1.0)]);
    let scene = Scene::new(id(), "a".to_string(), vec![first, pacer]).with_segments(
        (1..=segments)
            .map(|n| Segment::new(SegmentId::new(n), None))
            .collect(),
    );
    Document::new(settings(), vec![scene]).unwrap()
}

fn scene(document: &Document) -> &Scene {
    &document.scenes()[0]
}

fn first(document: &Document) -> &Element {
    scene(document).element(&ElementId::new("rect", 1)).unwrap()
}

fn apply(document: &mut Document, ops: Vec<Op>) {
    let inverse = document.apply_transaction(Transaction::new(ops)).unwrap();
    let mut undone = document.clone();
    undone.apply_transaction(inverse).unwrap();
}

fn wipe(document: &mut Document, side: FadeSide, wipe: Option<(WipeDirection, u32)>) {
    let element = first(document).clone();
    let ops = set_wipe(scene(document), &element, side, wipe, &settings()).unwrap();
    apply(document, ops);
}

fn state(document: &Document, side: FadeSide) -> WipeState {
    wipe_state(scene(document), first(document), side)
}

/// The size of what shows of `rect1` at a moment of a segment.
fn shown(document: &Document, segment: usize, t: f64) -> (f64, f64) {
    let resolved = evaluate(scene(document), document.settings(), segment, t, &NoText);
    let element = resolved.get(&ElementId::new("rect", 1)).unwrap();
    match element.visible {
        Some(b) => (b.w, b.h),
        None => (W, H),
    }
}

fn close(a: (f64, f64), b: (f64, f64)) {
    // Nothing shows when either side is 0, however the box is reported.
    if b.0 * b.1 == 0.0 {
        assert!(a.0 * a.1 == 0.0, "{a:?} shows something");
        return;
    }
    assert!(
        (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01,
        "{a:?} is not {b:?}"
    );
}

/// What shows `s` of the way through a wipe in the given direction.
fn expected(direction: WipeDirection, s: f64) -> (f64, f64) {
    match direction {
        WipeDirection::Right | WipeDirection::Left | WipeDirection::CenterX => (W * s, H),
        WipeDirection::Down | WipeDirection::Up | WipeDirection::CenterY => (W, H * s),
        WipeDirection::Center => (W * s, H * s),
    }
}

#[test]
fn every_wipe_reads_back_and_plays_as_the_table_says() {
    for direction in WipeDirection::ALL {
        let mut doc = document(1, 2000, rect(1));
        // A wipe in: from nothing to whole in 400 ms.
        wipe(&mut doc, FadeSide::In, Some((direction, 400)));
        assert_eq!(state(&doc, FadeSide::In), WipeState::Wipe(direction, 400));
        assert_eq!(state(&doc, FadeSide::Out), WipeState::None);
        for (t, s) in [(0.0, 0.0), (200.0, 0.5), (400.0, 1.0), (1500.0, 1.0)] {
            close(shown(&doc, 0, t), expected(direction, s));
        }
        // And a wipe out: whole until 1600 ms, then nothing at the segment's end.
        wipe(&mut doc, FadeSide::Out, Some((direction, 400)));
        assert_eq!(state(&doc, FadeSide::Out), WipeState::Wipe(direction, 400));
        assert_eq!(state(&doc, FadeSide::In), WipeState::Wipe(direction, 400));
        for (t, s) in [(1600.0, 1.0), (1800.0, 0.5), (2000.0, 0.0)] {
            close(shown(&doc, 0, t), expected(direction, s));
        }
    }
}

#[test]
fn a_wipe_in_to_the_right_reveals_from_the_left_edge() {
    let mut doc = document(1, 1000, rect(1));
    wipe(&mut doc, FadeSide::In, Some((WipeDirection::Right, 500)));
    let keys: Vec<(u32, f64)> = first(&doc)
        .track(Property::ClipRight)
        .unwrap()
        .iter()
        .map(|k| (k.at, k.v.as_number().unwrap()))
        .collect();
    assert_eq!(keys, [(0, 1.0), (500, 0.0)]);
    assert!(first(&doc).track(Property::ClipLeft).is_none());
}

#[test]
fn a_moved_key_reads_custom_and_refuses_a_wipe() {
    let mut doc = document(1, 1000, rect(1));
    wipe(&mut doc, FadeSide::In, Some((WipeDirection::Right, 500)));
    let mut track = first(&doc).track(Property::ClipRight).unwrap().to_vec();
    track[1].at = 450;
    track.push(key(1, 900, 0.2));
    let element = first(&doc).clone().with_track(Property::ClipRight, track);
    let custom = document(1, 1000, element);
    assert_eq!(state(&custom, FadeSide::In), WipeState::Custom);
    let error = set_wipe(
        scene(&custom),
        first(&custom),
        FadeSide::In,
        Some((WipeDirection::Left, 300)),
        &settings(),
    )
    .unwrap_err();
    assert!(
        matches!(
            &error,
            OpError::InvalidValue {
                member: "wipe_in",
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn removing_a_wipe_keeps_the_other_clip_keys() {
    // Born in the second segment, with a hand-made clip key in the first.
    let element = rect(1)
        .with_lifetime(Lifetime {
            from: Some(SegmentId::new(2)),
            to: None,
        })
        .with_track(Property::ClipTop, vec![key(1, 0, 0.3)]);
    let mut doc = document(2, 1000, element);
    wipe(&mut doc, FadeSide::In, Some((WipeDirection::Down, 300)));
    assert_eq!(
        state(&doc, FadeSide::In),
        WipeState::Wipe(WipeDirection::Down, 300)
    );
    wipe(&mut doc, FadeSide::In, None);
    assert_eq!(state(&doc, FadeSide::In), WipeState::None);
    let track = first(&doc).track(Property::ClipBottom);
    assert!(track.is_none_or(<[Key]>::is_empty));
    assert_eq!(first(&doc).track(Property::ClipTop).unwrap().len(), 1);
}

#[test]
fn a_wipe_out_on_an_empty_segment_makes_it_that_long() {
    let scene_without_pacer = Scene::new(id(), "a".to_string(), vec![rect(1)])
        .with_segments(vec![Segment::new(SegmentId::new(1), None)]);
    let doc = Document::new(settings(), vec![scene_without_pacer]).unwrap();
    let element = doc.scenes()[0].element(&ElementId::new("rect", 1)).unwrap();
    let ops = set_wipe(
        &doc.scenes()[0],
        element,
        FadeSide::Out,
        Some((WipeDirection::Right, 500)),
        &settings(),
    )
    .unwrap();
    let Op::SetTrack {
        track, property, ..
    } = &ops[0]
    else {
        panic!("a track");
    };
    assert_eq!(*property, Property::ClipLeft);
    assert_eq!(track.iter().map(|k| k.at).collect::<Vec<_>>(), [0, 500]);
}

#[test]
fn a_fade_and_a_wipe_on_the_same_element_coexist() {
    let mut doc = document(1, 1000, rect(1));
    let element = first(&doc).clone();
    let ops = set_fade(scene(&doc), &element, FadeSide::In, Some(300), &settings()).unwrap();
    apply(&mut doc, ops);
    wipe(&mut doc, FadeSide::In, Some((WipeDirection::Up, 300)));
    assert_eq!(
        fade_state(scene(&doc), first(&doc), FadeSide::In),
        FadeState::Ms(300)
    );
    assert_eq!(
        state(&doc, FadeSide::In),
        WipeState::Wipe(WipeDirection::Up, 300)
    );
}

#[test]
fn direction_names_round_trip() {
    for direction in WipeDirection::ALL {
        assert_eq!(WipeDirection::parse(direction.name()), Some(direction));
    }
    assert_eq!(WipeDirection::parse("diagonal"), None);
}

// ---- reveal and hide ---------------------------------------------------------------------

#[test]
fn a_reveal_hides_before_shows_during_and_keeps_whole_after() {
    let mut doc = document(1, 4000, rect(1));
    let element = first(&doc).clone();
    let ops = reveal_keys(
        scene(&doc),
        &element,
        0,
        2000,
        400,
        WipeDirection::Right,
        true,
        Ease::Linear,
    )
    .unwrap();
    apply(&mut doc, ops);
    for (t, s) in [
        (0.0, 0.0),
        (1999.0, 0.0),
        (2200.0, 0.5),
        (2400.0, 1.0),
        (3500.0, 1.0),
    ] {
        close(shown(&doc, 0, t), expected(WipeDirection::Right, s));
    }
}

#[test]
fn a_hide_is_whole_before_and_hidden_after_and_keeps_other_keys() {
    let element = rect(1).with_track(
        Property::ClipLeft,
        vec![key(1, 100, 0.0), key(1, 3500, 0.0)],
    );
    let mut doc = document(1, 4000, element);
    let element = first(&doc).clone();
    let ops = reveal_keys(
        scene(&doc),
        &element,
        0,
        2000,
        400,
        WipeDirection::Right,
        false,
        Ease::Linear,
    )
    .unwrap();
    apply(&mut doc, ops);
    let times: Vec<u32> = first(&doc)
        .track(Property::ClipLeft)
        .unwrap()
        .iter()
        .map(|k| k.at)
        .collect();
    assert_eq!(times, [100, 2000, 2400, 3500]);
    for (t, s) in [(1000.0, 1.0), (2200.0, 0.5)] {
        close(shown(&doc, 0, t), expected(WipeDirection::Right, s));
    }
}
