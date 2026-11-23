//! Every row of "Editing at the playhead" in the data model.

use ff2_core::model::Defaults;
use ff2_core::timeline::{EditContext, edit_properties};
use ff2_core::{
    Color, Coord, Document, Ease, Element, ElementId, ElementKind, Key, Placement, Property, Ratio,
    Rect, Scene, SceneId, Segment, SegmentId, Settings, Transaction, Value,
};

fn key(segment: u64, at: u32, value: f64) -> Key {
    Key {
        seg: SegmentId::new(segment),
        at,
        v: Value::Number(Ratio::from_f64(value).unwrap()),
        ease: Ease::Linear,
    }
}

fn id() -> ElementId {
    ElementId::new("rect", 1)
}

fn rect() -> Element {
    Element::new(
        id(),
        Placement::at(Coord::from_pixels(7), Coord::ZERO),
        ElementKind::Rect(Rect::new(
            (Coord::from_pixels(10), Coord::from_pixels(10)),
            Color::from_rgba8(0, 0, 0, 255),
            None,
            Coord::ZERO,
        )),
    )
}

fn document(element: Element) -> Document {
    let scene = Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), vec![element])
        .with_segments(vec![
            Segment::new(SegmentId::new(1), Some("one".to_string())),
            Segment::new(SegmentId::new(2), None),
        ]);
    Document::new(Settings::default(), vec![scene]).unwrap()
}

/// Applies an edit and returns the track and the hint.
fn edit(
    element: Element,
    property: Property,
    value: Value,
    playhead: (usize, f64),
    record: bool,
) -> (Document, Option<String>) {
    let mut doc = document(element);
    let defaults = Defaults::default();
    let context = EditContext {
        playhead,
        record,
        defaults: &defaults,
        colors: &[],
        preview: false,
        resolved: None,
    };
    let done = edit_properties(&doc.scenes()[0], &[(id(), property, value)], context).unwrap();
    doc.apply_transaction(Transaction::new(done.ops)).unwrap();
    (doc, done.hint)
}

fn number(value: f64) -> Value {
    Value::Number(Ratio::from_f64(value).unwrap())
}

fn track(doc: &Document, property: Property) -> Vec<(String, u32, f64)> {
    doc.scenes()[0].elements()[0]
        .track(property)
        .unwrap_or(&[])
        .iter()
        .map(|k| (k.seg.to_string(), k.at, k.v.as_number().unwrap()))
        .collect()
}

fn keyed(keys: Vec<Key>) -> Element {
    rect().with_track(Property::X, keys)
}

fn t(segment: &str, at: u32, value: f64) -> (String, u32, f64) {
    (segment.to_string(), at, value)
}

#[test]
fn record_inside_a_segment_adds_a_key_at_the_playhead() {
    let (doc, _) = edit(
        keyed(vec![key(1, 0, 0.0), key(1, 1000, 100.0)]),
        Property::X,
        number(70.0),
        (0, 500.0),
        true,
    );
    assert_eq!(
        track(&doc, Property::X),
        vec![t("s1", 0, 0.0), t("s1", 500, 70.0), t("s1", 1000, 100.0)]
    );
}

#[test]
fn record_on_a_key_updates_it_and_keeps_its_easing() {
    let mut eased = key(1, 500, 10.0);
    eased.ease = Ease::Step;
    let (doc, _) = edit(
        keyed(vec![key(1, 0, 0.0), eased, key(1, 1000, 100.0)]),
        Property::X,
        number(20.0),
        (0, 500.0),
        true,
    );
    let element = &doc.scenes()[0].elements()[0];
    assert_eq!(element.track(Property::X).unwrap()[1].ease, Ease::Step);
    assert_eq!(track(&doc, Property::X)[1], t("s1", 500, 20.0));
}

#[test]
fn record_at_the_end_of_an_empty_segment_grows_it_to_a_transition() {
    let mut doc = document(rect());
    let defaults = Defaults::default();
    let context = EditContext {
        playhead: (0, 0.0),
        record: true,
        defaults: &defaults,
        colors: &[],
        preview: false,
        resolved: None,
    };
    let done = edit_properties(
        &doc.scenes()[0],
        &[(id(), Property::X, number(50.0))],
        context,
    )
    .unwrap();
    assert_eq!(done.moved_ms, Some(500));
    doc.apply_transaction(Transaction::new(done.ops)).unwrap();
    assert_eq!(
        track(&doc, Property::X),
        vec![t("s1", 0, 7.0), t("s1", 500, 50.0)]
    );
    let element = &doc.scenes()[0].elements()[0];
    assert_eq!(element.track(Property::X).unwrap()[1].ease, Ease::EaseInOut);
}

#[test]
fn record_at_the_end_of_a_long_segment_finishes_there_and_keeps_its_length() {
    let element = keyed(vec![key(1, 0, 0.0), key(1, 2000, 100.0)]);
    let mut doc = document(element);
    let defaults = Defaults::default();
    let context = EditContext {
        playhead: (0, 2000.0),
        record: true,
        defaults: &defaults,
        colors: &[],
        preview: false,
        resolved: None,
    };
    let done = edit_properties(
        &doc.scenes()[0],
        &[(id(), Property::Y, number(50.0))],
        context,
    )
    .unwrap();
    assert_eq!(done.moved_ms, None);
    doc.apply_transaction(Transaction::new(done.ops)).unwrap();
    assert_eq!(
        track(&doc, Property::Y),
        vec![t("s1", 1500, 0.0), t("s1", 2000, 50.0)]
    );
    assert_eq!(doc.scenes()[0].durations()[0], 2000);
}

#[test]
fn the_transition_starts_from_the_value_at_its_start() {
    // Another track makes the segment 1.2 s long, so the transition starts at 0.7 s.
    let element = keyed(vec![key(1, 0, 0.0), key(1, 1000, 100.0)])
        .with_track(Property::Y, vec![key(1, 1200, 1.0)]);
    let (doc, _) = edit(element, Property::X, number(300.0), (0, 1200.0), true);
    assert_eq!(
        track(&doc, Property::X),
        vec![
            t("s1", 0, 0.0),
            t("s1", 700, 70.0),
            t("s1", 1000, 100.0),
            t("s1", 1200, 300.0)
        ]
    );
}

#[test]
fn a_second_change_at_the_same_cue_updates_the_end_value() {
    let (doc, _) = edit(
        keyed(vec![key(1, 0, 7.0), key(1, 500, 50.0)]),
        Property::X,
        number(80.0),
        (0, 500.0),
        true,
    );
    assert_eq!(
        track(&doc, Property::X),
        vec![t("s1", 0, 7.0), t("s1", 500, 80.0)]
    );
}

#[test]
fn elements_changed_at_one_cue_move_together() {
    let (doc, _) = edit(
        keyed(vec![key(1, 0, 7.0), key(1, 500, 50.0)]),
        Property::Y,
        number(40.0),
        (0, 500.0),
        true,
    );
    assert_eq!(
        track(&doc, Property::Y),
        vec![t("s1", 0, 0.0), t("s1", 500, 40.0)]
    );
}

#[test]
fn record_at_the_end_of_a_scene_adds_no_segment() {
    let (doc, _) = edit(rect(), Property::X, number(50.0), (1, 0.0), true);
    assert_eq!(doc.scenes()[0].segments().len(), 2);
    assert_eq!(
        track(&doc, Property::X),
        vec![t("s2", 0, 7.0), t("s2", 500, 50.0)]
    );
}

#[test]
fn time_zero_of_an_animated_segment_is_an_ordinary_key() {
    let (doc, _) = edit(
        keyed(vec![key(2, 500, 5.0), key(2, 1000, 9.0)]),
        Property::X,
        number(50.0),
        (1, 0.0),
        true,
    );
    assert_eq!(
        track(&doc, Property::X),
        vec![t("s2", 0, 50.0), t("s2", 500, 5.0), t("s2", 1000, 9.0)]
    );
}

#[test]
fn record_off_on_a_key_changes_only_that_key() {
    let (doc, hint) = edit(
        keyed(vec![key(1, 0, 0.0), key(1, 500, 10.0)]),
        Property::X,
        number(30.0),
        (0, 500.0),
        false,
    );
    assert_eq!(hint, None);
    assert_eq!(
        track(&doc, Property::X),
        vec![t("s1", 0, 0.0), t("s1", 500, 30.0)]
    );
}

#[test]
fn record_off_between_keys_shifts_the_whole_track_with_a_hint() {
    let (doc, hint) = edit(
        keyed(vec![key(1, 0, 0.0), key(1, 1000, 100.0)]),
        Property::X,
        number(72.0),
        (0, 500.0),
        false,
    );
    assert_eq!(
        track(&doc, Property::X),
        vec![t("s1", 0, 22.0), t("s1", 1000, 122.0)]
    );
    assert_eq!(
        hint.as_deref(),
        Some(
            "Moving all keyframes of x (2 keyframes) by +22, because the playhead is not on a \
             keyframe. Turn on Record or move the playhead onto a keyframe to change one key."
        )
    );
}

#[test]
fn shifts_of_several_properties_are_one_hint_with_plurals() {
    let element = rect()
        .with_track(
            Property::X,
            vec![key(1, 0, 0.0), key(1, 500, 5.0), key(1, 1000, 100.0)],
        )
        .with_track(Property::Y, vec![key(1, 0, 10.0)]);
    let mut doc = document(element);
    let defaults = Defaults::default();
    let context = EditContext {
        playhead: (0, 250.0),
        record: false,
        defaults: &defaults,
        colors: &[],
        preview: false,
        resolved: None,
    };
    // x is 2.5 at the playhead, y is 10.
    let edits = [
        (id(), Property::X, number(24.5)),
        (id(), Property::Y, number(2.0)),
    ];
    let done = edit_properties(&doc.scenes()[0], &edits, context).unwrap();
    doc.apply_transaction(Transaction::new(done.ops)).unwrap();
    assert_eq!(
        done.hint.as_deref(),
        Some(
            "Moving all keyframes of x (3 keyframes) by +22 and y (1 keyframe) by -8, because the \
             playhead is not on a keyframe. Turn on Record or move the playhead onto a keyframe to \
             change one key."
        )
    );
}

#[test]
fn no_shift_hint_on_a_key_with_record_on_or_without_keys() {
    let keys = || keyed(vec![key(1, 0, 0.0), key(1, 1000, 100.0)]);
    assert_eq!(
        edit(keys(), Property::X, number(5.0), (0, 0.0), false).1,
        None
    );
    assert_eq!(
        edit(keys(), Property::X, number(5.0), (0, 500.0), true).1,
        None
    );
    assert_eq!(
        edit(rect(), Property::X, number(5.0), (0, 500.0), false).1,
        None
    );
}

#[test]
fn record_off_after_the_last_key_also_shifts() {
    let (doc, _) = edit(
        keyed(vec![key(1, 0, 10.0)]),
        Property::X,
        number(15.0),
        (1, 0.0),
        false,
    );
    assert_eq!(track(&doc, Property::X), vec![t("s1", 0, 15.0)]);
}

#[test]
fn record_off_before_the_first_key_also_shifts() {
    let (doc, _) = edit(
        keyed(vec![key(2, 100, 10.0), key(2, 200, 20.0)]),
        Property::X,
        number(30.0),
        (0, 0.0),
        false,
    );
    assert_eq!(
        track(&doc, Property::X),
        vec![t("s2", 100, 30.0), t("s2", 200, 40.0)]
    );
}

#[test]
fn record_off_with_no_track_sets_the_value() {
    let (doc, _) = edit(rect(), Property::Opacity, number(0.5), (0, 0.0), false);
    let element = &doc.scenes()[0].elements()[0];
    assert!(element.track(Property::Opacity).is_none());
    assert_eq!(element.transform().opacity(), Ratio::from_f64(0.5).unwrap());
}

#[test]
fn record_off_with_no_track_moves_the_placement() {
    let (doc, _) = edit(rect(), Property::X, number(90.0), (0, 0.0), false);
    assert_eq!(
        doc.scenes()[0].elements()[0].placement(),
        &Placement::at(Coord::from_pixels(90), Coord::ZERO)
    );
}

#[test]
fn a_color_changes_the_nearest_key_instead_of_shifting() {
    let color = |at, r| Key {
        seg: SegmentId::new(1),
        at,
        v: Value::Color(Color::from_rgba8(r, 0, 0, 255).into()),
        ease: Ease::Linear,
    };
    let element = rect().with_track(Property::Fill, vec![color(0, 10), color(1000, 20)]);
    let (doc, hint) = edit(
        element,
        Property::Fill,
        Value::Color(Color::from_rgba8(99, 0, 0, 255).into()),
        (0, 500.0),
        false,
    );
    assert_eq!(hint, None);
    let keys = doc.scenes()[0].elements()[0]
        .track(Property::Fill)
        .unwrap()
        .to_vec();
    assert_eq!(
        keys[0].v.as_color().unwrap().literal().unwrap().rgba8()[0],
        99
    );
    assert_eq!(
        keys[1].v.as_color().unwrap().literal().unwrap().rgba8()[0],
        20
    );
}

#[test]
fn a_preview_shows_a_transition_at_the_playhead() {
    let doc = document(rect());
    let defaults = Defaults::default();
    let context = EditContext {
        playhead: (0, 0.0),
        record: true,
        defaults: &defaults,
        colors: &[],
        preview: true,
        resolved: None,
    };
    let done = edit_properties(
        &doc.scenes()[0],
        &[(id(), Property::X, number(50.0))],
        context,
    )
    .unwrap();
    let scene = doc.scenes()[0].id().clone();
    let preview = doc.preview_scene(&scene, &done.ops).unwrap();
    assert_eq!(preview.elements()[0].track(Property::X).unwrap()[0].at, 0);
    assert_eq!(preview.elements()[0].track(Property::X).unwrap().len(), 1);
}

// ---- Feature 011: moving an automatically placed element (FR-018) -------------------------

#[test]
fn moving_an_automatic_element_fixes_it_where_it_is_plus_the_move() {
    let mut element = rect();
    element = Element::new(
        id(),
        Placement::Auto { align: None },
        element.kind().clone(),
    );
    let mut doc = document(element);
    let defaults = Defaults::default();
    let scene = doc.scenes()[0].clone();
    let resolved = ff2_core::evaluate(
        &scene,
        doc.settings(),
        0,
        0.0,
        &ff2_core::eval::NullMeasurer,
    );
    // Centered on the default 1920 × 1080 slide: the 10 × 10 rectangle is at (955, 535).
    let context = EditContext {
        playhead: (0, 0.0),
        record: false,
        defaults: &defaults,
        colors: &[],
        preview: false,
        resolved: Some(&resolved),
    };
    let done = edit_properties(&scene, &[(id(), Property::X, number(965.0))], context).unwrap();
    doc.apply_transaction(Transaction::new(done.ops)).unwrap();
    let placement = doc.scenes()[0].element(&id()).unwrap().placement().clone();
    assert_eq!(
        placement,
        Placement::at(Coord::from_pixels(965), Coord::from_pixels(535))
    );
}

#[test]
fn recording_a_move_of_an_automatic_element_animates_from_where_it_was() {
    let element = Element::new(id(), Placement::Auto { align: None }, rect().kind().clone());
    let mut doc = document(element);
    let defaults = Defaults::default();
    let scene = doc.scenes()[0].clone();
    let resolved = ff2_core::evaluate(
        &scene,
        doc.settings(),
        1,
        0.0,
        &ff2_core::eval::NullMeasurer,
    );
    let context = EditContext {
        playhead: (1, 0.0),
        record: true,
        defaults: &defaults,
        colors: &[],
        preview: false,
        resolved: Some(&resolved),
    };
    let done = edit_properties(&scene, &[(id(), Property::X, number(100.0))], context).unwrap();
    doc.apply_transaction(Transaction::new(done.ops)).unwrap();
    let element = doc.scenes()[0].element(&id()).unwrap();
    assert_eq!(
        element.placement(),
        &Placement::at(Coord::from_pixels(955), Coord::from_pixels(535))
    );
    let first = &element.track(Property::X).unwrap()[0];
    assert_eq!(first.v, number(955.0), "the animation starts where it was");
}

/// Feature 024 (FR-001): setting a path's fill outside record mode changes only the fill. Its
/// heads, pinned end, shape and stroke stay.
#[test]
fn path_fill_keeps_heads() {
    use ff2_core::model::{Path, Stroke};
    use ff2_core::{Head, HeadStyle, Node, PathEnd, Shape};
    let px = Coord::from_pixels;
    let stroke = Stroke {
        color: Color::from_rgba8(255, 255, 255, 255).into(),
        width: px(3),
    };
    let head = |style| Head {
        style,
        size: px(20),
    };
    let arrow = Path::arrow(
        PathEnd::at(px(300), px(100)),
        Shape::new(
            vec![Node::corner(px(0), px(0)), Node::corner(px(300), px(0))],
            false,
        ),
        stroke.clone(),
        head(HeadStyle::Dot),
        head(HeadStyle::Triangle),
    );
    let id = ElementId::new("path", 1);
    let element = Element::new(
        id.clone(),
        Placement::at(px(10), px(20)),
        ElementKind::Path(arrow.clone()),
    );
    let mut doc = document(element);
    let defaults = Defaults::default();
    let context = EditContext {
        playhead: (0, 0.0),
        record: false,
        defaults: &defaults,
        colors: &[],
        preview: false,
        resolved: None,
    };
    let red = Color::from_rgba8(255, 0, 0, 255);
    let done = edit_properties(
        &doc.scenes()[0],
        &[(id, Property::Fill, Value::Color(red.into()))],
        context,
    )
    .unwrap();
    doc.apply_transaction(Transaction::new(done.ops)).unwrap();
    let ElementKind::Path(after) = doc.scenes()[0].elements()[0].kind() else {
        panic!("still a path");
    };
    assert_eq!(after.fill(), Some(&red.into()));
    assert_eq!(after.start_head(), arrow.start_head());
    assert_eq!(after.end_head(), arrow.end_head());
    assert_eq!(after.end(), arrow.end());
    assert_eq!(after.shape(), arrow.shape());
    assert_eq!(after.stroke(), arrow.stroke());
}
