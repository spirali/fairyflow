//! Baked output of animated components (feature 023, R-07, R-08, R-11): slots, runs,
//! materialization, and editor/player parity.

use fairyflow_core::bake::TimePoint;
use fairyflow_core::component::bake::{
    BakeSegment, RunBody, SegmentSamples, build_bake, build_segment, same_structure, slots,
    with_slots,
};
use fairyflow_core::component::{Output, materialize, materialize_scene};
use fairyflow_core::eval::evaluate;
use fairyflow_core::{
    Color, ColorRef, Component, Coord, Element, ElementId, ElementKind, Expr, Placement, PropKey,
    Rect, Scene, SceneId, Segment, SegmentId, Settings, Text, TextStyle,
};

mod support;
use support::px;

fn cell(n: u64, name: &str, y: f64, h: f64, color: Color) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::at(px(0), Coord::from_f64(y).unwrap()),
        ElementKind::Rect(Rect::new(
            (px(100), Coord::from_f64(h).unwrap()),
            color,
            None,
            Coord::ZERO,
        )),
    )
    .with_name(name)
}

const BLUE: Color = Color::from_rgba8(0, 0, 255, 255);

/// `bars` with `n` bars of height `h` each, as a generator would make them.
fn bars(n: usize, h: f64) -> Output {
    Output {
        children: (0..n)
            .map(|i| cell(i as u64 + 1, &format!("bar{i}"), i as f64 * 50.0, h, BLUE))
            .collect(),
        ports: Vec::new(),
        values: Vec::new(),
    }
}

fn frames(n: u32) -> Vec<TimePoint> {
    (0..n).map(TimePoint::Frame).collect()
}

fn segment(points: &[TimePoint], outputs: &[Output]) -> BakeSegment {
    let refs: Vec<&Output> = outputs.iter().collect();
    build_segment(&SegmentSamples {
        points,
        outputs: &refs,
    })
}

#[test]
fn the_slot_visitor_gives_the_same_order_for_equal_outputs() {
    let a = bars(3, 40.0);
    assert_eq!(slots(&a), slots(&a.clone()));
    // Two bars of rect slots: x, y, transform (4 + pivot 2), w, h, fill (4), corner radius.
    assert_eq!(slots(&bars(2, 40.0)).len(), 2 * slots(&bars(1, 40.0)).len());
}

#[test]
fn structure_is_names_kinds_order_text_and_palette_colors() {
    let a = bars(2, 40.0);
    // Only numbers differ: same structure.
    assert!(same_structure(&a, &bars(2, 70.0)));
    let mut colored = a.clone();
    colored.children[0] = cell(1, "bar0", 0.0, 40.0, Color::from_rgba8(255, 0, 0, 255));
    assert!(same_structure(&a, &colored));
    // Another count, another name, another order: not.
    assert!(!same_structure(&a, &bars(3, 40.0)));
    let mut renamed = a.clone();
    renamed.children[1] = renamed.children[1].clone().with_name("other");
    assert!(!same_structure(&a, &renamed));
    let mut swapped = a.clone();
    swapped.children.swap(0, 1);
    assert!(!same_structure(&a, &swapped));
    // A palette color, and text content, are structure.
    let mut named = a.clone();
    named.children[0] = Element::new(
        ElementId::new("rect", 1),
        Placement::at(px(0), px(0)),
        ElementKind::Rect(Rect::new(
            (px(100), px(40)),
            ColorRef::Named("accent".into()),
            None,
            Coord::ZERO,
        )),
    )
    .with_name("bar0");
    assert!(!same_structure(&a, &named));
    let text = |s: &str| Output {
        children: vec![
            Element::new(
                ElementId::new("text", 1),
                Placement::at(px(0), px(0)),
                ElementKind::Text(Text::new(s, TextStyle::default())),
            )
            .with_name("label"),
        ],
        ports: Vec::new(),
        values: Vec::new(),
    };
    assert!(!same_structure(&text("a"), &text("b")));
}

#[test]
fn with_slots_rebuilds_an_output_of_the_same_structure() {
    let (a, b) = (bars(3, 40.0), bars(3, 75.5));
    let all: Vec<u32> = (0..slots(&a).len() as u32).collect();
    assert_eq!(with_slots(&a, &all, &slots(&b)), b);
}

#[test]
fn a_constant_input_is_one_held_run() {
    let points = frames(60);
    let outputs = vec![bars(2, 40.0); 60];
    let built = segment(&points, &outputs);
    assert_eq!(built.runs.len(), 1);
    assert!(matches!(built.runs[0].body, RunBody::Held { .. }));
}

#[test]
fn a_smooth_input_is_one_blended_run_storing_only_the_varying_slots() {
    let points = frames(31);
    let outputs: Vec<Output> = (0..31).map(|k| bars(2, 40.0 + k as f64)).collect();
    let built = segment(&points, &outputs);
    assert_eq!(built.runs.len(), 1);
    let RunBody::Blended(blend) = &built.runs[0].body else {
        panic!("{:?}", built.runs[0].body);
    };
    // Only the two heights vary.
    assert_eq!(blend.slots.len(), 2);
    assert_eq!(blend.frames.len(), 31);
    assert_eq!(blend.frames[30], vec![7000, 7000]);
}

#[test]
fn a_step_and_a_structure_switch_start_runs() {
    // A step key at 500 ms: the switch starts exactly there.
    let mut points = frames(15);
    points.push(TimePoint::Ms(500));
    points.extend((16..30).map(TimePoint::Frame));
    let outputs: Vec<Output> = (0..30)
        .map(|i| bars(if i < 15 { 3 } else { 5 }, 40.0))
        .collect();
    let built = segment(&points, &outputs);
    assert_eq!(built.runs.len(), 2);
    assert_eq!(built.runs[1].start, TimePoint::Ms(500));
    // Without the step, a structure switch on frame 10 starts a run there.
    let outputs: Vec<Output> = (0..20)
        .map(|i| bars(if i < 10 { 3 } else { 5 }, 40.0))
        .collect();
    let built = segment(&frames(20), &outputs);
    assert_eq!(built.runs.len(), 2);
    assert_eq!(built.runs[1].start, TimePoint::Frame(10));
}

#[test]
fn equal_consecutive_outputs_never_make_two_runs() {
    let outputs: Vec<Output> = (0..20)
        .map(|k| {
            bars(
                2,
                if k < 5 {
                    40.0
                } else if k < 15 {
                    40.0 + (k - 5) as f64
                } else {
                    50.0
                },
            )
        })
        .collect();
    let built = segment(&frames(20), &outputs);
    for pair in built.runs.windows(2) {
        if let (RunBody::Held { output: a }, RunBody::Held { output: b }) =
            (&pair[0].body, &pair[1].body)
        {
            assert_ne!(a, b);
        }
    }
    // Held 40, a blend to 50, held 50.
    assert_eq!(built.runs.len(), 3);
}

fn animated_scene(outputs: &[Output]) -> Scene {
    let points = frames(outputs.len() as u32);
    let refs: Vec<&Output> = outputs.iter().collect();
    let bake = build_bake(&[SegmentSamples {
        points: &points,
        outputs: &refs,
    }]);
    let mut component = Component::new("bars", px(300), px(300));
    component.bake = Some(bake);
    let element = Element::new(
        ElementId::new("component", 1),
        Placement::at(px(10), px(20)),
        ElementKind::Component(component),
    )
    .with_name("b")
    .with_children(outputs[0].children.clone());
    Scene::new(SceneId::parse("s").unwrap(), "s".to_string(), vec![element]).with_segments(vec![
        Segment::new(SegmentId::new(1), None).with_min_ms(Some(2000)),
    ])
}

#[test]
fn materializing_at_grid_frames_gives_the_stored_output_and_blends_between() {
    let outputs: Vec<Output> = (0..61).map(|k| bars(2, 40.0 + k as f64)).collect();
    let scene = animated_scene(&outputs);
    let b = &scene.elements()[0];
    for (k, output) in outputs.iter().enumerate() {
        let t = k as f64 * 1000.0 / 30.0;
        assert_eq!(
            materialize(b, 0, t).as_ref(),
            output.children.as_slice(),
            "frame {k}"
        );
    }
    // Halfway between frames 3 and 4: the linear blend, to the hundredth.
    let t = 3.5 * 1000.0 / 30.0;
    let ElementKind::Rect(r) = materialize(b, 0, t)[0].kind().clone() else {
        panic!()
    };
    assert_eq!(r.h(), Coord::from_f64(43.5).unwrap());
}

#[test]
fn across_a_structure_switch_the_earlier_output_holds_until_the_switch() {
    let outputs: Vec<Output> = (0..20)
        .map(|i| bars(if i < 10 { 3 } else { 5 }, 40.0))
        .collect();
    let scene = animated_scene(&outputs);
    let b = &scene.elements()[0];
    let just_before = 10.0 * 1000.0 / 30.0 - 1.0;
    assert_eq!(materialize(b, 0, just_before).len(), 3);
    assert_eq!(materialize(b, 0, 10.0 * 1000.0 / 30.0).len(), 5);
}

#[test]
fn the_player_path_equals_the_generator_output_at_every_grid_frame() {
    // SC-006: what the editor and the player draw from the bake is what the generator made.
    let outputs: Vec<Output> = (0..61)
        .map(|k| bars(if k < 30 { 3 } else { 4 }, 40.0 + (k % 30) as f64))
        .collect();
    let scene = animated_scene(&outputs);
    let settings = Settings::default();
    for (k, output) in outputs.iter().enumerate() {
        let t = k as f64 * 1000.0 / 30.0;
        let baked = evaluate(&scene, &settings, 0, t, &fairyflow_core::eval::NullMeasurer);
        let mut direct = scene.clone();
        let mut element = direct.elements()[0].clone();
        let ElementKind::Component(mut component) = element.kind().clone() else {
            panic!()
        };
        component.bake = None;
        element = Element::new(
            *element.id(),
            element.placement().clone(),
            ElementKind::Component(component),
        )
        .with_name("b")
        .with_children(output.children.clone());
        direct = Scene::new(direct.id().clone(), "s".into(), vec![element])
            .with_segments(scene.segments().to_vec());
        let expected = evaluate(
            &direct,
            &settings,
            0,
            t,
            &fairyflow_core::eval::NullMeasurer,
        );
        assert_eq!(baked.elements, expected.elements, "frame {k}");
    }
}

#[test]
fn a_reference_to_a_part_missing_at_some_frames_hides_its_owner_there() {
    // `n` steps from 3 to 5 at frame 10; an arrow-like rect follows `b.bar4`.
    let outputs: Vec<Output> = (0..20)
        .map(|i| bars(if i < 10 { 3 } else { 5 }, 40.0))
        .collect();
    let mut scene = animated_scene(&outputs);
    let follower = Element::new(
        ElementId::new("rect", 99),
        Placement::at(px(0), px(0)),
        ElementKind::Rect(Rect::new((px(10), px(10)), BLUE, None, Coord::ZERO)),
    )
    .with_name("follower")
    .with_expr(PropKey::X, Expr::parse("b.bar4.right", PropKey::X).unwrap());
    let mut elements = scene.elements().to_vec();
    elements.push(follower);
    scene = Scene::new(scene.id().clone(), "s".into(), elements)
        .with_segments(scene.segments().to_vec());
    let settings = Settings::default();
    let at = |k: f64| {
        evaluate(
            &scene,
            &settings,
            0,
            k * 1000.0 / 30.0,
            &fairyflow_core::eval::NullMeasurer,
        )
    };
    let before = at(5.0);
    let id = ElementId::new("rect", 99);
    assert!(!before.get(&id).unwrap().alive);
    assert!(before.diagnostics.is_empty(), "{:?}", before.diagnostics);
    let after = at(12.0);
    assert!(after.get(&id).unwrap().alive);
    assert!(after.diagnostics.is_empty(), "{:?}", after.diagnostics);
    // The whole scene, materialized, has the five bars after the step.
    assert_eq!(
        materialize_scene(&scene, 0, 12.0 * 1000.0 / 30.0).elements()[0]
            .children()
            .len(),
        5
    );
}

// ----- Output values (feature 035) -----

fn with_theta(mut output: Output, theta: f64) -> Output {
    output.values = vec![fairyflow_core::OutputValue::new(
        "theta",
        fairyflow_core::Value::Number(fairyflow_core::Ratio::from_f64(theta).unwrap()),
    )];
    output
}

fn with_label(mut output: Output, label: &str) -> Output {
    output.values = vec![fairyflow_core::OutputValue::new(
        "label",
        fairyflow_core::Value::Str(label.to_string()),
    )];
    output
}

#[test]
fn a_changing_number_output_is_a_slot_and_blends() {
    let outputs: Vec<Output> = [0.0, 30.0, 60.0]
        .iter()
        .map(|t| with_theta(bars(2, 40.0), *t))
        .collect();
    assert!(same_structure(&outputs[0], &outputs[2]));
    let run = segment(&frames(3), &outputs);
    assert_eq!(run.runs.len(), 1);
    let RunBody::Blended(blend) = &run.runs[0].body else {
        panic!("a number output blends");
    };
    assert_eq!(blend.slots.len(), 1);
    // Between frame 0 and frame 1 the value is between the two.
    let middle = run.output_at(1000.0 / 30.0 / 2.0).unwrap().into_owned();
    let theta = middle.values[0].value.as_number().unwrap();
    assert!((theta - 15.0).abs() < 0.01, "{theta}");
}

#[test]
fn a_changing_text_output_starts_a_new_held_run() {
    let outputs = [
        with_label(bars(2, 40.0), "a"),
        with_label(bars(2, 40.0), "a"),
        with_label(bars(2, 40.0), "b"),
    ];
    assert!(!same_structure(&outputs[0], &outputs[2]));
    let run = segment(&frames(3), &outputs);
    assert_eq!(run.runs.len(), 2);
    assert_eq!(
        run.output_at(2000.0 / 30.0).unwrap().values[0].value,
        outputs[2].values[0].value
    );
}

/// Feature 035: across segment boundaries, the stored bake and the generator's own outputs
/// give the same elements at the grid frames around each cue, outputs and readers included.
#[test]
fn the_player_path_equals_the_generator_output_around_each_cue() {
    use fairyflow_core::{OutputValue, Ratio, Value};
    let theta = |n: f64| {
        vec![OutputValue::new(
            "theta",
            Value::Number(Ratio::from_f64(n).unwrap()),
        )]
    };
    let ends = [90.0, 270.0];
    let outputs: Vec<Output> = ends
        .iter()
        .map(|t| Output {
            values: theta(*t),
            ..bars(2, *t / 10.0)
        })
        .collect();
    let points = frames(3);
    let per_segment: Vec<Vec<&Output>> = outputs.iter().map(|o| vec![o, o, o]).collect();
    let samples: Vec<SegmentSamples<'_>> = per_segment
        .iter()
        .map(|o| SegmentSamples {
            points: &points,
            outputs: o,
        })
        .collect();
    let reader = Element::new(
        ElementId::new("rect", 9),
        Placement::at(px(0), px(0)),
        ElementKind::Rect(Rect::new(
            (px(10), px(10)),
            Color::from_rgba8(1, 2, 3, 255),
            None,
            Coord::ZERO,
        )),
    )
    .with_name("reader")
    .with_expr(
        PropKey::X,
        Expr::parse("b.outputs.previous.theta", PropKey::X)
            .unwrap()
            .with_fallback(fairyflow_core::Value::Number(
                Ratio::from_f64(-1.0).unwrap(),
            )),
    );
    let segments = vec![
        Segment::new(SegmentId::new(1), Some("cue".into())).with_min_ms(Some(500)),
        Segment::new(SegmentId::new(2), None).with_min_ms(Some(500)),
    ];
    let build = |bake: Option<_>, which: usize| {
        let mut component = Component::new("bars", px(300), px(300));
        component.bake = bake;
        component.outputs = theta(ends[which]);
        let element = Element::new(
            ElementId::new("component", 1),
            Placement::at(px(10), px(20)),
            ElementKind::Component(component),
        )
        .with_name("b")
        .with_children(outputs[which].children.clone());
        Scene::new(
            SceneId::parse("s").unwrap(),
            "s".to_string(),
            vec![element, reader.clone()],
        )
        .with_segments(segments.clone())
    };
    let baked = build(Some(build_bake(&samples)), 0);
    let settings = Settings::default();
    for segment in 0..2 {
        for t in [0.0, 1000.0 / 30.0, 2000.0 / 30.0, 400.0] {
            let seen = evaluate(
                &baked,
                &settings,
                segment,
                t,
                &fairyflow_core::eval::NullMeasurer,
            );
            // The generator's own output for this segment, with no bake, and the earlier
            // segment's end where the reader looks for it.
            let mut direct = build(None, segment);
            if segment == 1 {
                let mut elements = direct.elements().to_vec();
                elements[1] = elements[1].clone().with_expr(
                    PropKey::X,
                    Expr::parse("90", PropKey::X).unwrap().with_fallback(
                        fairyflow_core::Value::Number(Ratio::from_f64(90.0).unwrap()),
                    ),
                );
                direct = Scene::new(direct.id().clone(), "s".into(), elements)
                    .with_segments(segments.clone());
            }
            let expected = evaluate(
                &direct,
                &settings,
                segment,
                t,
                &fairyflow_core::eval::NullMeasurer,
            );
            assert_eq!(
                seen.elements, expected.elements,
                "segment {segment}, {t} ms"
            );
        }
    }
    // The reader: nothing before the first segment, the first segment's end in the second.
    let x = |segment: usize| {
        evaluate(
            &baked,
            &settings,
            segment,
            0.0,
            &fairyflow_core::eval::NullMeasurer,
        )
        .get(&ElementId::new("rect", 9))
        .unwrap()
        .local
        .x
    };
    assert!((x(1) - 90.0).abs() < 0.01, "{}", x(1));
}
