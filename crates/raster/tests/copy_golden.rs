//! A copied group looks the same wherever it is pasted (feature 016, SC-002): 20 elements with
//! relations and keyframes, copied into another scene, are pixel-identical at every cue.

#[path = "support/golden.rs"]
#[allow(dead_code)]
mod golden;

use ff2_core::copy::{CopyOptions, instantiate, snapshot};
use ff2_core::path_end::{Head, PathEnd, straight_body};
use ff2_core::{
    Anchor, Color, Coord, Direction, Ease, Element, ElementId, ElementKind, Group, IdAllocator,
    Key, Lifetime, Op, Part, Path, Placement, Property, Ratio, Rect, Reference, Relative, Scene,
    SceneId, Segment, SegmentId, Settings, Stroke, Text, Value, evaluate,
};
use ff2_raster::render;
use golden::{assert_golden, test_context};

/// Small enough for texts to sit side by side in the group.
fn text_style() -> ff2_core::TextStyle {
    ff2_core::TextStyle {
        size: Coord::from_pixels(22),
        ..golden::text_style()
    }
}

fn c(v: i32) -> Coord {
    Coord::from_pixels(v)
}

fn id(prefix: &str, n: u64) -> ElementId {
    ElementId::new(prefix, n)
}

fn number(at: u32, segment: u64, value: f64) -> Key {
    Key {
        seg: SegmentId::new(segment),
        at,
        v: Value::Number(Ratio::from_f64(value).unwrap()),
        ease: Ease::EaseInOut,
    }
}

fn relation(own: Anchor, target: &ElementId, anchor: Anchor, part: Option<Part>) -> Relative {
    Relative {
        own_anchor: own,
        reference: Reference::Element {
            id: target.clone(),
            part,
        },
        anchor,
        dx: c(12),
        dy: c(0),
        held: None,
    }
}

/// A free group of 20 elements: boxes with keyframed opacity, texts with a tag, a text placed
/// by a relation, an arrow pinned to a text's tag and to a box, and a column of texts. Some are
/// born in the second segment.
fn group() -> Element {
    let mut children = Vec::new();
    for n in 1..=6u64 {
        let rect = Element::new(
            id("rect", n),
            Placement::at(c(40 + 110 * (n as i32 - 1)), c(40)),
            ElementKind::Rect(Rect::new(
                (c(90), c(60)),
                Color::from_rgba8(40 * n as u8, 138, 224, 255),
                None,
                c(8),
            )),
        )
        .with_track(
            Property::Opacity,
            vec![number(0, 1, 0.3), number(500, 1, 1.0), number(0, 2, 0.6)],
        );
        children.push(rect);
    }
    for n in 1..=6u64 {
        let text = Element::new(
            id("text", n),
            Placement::at(c(40 + 110 * (n as i32 - 1)), c(140)),
            ElementKind::Text(Text::new(format!("Item «t:{n}»"), text_style())),
        );
        let text = if n > 4 {
            text.with_lifetime(Lifetime {
                from: Some(SegmentId::new(2)),
                to: None,
            })
        } else {
            text
        };
        children.push(text);
    }
    // Four texts placed by a relation to the box above them.
    for n in 7..=10u64 {
        children.push(Element::new(
            id("text", n),
            Placement::Relative(relation(
                Anchor::TopLeft,
                &id("rect", n - 6),
                Anchor::BottomLeft,
                None,
            )),
            ElementKind::Text(Text::new(format!("Note {n}"), text_style())),
        ));
    }
    // Two arrows pinned between a text's tag and a box.
    for n in 1..=2u64 {
        let stroke = Stroke {
            color: Color::from_rgba8(231, 229, 254, 255).into(),
            width: c(3),
        };
        let end = PathEnd {
            placement: Placement::Relative(relation(
                Anchor::End,
                &id("rect", n + 2),
                Anchor::Bottom,
                None,
            )),
            gap: c(8),
        };
        children.push(Element::new(
            id("path", n),
            Placement::Relative(relation(
                Anchor::Start,
                &id("text", n),
                Anchor::Bottom,
                Some(Part::Tag("t".to_string())),
            )),
            ElementKind::Path(Path::arrow(
                end,
                straight_body(),
                stroke,
                Head::none(),
                Head::triangle(),
            )),
        ));
    }
    // A column of two texts.
    let half = Ratio::from_ten_thousandths(5_000);
    children.push(
        Element::new(
            id("column", 1),
            Placement::at(c(700), c(300)),
            ElementKind::Group(Group::run(Direction::Column, half, c(10), true)),
        )
        .with_children(vec![
            Element::new(
                id("text", 11),
                Placement::Auto { align: None },
                ElementKind::Text(Text::new("First", text_style())),
            ),
            Element::new(
                id("text", 12),
                Placement::Auto { align: None },
                ElementKind::Text(Text::new("Second", text_style())),
            ),
        ]),
    );
    assert!(
        count(&children) >= 20,
        "the group holds at least 20 elements"
    );
    Element::new(
        id("group", 1),
        Placement::at(c(100), c(200)),
        ElementKind::Group(Group::default()),
    )
    .with_children(children)
}

fn count(elements: &[Element]) -> usize {
    elements.iter().map(|e| 1 + count(e.children())).sum()
}

fn scene(name: &str, elements: Vec<Element>) -> Scene {
    Scene::new(SceneId::parse(name).unwrap(), name.to_string(), elements).with_segments(vec![
        Segment::new(SegmentId::new(1), Some("one".to_string())),
        Segment::new(SegmentId::new(2), None),
    ])
}

#[test]
fn a_group_copied_to_another_scene_looks_the_same_at_every_cue() {
    let context = test_context();
    let settings = Settings::default();
    let source = scene("a", vec![group()]);
    let resolved = evaluate(&source, &settings, 0, 0.0, &context);
    let clip = snapshot(&source, &[id("group", 1)], &resolved).unwrap();

    let target = scene("b", Vec::new());
    let mut allocator = IdAllocator::default();
    let mut next = |prefix: &str| {
        let fresh = allocator.peek(&target, prefix);
        allocator.remember(target.id(), &fresh);
        Ok(fresh)
    };
    let made = instantiate(
        &clip,
        &target,
        &mut next,
        &CopyOptions::new(target.id().clone()),
    )
    .unwrap();
    assert!(made.report.is_empty(), "{}", made.report);

    let mut document =
        ff2_core::Document::new(settings.clone(), vec![source.clone(), target]).unwrap();
    document
        .apply(Op::InsertElement {
            scene: SceneId::parse("b").unwrap(),
            parent: None,
            index: 0,
            element: made.roots[0].clone(),
        })
        .unwrap();
    let copy = document
        .scene(&SceneId::parse("b").unwrap())
        .unwrap()
        .clone();

    // The cues: the start and the end of each segment, and a moment between.
    for (segment, ms) in [(0, 0.0), (0, 250.0), (0, 500.0), (1, 0.0), (1, 400.0)] {
        let render_at = |scene: &Scene| {
            let resolved = evaluate(scene, &settings, segment, ms, &context);
            render(&context, &resolved, &settings, 960, None)
        };
        let original = render_at(&source);
        let pasted = render_at(&copy);
        assert!(
            original.data() == pasted.data(),
            "the copy differs from the original at segment {segment}, {ms} ms"
        );
    }

    // And the copy still looks as it did when this test was written.
    let resolved = evaluate(&copy, &settings, 1, 400.0, &context);
    assert_golden(
        "copied_group_second_segment",
        &render(&context, &resolved, &settings, 960, None),
    );
}
