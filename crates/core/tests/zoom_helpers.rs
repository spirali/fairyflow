//! `zoom_to` and `zoom_out` (feature 036, research R-10).

use fairyflow_core::NullMeasurer;
use fairyflow_core::timeline::{
    CameraOwner, Fit, ZoomMove, ZoomTarget, zoom_out_keys, zoom_to_keys,
};
use fairyflow_core::{
    Color, Coord, Document, Ease, Element, ElementId, ElementKind, Group, Key, Op, OpError,
    Placement, Property, Ratio, Rect, ResolvedScene, Scene, SceneId, Settings, Transaction, Value,
    evaluate,
};

fn px(v: i32) -> Coord {
    Coord::from_pixels(v)
}

fn rect(n: u64, x: i32, y: i32, w: i32, h: i32) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::at(px(x), px(y)),
        ElementKind::Rect(Rect::new(
            (px(w), px(h)),
            Color::from_rgba8(1, 2, 3, 255),
            None,
            Coord::ZERO,
        )),
    )
}

fn group_id() -> ElementId {
    ElementId::new("group", 1)
}

fn settings() -> Settings {
    Settings {
        transition_ease: Ease::Linear,
        ..Settings::default()
    }
}

/// A 400×200 group at (100, 100) holding a 40×20 rect at (40, 20) and an 80×20 one at
/// (300, 150), and a rect outside it. `with` changes the group.
fn document(with: impl FnOnce(Element) -> Element) -> Document {
    let group = Element::new(
        group_id(),
        Placement::at(px(100), px(100)),
        ElementKind::Group(Group::default().with_size(Some(px(400)), Some(px(200)))),
    )
    .with_children(vec![
        rect(1, 40, 20, 40, 20),
        rect(2, 300, 150, 80, 20),
        Element::new(
            ElementId::new("group", 2),
            Placement::at(px(10), px(10)),
            ElementKind::Group(Group::default()),
        ),
    ]);
    let scene = Scene::new(
        SceneId::parse("s").unwrap(),
        "s".to_string(),
        vec![with(group), rect(3, 800, 800, 50, 50)],
    );
    Document::new(settings(), vec![scene]).unwrap()
}

fn scene(document: &Document) -> &Scene {
    &document.scenes()[0]
}

fn resolve(document: &Document, t: f64) -> ResolvedScene {
    evaluate(scene(document), document.settings(), 0, t, &NullMeasurer)
}

fn step(at_ms: u32, ms: u32) -> ZoomMove {
    ZoomMove {
        segment_index: 0,
        at_ms,
        ms,
        ease: Ease::Linear,
    }
}

fn target(id: ElementId) -> ZoomTarget {
    ZoomTarget { id, part: None }
}

fn zoom_to(
    document: &Document,
    on: ElementId,
    pad: f64,
    fit: Fit,
    at: ZoomMove,
) -> Result<Vec<Op>, OpError> {
    let resolved = resolve(document, f64::from(at.at_ms));
    let owner = CameraOwner::Group(group_id());
    zoom_to_keys(
        scene(document),
        &resolved,
        &owner,
        &target(on),
        pad,
        fit,
        at,
    )
}

fn apply(document: &mut Document, ops: Vec<Op>) {
    document.apply_transaction(Transaction::new(ops)).unwrap();
}

fn keys(document: &Document, property: Property) -> Vec<(u32, Value)> {
    scene(document)
        .element(&group_id())
        .unwrap()
        .track(property)
        .unwrap_or_default()
        .iter()
        .map(|k| (k.at, k.v.clone()))
        .collect()
}

fn zoom(value: f64) -> Value {
    Value::Number(Ratio::from_f64(value).unwrap())
}

fn focus(x: f64, y: f64) -> Value {
    Value::Point(Coord::from_f64(x).unwrap(), Coord::from_f64(y).unwrap())
}

/// The camera of the group as drawn at `t`.
fn camera(document: &Document, t: f64) -> (f64, (f64, f64)) {
    let resolved = resolve(document, t);
    let camera = resolved.get(&group_id()).unwrap().camera.unwrap();
    (camera.zoom, camera.focus)
}

/// Where an element is drawn on the slide at `t`.
fn drawn(document: &Document, id: ElementId, t: f64) -> (f64, f64, f64, f64) {
    let resolved = resolve(document, t);
    let e = resolved.get(&id).unwrap();
    let b = e.transform.apply_bounds(e.local_bounds);
    (b.x, b.y, b.w, b.h)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.01
}

#[test]
fn each_fit_sizes_the_target_to_the_box_less_the_padding() {
    // The rect is 40×20; the box less 40 pixels a side is 320×120.
    for (fit, expected) in [(Fit::Contain, 6.0), (Fit::Width, 8.0), (Fit::Height, 6.0)] {
        let mut doc = document(|e| e);
        let ops = zoom_to(&doc, ElementId::new("rect", 1), 40.0, fit, step(0, 600)).unwrap();
        apply(&mut doc, ops);
        let (z, f) = camera(&doc, 600.0);
        assert!(close(z, expected), "{fit:?}: {z}");
        assert!(close(f.0, 60.0) && close(f.1, 30.0), "{f:?}");
    }
}

#[test]
fn the_padding_is_slide_pixels_at_the_final_zoom() {
    let mut doc = document(|e| e);
    let ops = zoom_to(
        &doc,
        ElementId::new("rect", 1),
        40.0,
        Fit::Contain,
        step(0, 600),
    )
    .unwrap();
    apply(&mut doc, ops);
    // 6× makes the rect 240×120, centred in the box at (100, 100): 40 pixels above and below.
    let (x, y, w, h) = drawn(&doc, ElementId::new("rect", 1), 600.0);
    assert!(close(w, 240.0) && close(h, 120.0), "{w}×{h}");
    assert!(close(y, 140.0) && close(y + h, 260.0), "{y}");
    assert!(close(x, 180.0), "{x}");
}

#[test]
fn both_tracks_are_keyed_at_both_moments_from_the_current_camera() {
    let mut doc = document(|e| e);
    let ops = zoom_to(
        &doc,
        ElementId::new("rect", 1),
        40.0,
        Fit::Contain,
        step(1000, 600),
    )
    .unwrap();
    apply(&mut doc, ops);
    assert_eq!(
        keys(&doc, Property::Zoom),
        [(1000, zoom(1.0)), (1600, zoom(6.0))]
    );
    assert_eq!(
        keys(&doc, Property::Focus),
        [(1000, focus(200.0, 100.0)), (1600, focus(60.0, 30.0))]
    );
    // The segment grows to take the move.
    assert!(scene(&doc).durations()[0] >= 1600);
}

#[test]
fn keys_at_the_two_moments_are_replaced_and_the_rest_kept() {
    let key = |at, z| Key {
        seg: fairyflow_core::SegmentId::new(1),
        at,
        v: zoom(z),
        ease: Ease::Linear,
    };
    let mut doc = document(|e| {
        e.with_track(
            Property::Zoom,
            vec![key(0, 1.0), key(1600, 9.0), key(3000, 2.0)],
        )
    });
    let ops = zoom_to(
        &doc,
        ElementId::new("rect", 1),
        40.0,
        Fit::Contain,
        step(1000, 600),
    )
    .unwrap();
    apply(&mut doc, ops);
    let ats: Vec<_> = keys(&doc, Property::Zoom)
        .into_iter()
        .map(|(at, _)| at)
        .collect();
    assert_eq!(ats, [0, 1000, 1600, 3000]);
    assert_eq!(keys(&doc, Property::Zoom)[2].1, zoom(6.0));
}

#[test]
fn a_move_of_no_time_writes_one_key() {
    let mut doc = document(|e| e);
    let ops = zoom_to(
        &doc,
        ElementId::new("rect", 1),
        40.0,
        Fit::Contain,
        step(500, 0),
    )
    .unwrap();
    apply(&mut doc, ops);
    assert_eq!(keys(&doc, Property::Zoom), [(500, zoom(6.0))]);
    assert_eq!(keys(&doc, Property::Focus), [(500, focus(60.0, 30.0))]);
}

#[test]
fn a_target_outside_the_group_or_without_area_is_refused() {
    let doc = document(|e| e);
    let outside = zoom_to(
        &doc,
        ElementId::new("rect", 3),
        40.0,
        Fit::Contain,
        step(0, 600),
    );
    assert_eq!(
        outside.unwrap_err().to_string(),
        "zoom_to: rect3 is not inside group1"
    );
    let empty = zoom_to(
        &doc,
        ElementId::new("group", 2),
        40.0,
        Fit::Contain,
        step(0, 600),
    );
    assert_eq!(
        empty.unwrap_err().to_string(),
        "zoom_to: group2 has no area"
    );
}

#[test]
fn zoom_out_returns_to_one_and_the_centre() {
    let mut doc = document(|e| e);
    let ops = zoom_to(
        &doc,
        ElementId::new("rect", 1),
        40.0,
        Fit::Contain,
        step(0, 600),
    )
    .unwrap();
    apply(&mut doc, ops);
    let resolved = resolve(&doc, 1000.0);
    let ops = zoom_out_keys(
        scene(&doc),
        &resolved,
        &CameraOwner::Group(group_id()),
        step(1000, 600),
    )
    .unwrap();
    apply(&mut doc, ops);
    let (z, f) = camera(&doc, 1600.0);
    assert!(
        close(z, 1.0) && close(f.0, 200.0) && close(f.1, 100.0),
        "{z} {f:?}"
    );
    assert_eq!(keys(&doc, Property::Zoom).len(), 4);
}

#[test]
fn the_target_heads_straight_for_the_centre_of_the_box() {
    let mut doc = document(|e| e);
    let ops = zoom_to(
        &doc,
        ElementId::new("rect", 2),
        40.0,
        Fit::Contain,
        step(0, 1000),
    )
    .unwrap();
    apply(&mut doc, ops);
    let centre = |t| {
        let (x, y, w, h) = drawn(&doc, ElementId::new("rect", 2), t);
        (x + w / 2.0, y + h / 2.0)
    };
    let (start, end) = (centre(0.0), centre(1000.0));
    assert!(close(end.0, 300.0) && close(end.1, 200.0), "{end:?}");
    for t in [250.0, 500.0, 750.0] {
        let (x, y) = centre(t);
        // On the straight line from where it starts to the box centre.
        let cross = (end.0 - start.0) * (y - start.1) - (end.1 - start.1) * (x - start.0);
        assert!(
            cross.abs() < 0.5,
            "at {t}: ({x}, {y}) is off the line, {cross}"
        );
    }
}

#[test]
fn zoom_to_on_the_slide_keys_the_slide_camera_in_one_op() {
    let mut doc = document(|e| e);
    let resolved = resolve(&doc, 0.0);
    let ops = zoom_to_keys(
        scene(&doc),
        &resolved,
        &CameraOwner::Slide,
        &target(ElementId::new("rect", 3)),
        40.0,
        Fit::Contain,
        step(0, 600),
    )
    .unwrap();
    assert!(matches!(ops.as_slice(), [Op::SetSceneCamera { .. }]));
    apply(&mut doc, ops);
    let camera = scene(&doc).camera();
    assert_eq!(camera.tracks.len(), 2);
    // The slide less 40 pixels a side is 1840×1000, so the 50×50 rect is fitted at 20×.
    let resolved = resolve(&doc, 600.0);
    let played = resolved.played_slide_camera.unwrap();
    assert!(
        close(played.zoom, 20.0) && close(played.focus.0, 825.0),
        "{played:?}"
    );
    let ops = zoom_out_keys(scene(&doc), &resolved, &CameraOwner::Slide, step(1000, 0)).unwrap();
    apply(&mut doc, ops);
    let played = resolve(&doc, 1000.0).played_slide_camera.unwrap();
    assert!(
        close(played.zoom, 1.0) && close(played.focus.0, 960.0),
        "{played:?}"
    );
}
