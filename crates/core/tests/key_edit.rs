//! Editing existing keyframes, as the timeline does.

use fairyflow_core::key_edit::{KeyEdit, KeyPick, apply};
use fairyflow_core::{
    Color, Coord, Document, Ease, Element, ElementId, ElementKind, Key, Op, OpError, Placement,
    Property, Ratio, Rect, Scene, SceneId, Segment, SegmentId, Settings, Value,
};

fn key(segment: u64, at: u32, value: f64) -> Key {
    Key {
        seg: SegmentId::new(segment),
        at,
        v: Value::Number(Ratio::from_f64(value).unwrap()),
        ease: Ease::Linear,
    }
}

fn rect(number: u64) -> Element {
    Element::new(
        ElementId::new("rect", number),
        Placement::origin(),
        ElementKind::Rect(Rect::new(
            (Coord::from_pixels(10), Coord::from_pixels(10)),
            Color::from_rgba8(0, 0, 0, 255),
            None,
            Coord::ZERO,
        )),
    )
}

fn scene_id() -> SceneId {
    SceneId::parse("a").unwrap()
}

/// `rect1.x` and `rect1.opacity` over three segments.
fn scene(x: Vec<Key>, opacity: Vec<Key>) -> Scene {
    let mut element = rect(1).with_track(Property::X, x);
    if !opacity.is_empty() {
        element = element.with_track(Property::Opacity, opacity);
    }
    Scene::new(scene_id(), "a".to_string(), vec![element, rect(2)]).with_segments(vec![
        Segment::new(SegmentId::new(1), Some("c1".to_string())),
        Segment::new(SegmentId::new(2), Some("c2".to_string())),
        Segment::new(SegmentId::new(3), None),
    ])
}

fn pick(property: Property, segment: u64, at: u32) -> KeyPick {
    KeyPick {
        variable: None,
        element: ElementId::new("rect", 1),
        property,
        segment: SegmentId::new(segment),
        at,
    }
}

/// Applies an edit's ops and returns the resulting scene.
fn edited(scene: Scene, picks: &[KeyPick], edit: KeyEdit) -> Scene {
    let result = apply(&scene, &[], picks, &edit).unwrap();
    let mut document = Document::new(Settings::default(), vec![scene]).unwrap();
    for op in result.ops {
        document.apply(op).unwrap();
    }
    document.scene(&scene_id()).unwrap().clone()
}

fn times(scene: &Scene, property: Property) -> Vec<(u64, u32)> {
    scene
        .element(&ElementId::new("rect", 1))
        .unwrap()
        .track(property)
        .unwrap_or_default()
        .iter()
        .map(|k| {
            (
                scene
                    .segments()
                    .iter()
                    .position(|s| s.id() == &k.seg)
                    .unwrap() as u64
                    + 1,
                k.at,
            )
        })
        .collect()
}

fn ats(scene: &Scene, property: Property) -> Vec<u32> {
    times(scene, property)
        .into_iter()
        .map(|(_, at)| at)
        .collect()
}

#[test]
fn a_shift_moves_the_picked_keys_and_rounds_to_frames() {
    let s = scene(vec![key(1, 0, 0.0), key(1, 1000, 100.0)], vec![]);
    let result = edited(
        s,
        &[pick(Property::X, 1, 1000)],
        KeyEdit::Shift { by_ms: -490 },
    );
    assert_eq!(ats(&result, Property::X), vec![0, 500]);
}

#[test]
fn a_shift_stops_at_zero_for_the_earliest_picked_key() {
    let s = scene(vec![key(1, 200, 0.0), key(1, 1000, 100.0)], vec![]);
    let picks = [pick(Property::X, 1, 200), pick(Property::X, 1, 1000)];
    let result = edited(s, &picks, KeyEdit::Shift { by_ms: -5000 });
    assert_eq!(ats(&result, Property::X), vec![0, 800]);
}

#[test]
fn a_key_landing_on_an_unpicked_key_replaces_it() {
    let s = scene(
        vec![key(1, 0, 0.0), key(1, 500, 50.0), key(1, 1000, 100.0)],
        vec![],
    );
    let scene_before = s.clone();
    let result = edited(
        s,
        &[pick(Property::X, 1, 1000)],
        KeyEdit::Shift { by_ms: -500 },
    );
    assert_eq!(ats(&result, Property::X), vec![0, 500]);
    let track = result
        .element(&ElementId::new("rect", 1))
        .unwrap()
        .track(Property::X)
        .unwrap();
    assert_eq!(track[1].v, Value::Number(Ratio::from_f64(100.0).unwrap()));
    // Undo restores both keys.
    let ops = apply(
        &scene_before,
        &[],
        &[pick(Property::X, 1, 1000)],
        &KeyEdit::Shift { by_ms: -500 },
    )
    .unwrap()
    .ops;
    let mut document = Document::new(Settings::default(), vec![scene_before.clone()]).unwrap();
    let inverses: Vec<Op> = ops
        .into_iter()
        .map(|op| document.apply(op).unwrap())
        .collect();
    for inverse in inverses.into_iter().rev() {
        document.apply(inverse).unwrap();
    }
    assert_eq!(document.scene(&scene_id()).unwrap(), &scene_before);
}

#[test]
fn picked_keys_can_move_past_unpicked_ones() {
    let s = scene(
        vec![key(1, 0, 0.0), key(1, 500, 50.0), key(1, 1000, 100.0)],
        vec![],
    );
    let result = edited(s, &[pick(Property::X, 1, 0)], KeyEdit::Shift { by_ms: 700 });
    assert_eq!(ats(&result, Property::X), vec![500, 700, 1000]);
}

#[test]
fn keys_never_change_segment() {
    let s = scene(vec![key(1, 0, 0.0), key(2, 300, 100.0)], vec![]);
    let result = edited(
        s,
        &[pick(Property::X, 2, 300)],
        KeyEdit::Shift { by_ms: 2000 },
    );
    assert_eq!(times(&result, Property::X), vec![(1, 0), (2, 2300)]);
}

#[test]
fn a_stretch_scales_about_a_moment() {
    let s = scene(
        vec![key(1, 0, 0.0), key(1, 600, 50.0), key(1, 1000, 100.0)],
        vec![],
    );
    let picks = [
        pick(Property::X, 1, 0),
        pick(Property::X, 1, 600),
        pick(Property::X, 1, 1000),
    ];
    let result = edited(
        s,
        &picks,
        KeyEdit::Stretch {
            factor: 1.5,
            about_ms: 0,
        },
    );
    assert_eq!(ats(&result, Property::X), vec![0, 900, 1500]);
}

#[test]
fn a_stretch_that_merges_two_keys_is_refused() {
    let s = scene(
        vec![key(1, 0, 0.0), key(1, 40, 50.0), key(1, 1000, 100.0)],
        vec![],
    );
    let picks = [
        pick(Property::X, 1, 0),
        pick(Property::X, 1, 40),
        pick(Property::X, 1, 1000),
    ];
    let error = apply(
        &s,
        &[],
        &picks,
        &KeyEdit::Stretch {
            factor: 0.1,
            about_ms: 0,
        },
    )
    .unwrap_err();
    assert_eq!(error, OpError::KeysWouldMerge("x".to_string()));
    for factor in [0.0, -1.0, f64::NAN] {
        assert!(
            apply(
                &s,
                &[],
                &picks,
                &KeyEdit::Stretch {
                    factor,
                    about_ms: 0
                }
            )
            .is_err()
        );
    }
}

#[test]
fn ease_and_delete_touch_only_the_picks() {
    let s = scene(
        vec![key(1, 0, 0.0), key(1, 500, 50.0), key(1, 1000, 100.0)],
        vec![],
    );
    let eased = edited(
        s.clone(),
        &[pick(Property::X, 1, 500)],
        KeyEdit::Ease {
            ease: Ease::EaseOut,
        },
    );
    let eases: Vec<Ease> = eased
        .element(&ElementId::new("rect", 1))
        .unwrap()
        .track(Property::X)
        .unwrap()
        .iter()
        .map(|k| k.ease)
        .collect();
    assert_eq!(eases, vec![Ease::Linear, Ease::EaseOut, Ease::Linear]);
    let deleted = edited(s, &[pick(Property::X, 1, 500)], KeyEdit::Delete);
    assert_eq!(ats(&deleted, Property::X), vec![0, 1000]);
}

#[test]
fn a_key_added_here_holds_the_value_at_that_moment() {
    let s = scene(vec![key(1, 0, 0.0), key(1, 1000, 100.0)], vec![]);
    let edit = KeyEdit::AddHere {
        element: ElementId::new("rect", 1),
        property: Property::X,
        segment: SegmentId::new(1),
        at: 310,
        ease: Ease::EaseInOut,
    };
    let result = apply(&s, &[], &[], &edit).unwrap();
    assert_eq!(result.picks, vec![pick(Property::X, 1, 300)]);
    let after = edited(s, &[], edit);
    let track = after
        .element(&ElementId::new("rect", 1))
        .unwrap()
        .track(Property::X)
        .unwrap();
    assert_eq!(track[1].at, 300);
    assert_eq!(track[1].v, Value::Number(Ratio::from_f64(30.0).unwrap()));
    assert_eq!(track[1].ease, Ease::EaseInOut);
}

#[test]
fn an_unknown_pick_changes_nothing() {
    let s = scene(vec![key(1, 0, 0.0), key(1, 1000, 100.0)], vec![]);
    let error = apply(&s, &[], &[pick(Property::X, 1, 500)], &KeyEdit::Delete).unwrap_err();
    assert_eq!(
        error,
        OpError::UnknownKey("no x keyframe at 0.5 s in segment 1".to_string())
    );
}

#[test]
fn an_edit_that_changes_nothing_gives_no_ops() {
    let s = scene(vec![key(1, 0, 0.0), key(1, 1000, 100.0)], vec![]);
    let result = apply(
        &s,
        &[],
        &[pick(Property::X, 1, 1000)],
        &KeyEdit::Shift { by_ms: 0 },
    )
    .unwrap();
    assert!(result.ops.is_empty());
    let result = apply(
        &s,
        &[],
        &[pick(Property::X, 1, 0)],
        &KeyEdit::Ease { ease: Ease::Linear },
    )
    .unwrap();
    assert!(result.ops.is_empty());
}

#[test]
fn moving_the_latest_key_changes_only_that_segments_duration() {
    let s = scene(
        vec![
            key(1, 0, 0.0),
            key(1, 1000, 100.0),
            key(2, 0, 0.0),
            key(2, 700, 10.0),
        ],
        vec![key(1, 1000, 1.0)],
    );
    let before = s.durations();
    let result = edited(
        s,
        &[pick(Property::X, 1, 1000)],
        KeyEdit::Shift { by_ms: 500 },
    );
    let after = result.durations();
    assert_eq!(before, vec![1000, 700, 0]);
    assert_eq!(after, vec![1500, 700, 0]);
}

#[test]
fn picks_on_several_tracks_move_together() {
    let s = scene(
        vec![key(1, 0, 0.0), key(1, 1000, 100.0)],
        vec![key(1, 0, 1.0), key(1, 1000, 0.5)],
    );
    let picks = [pick(Property::X, 1, 1000), pick(Property::Opacity, 1, 1000)];
    let result = apply(&s, &[], &picks, &KeyEdit::Shift { by_ms: 200 }).unwrap();
    assert_eq!(result.ops.len(), 2);
    assert_eq!(
        result.picks,
        vec![pick(Property::X, 1, 1200), pick(Property::Opacity, 1, 1200)]
    );
}

fn hold(at: u32) -> KeyEdit {
    KeyEdit::HoldHere {
        element: ElementId::new("rect", 1),
        property: Property::X,
        segment: SegmentId::new(1),
        at,
        ease: Ease::EaseInOut,
    }
}

#[test]
fn a_hold_repeats_the_previous_keys_value() {
    let s = scene(vec![key(1, 0, 100.0), key(1, 1000, 900.0)], vec![]);
    let after = edited(s, &[], hold(600));
    let track = after
        .element(&ElementId::new("rect", 1))
        .unwrap()
        .track(Property::X)
        .unwrap();
    assert_eq!(track[1].at, 600);
    assert_eq!(track[1].v, Value::Number(Ratio::from_f64(100.0).unwrap()));
}

#[test]
fn a_hold_on_an_existing_key_keeps_its_easing() {
    let mut keys = vec![key(1, 0, 100.0), key(1, 600, 500.0), key(1, 1000, 900.0)];
    keys[1].ease = Ease::Step;
    let after = edited(scene(keys, vec![]), &[], hold(600));
    let track = after
        .element(&ElementId::new("rect", 1))
        .unwrap()
        .track(Property::X)
        .unwrap();
    assert_eq!(track.len(), 3);
    assert_eq!(track[1].v, Value::Number(Ratio::from_f64(100.0).unwrap()));
    assert_eq!(track[1].ease, Ease::Step);
}

#[test]
fn a_hold_can_use_a_key_from_an_earlier_segment() {
    let s = scene(vec![key(1, 500, 300.0), key(2, 800, 900.0)], vec![]);
    let edit = KeyEdit::HoldHere {
        element: ElementId::new("rect", 1),
        property: Property::X,
        segment: SegmentId::new(2),
        at: 400,
        ease: Ease::EaseInOut,
    };
    let after = edited(s, &[], edit);
    let track = after
        .element(&ElementId::new("rect", 1))
        .unwrap()
        .track(Property::X)
        .unwrap();
    assert_eq!(track[1].v, Value::Number(Ratio::from_f64(300.0).unwrap()));
}

#[test]
fn a_hold_without_an_earlier_key_is_refused() {
    let s = scene(vec![key(1, 500, 300.0)], vec![]);
    let error = apply(&s, &[], &[], &hold(200)).unwrap_err();
    assert_eq!(
        error,
        OpError::UnknownKey("no earlier x keyframe to hold before 0.2 s in segment 1".to_string())
    );
}

// ---- keys of variables (feature 017) -----------------------------------------------

use fairyflow_core::{Group, VarType, VarValue, Variable};

fn clock(keys: Vec<Key>) -> Scene {
    let holder = Element::new(
        ElementId::new("group", 1),
        Placement::origin(),
        ElementKind::Group(Group::default()),
    )
    .with_var(
        "hours",
        Variable {
            ty: VarType::Number,
            value: VarValue::Keys(keys),
        },
    );
    Scene::new(scene_id(), "a".to_string(), vec![holder]).with_segments(vec![
        Segment::new(SegmentId::new(1), Some("c1".to_string())),
        Segment::new(SegmentId::new(2), None),
    ])
}

fn var_pick(segment: u64, at: u32) -> KeyPick {
    KeyPick {
        element: ElementId::new("group", 1),
        property: Property::X,
        variable: Some("hours".to_string()),
        segment: SegmentId::new(segment),
        at,
    }
}

fn keys_after(scene: &Scene, ops: Vec<Op>) -> Vec<(u64, u32, f64)> {
    let mut doc = Document::new(Settings::default(), vec![scene.clone()]).unwrap();
    let mut history = fairyflow_core::History::new();
    history
        .commit(&mut doc, fairyflow_core::Transaction::new(ops))
        .unwrap();
    let holder = doc.scenes()[0]
        .element(&ElementId::new("group", 1))
        .unwrap();
    match &holder.vars()["hours"].value {
        VarValue::Keys(keys) => keys
            .iter()
            .map(|k| (k.seg.number(), k.at, k.v.as_number().unwrap()))
            .collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn variable_keys_move_ease_and_delete_like_property_keys() {
    let scene = clock(vec![key(1, 0, 3.0), key(1, 1000, 6.0)]);
    let colors = [];
    let moved = apply(
        &scene,
        &colors,
        &[var_pick(1, 1000)],
        &KeyEdit::Shift { by_ms: 500 },
    )
    .unwrap();
    assert_eq!(
        keys_after(&scene, moved.ops),
        vec![(1, 0, 3.0), (1, 1500, 6.0)]
    );
    assert_eq!(moved.picks[0].at, 1500);
    let eased = apply(
        &scene,
        &colors,
        &[var_pick(1, 0)],
        &KeyEdit::Ease { ease: Ease::EaseIn },
    )
    .unwrap();
    assert_eq!(eased.ops.len(), 1);
    let deleted = apply(&scene, &colors, &[var_pick(1, 1000)], &KeyEdit::Delete).unwrap();
    assert_eq!(keys_after(&scene, deleted.ops), vec![(1, 0, 3.0)]);
    assert!(apply(&scene, &colors, &[var_pick(1, 7)], &KeyEdit::Delete).is_err());
}

#[test]
fn a_variable_key_added_here_holds_the_value_at_that_moment() {
    let scene = clock(vec![key(1, 0, 3.0), key(1, 1000, 6.0)]);
    let added = apply(
        &scene,
        &[],
        &[],
        &KeyEdit::AddHereVariable {
            element: ElementId::new("group", 1),
            name: "hours".to_string(),
            segment: SegmentId::new(1),
            at: 500,
            ease: Ease::Linear,
            hold: false,
        },
    )
    .unwrap();
    assert_eq!(
        keys_after(&scene, added.ops),
        vec![(1, 0, 3.0), (1, 500, 4.5), (1, 1000, 6.0)]
    );
}
