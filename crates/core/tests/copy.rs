//! The copy engine (feature 016): snapshots, instances, relations, names, segments and drawings.

use ff2_core::copy::{
    Clip, CopyOptions, CopyReport, DrawingsChoice, RelationSlot, ResolvedPositions, instantiate,
    rewrite_drawing_paths, snapshot,
};
use ff2_core::path_end::{Head, PathEnd, straight_body};
use ff2_core::{
    Anchor, Color, Coord, Direction, Document, Ease, Element, ElementId, ElementKind, Group,
    IdAllocator, Image, Key, Lifetime, Op, OpError, Part, Path, Placement, Property, Ratio, Rect,
    Reference, Relative, Scene, SceneId, Segment, SegmentId, Settings, Stroke, Text, TextStyle,
    Value,
};
use proptest::prelude::*;
use std::collections::HashMap;

fn c(v: f64) -> Coord {
    Coord::from_f64(v).unwrap()
}

fn id(text: &str) -> ElementId {
    ElementId::parse(text).unwrap()
}

fn scene_id(text: &str) -> SceneId {
    SceneId::parse(text).unwrap()
}

fn rect(n: u64, x: f64, y: f64) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::at(c(x), c(y)),
        ElementKind::Rect(Rect::new(
            (c(100.0), c(50.0)),
            Color::from_rgba8(10, 20, 30, 255),
            None,
            Coord::ZERO,
        )),
    )
}

fn text(n: u64, placement: Placement) -> Element {
    Element::new(
        ElementId::new("text", n),
        placement,
        ElementKind::Text(Text::new("hello", TextStyle::builtin_text())),
    )
}

fn group(n: u64, children: Vec<Element>) -> Element {
    Element::new(
        ElementId::new("group", n),
        Placement::at(c(0.0), c(0.0)),
        ElementKind::Group(Group::default()),
    )
    .with_children(children)
}

fn run(n: u64, direction: Direction, children: Vec<Element>) -> Element {
    let half = Ratio::from_ten_thousandths(5_000);
    Element::new(
        ElementId::new(
            match direction {
                Direction::Row => "row",
                Direction::Column => "column",
            },
            n,
        ),
        Placement::at(c(0.0), c(0.0)),
        ElementKind::Group(Group::run(direction, half, Coord::ZERO, true)),
    )
    .with_children(children)
}

fn auto() -> Placement {
    Placement::Auto { align: None }
}

fn relation(own: Anchor, target: &str, anchor: Anchor, part: Option<Part>) -> Relative {
    Relative {
        own_anchor: own,
        reference: Reference::Element {
            id: id(target),
            part,
        },
        anchor,
        dx: c(4.0),
        dy: c(6.0),
        held: None,
    }
}

fn below(target: &str) -> Placement {
    Placement::Relative(relation(Anchor::TopLeft, target, Anchor::BottomLeft, None))
}

fn arrow(n: u64, end_target: &str, part: Option<Part>) -> Element {
    let stroke = Stroke {
        color: Color::from_rgba8(255, 255, 255, 255).into(),
        width: c(2.0),
    };
    let end = PathEnd {
        placement: Placement::Relative(relation(Anchor::End, end_target, Anchor::Center, part)),
        gap: c(8.0),
    };
    Element::new(
        ElementId::new("path", n),
        Placement::at(c(5.0), c(5.0)),
        ElementKind::Path(Path::arrow(
            end,
            straight_body(),
            stroke,
            Head::none(),
            Head::triangle(),
        )),
    )
}

fn drawing(n: u64, path: &str) -> Element {
    Element::new(
        ElementId::new("img", n),
        Placement::at(c(0.0), c(0.0)),
        ElementKind::Image(Image::new(path, None, None)),
    )
}

fn segments(count: u64) -> Vec<Segment> {
    (1..=count)
        .map(|n| Segment::new(SegmentId::new(n), (n < count).then(|| format!("cue{n}"))))
        .collect()
}

fn scene(name: &str, count: u64, elements: Vec<Element>) -> Scene {
    Scene::new(scene_id(name), name.to_string(), elements).with_segments(segments(count))
}

/// Resolves everything to fixed values the tests can check.
#[derive(Default)]
struct Stub {
    placement: HashMap<String, (f64, f64)>,
    end: HashMap<String, (f64, f64)>,
    origin: HashMap<String, (f64, f64)>,
}

impl ResolvedPositions for Stub {
    fn placement_point(&self, id: &ElementId) -> Option<(f64, f64)> {
        self.placement.get(id.as_str()).copied()
    }
    fn end_point(&self, id: &ElementId) -> Option<(f64, f64)> {
        self.end.get(id.as_str()).copied()
    }
    fn parent_origin(&self, id: &ElementId) -> (f64, f64) {
        self.origin.get(id.as_str()).copied().unwrap_or((0.0, 0.0))
    }
}

/// Instantiates with a fresh allocator over `target`.
fn copy_into(
    clip: &Clip,
    target: &Scene,
    options: &CopyOptions,
) -> Result<ff2_core::copy::Instantiated, OpError> {
    let mut allocator = IdAllocator::default();
    let mut next = |prefix: &str| {
        let fresh = allocator.peek(target, prefix);
        allocator.remember(target.id(), &fresh);
        Ok(fresh)
    };
    instantiate(clip, target, &mut next, options)
}

fn options(target: &str) -> CopyOptions {
    CopyOptions::new(scene_id(target))
}

fn snap(scene: &Scene, roots: &[&str]) -> Clip {
    let roots: Vec<ElementId> = roots.iter().map(|r| id(r)).collect();
    snapshot(scene, &roots, &Stub::default()).unwrap()
}

#[test]
fn every_copied_element_gets_a_fresh_id_with_its_prefix() {
    let a = scene(
        "a",
        1,
        vec![group(
            1,
            vec![rect(1, 0.0, 0.0), text(1, Placement::at(c(1.0), c(1.0)))],
        )],
    );
    let clip = snap(&a, &["group1"]);
    let made = copy_into(&clip, &a, &options("a")).unwrap();
    let root = &made.roots[0];
    assert_eq!(root.id().as_str(), "group2");
    assert_eq!(root.children()[0].id().as_str(), "rect2");
    assert_eq!(root.children()[1].id().as_str(), "text2");
    assert_eq!(made.id_map.len(), 3);
    assert_eq!(made.id_map[&id("rect1")], id("rect2"));
    assert!(made.report.is_empty());
}

#[test]
fn relations_inside_the_clip_point_at_the_copies() {
    let a = scene(
        "a",
        1,
        vec![
            rect(1, 0.0, 0.0),
            arrow(1, "rect1", Some(Part::Tag("t".to_string()))),
            text(1, below("rect1")),
        ],
    );
    let clip = snap(&a, &["rect1", "path1", "text1"]);
    let made = copy_into(&clip, &a, &options("a")).unwrap();
    let copies: Vec<&Element> = made.roots.iter().collect();
    assert_eq!(copies.len(), 3);
    let rect_copy = copies[0].id().clone();
    let ElementKind::Path(path) = copies[1].kind() else {
        panic!("a path");
    };
    let Placement::Relative(end) = &path.end().unwrap().placement else {
        panic!("an attached end");
    };
    assert_eq!(
        end.reference,
        Reference::Element {
            id: rect_copy.clone(),
            part: Some(Part::Tag("t".to_string())),
        }
    );
    let Placement::Relative(placed) = copies[2].placement() else {
        panic!("a relation");
    };
    assert_eq!(placed.reference.element_id(), Some(&rect_copy));
    assert_eq!(made.report.relations_fixed, 0);
}

#[test]
fn a_relation_outside_the_clip_is_kept_in_the_same_scene() {
    let a = scene("a", 1, vec![rect(1, 0.0, 0.0), text(1, below("rect1"))]);
    let clip = snap(&a, &["text1"]);
    let made = copy_into(&clip, &a, &options("a")).unwrap();
    let Placement::Relative(placed) = made.roots[0].placement() else {
        panic!("a relation");
    };
    assert_eq!(placed.reference.element_id(), Some(&id("rect1")));
    assert_eq!(made.report.relations_fixed, 0);
}

#[test]
fn a_relation_outside_the_clip_is_fixed_in_another_scene() {
    let a = scene("a", 1, vec![rect(1, 0.0, 0.0), text(1, below("rect1"))]);
    let b = scene("b", 1, vec![rect(1, 300.0, 300.0)]);
    let mut stub = Stub::default();
    stub.placement.insert("text1".to_string(), (12.0, 34.0));
    let clip = snapshot(&a, &[id("text1")], &stub).unwrap();
    let made = copy_into(&clip, &b, &options("b")).unwrap();
    assert_eq!(*made.roots[0].placement(), Placement::at(c(12.0), c(34.0)));
    assert_eq!(made.report.relations_fixed, 1);
}

#[test]
fn a_relation_to_a_deleted_target_is_fixed_in_place() {
    let a = scene("a", 1, vec![rect(1, 0.0, 0.0), text(1, below("rect1"))]);
    let mut stub = Stub::default();
    stub.placement.insert("text1".to_string(), (7.0, 8.0));
    let clip = snapshot(&a, &[id("text1")], &stub).unwrap();
    // The scene after rect1 was deleted: same scene, target gone.
    let after = scene("a", 1, vec![rect(2, 0.0, 0.0)]);
    let made = copy_into(&clip, &after, &options("a")).unwrap();
    assert_eq!(*made.roots[0].placement(), Placement::at(c(7.0), c(8.0)));
    assert_eq!(made.report.relations_fixed, 1);
}

#[test]
fn a_pinned_end_outside_the_clip_becomes_a_fixed_point() {
    let a = scene("a", 1, vec![rect(1, 0.0, 0.0), arrow(1, "rect1", None)]);
    let b = scene("b", 1, vec![]);
    let mut stub = Stub::default();
    stub.end.insert("path1".to_string(), (90.0, 80.0));
    let clip = snapshot(&a, &[id("path1")], &stub).unwrap();
    let made = copy_into(&clip, &b, &options("b")).unwrap();
    let ElementKind::Path(path) = made.roots[0].kind() else {
        panic!("a path");
    };
    assert_eq!(
        path.end().unwrap().placement,
        Placement::at(c(90.0), c(80.0))
    );
    assert_eq!(made.report.relations_fixed, 1);
    assert_eq!(clip.roots[0].fixed[0].slot, RelationSlot::PathEnd);
}

#[test]
fn an_automatic_child_becomes_absolute_at_the_top_level() {
    let a = scene(
        "a",
        1,
        vec![run(1, Direction::Column, vec![text(1, auto())])],
    );
    let mut stub = Stub::default();
    stub.placement.insert("text1".to_string(), (10.0, 20.0));
    stub.origin.insert("text1".to_string(), (100.0, 100.0));
    let clip = snapshot(&a, &[id("text1")], &stub).unwrap();
    let made = copy_into(&clip, &a, &options("a")).unwrap();
    assert_eq!(
        *made.roots[0].placement(),
        Placement::at(c(110.0), c(120.0))
    );
}

#[test]
fn a_duplicate_in_a_column_stays_automatic() {
    let a = scene(
        "a",
        1,
        vec![run(1, Direction::Column, vec![text(1, auto())])],
    );
    let clip = snap(&a, &["text1"]);
    let mut opts = options("a");
    opts.parent = Some(id("column1"));
    let made = copy_into(&clip, &a, &opts).unwrap();
    assert_eq!(*made.roots[0].placement(), auto());
}

#[test]
fn a_copy_into_a_row_loses_its_relation_and_position_tracks() {
    let key = |at: u32| Key {
        seg: SegmentId::new(1),
        at,
        v: Value::Number(Ratio::from_f64(5.0).unwrap()),
        ease: Ease::Linear,
    };
    let moved = rect(2, 0.0, 0.0)
        .with_track(Property::X, vec![key(0), key(100)])
        .with_track(Property::Y, vec![key(0)]);
    let moved = moved.with_placement(below("rect1"));
    let a = scene(
        "a",
        1,
        vec![rect(1, 0.0, 0.0), moved, run(1, Direction::Row, vec![])],
    );
    let clip = snap(&a, &["rect2"]);
    let mut opts = options("a");
    opts.parent = Some(id("row1"));
    let made = copy_into(&clip, &a, &opts).unwrap();
    assert_eq!(*made.roots[0].placement(), auto());
    assert!(made.roots[0].tracks().is_empty());
    assert_eq!(made.report.position_tracks_dropped, 2);
    assert_eq!(made.report.relations_fixed, 0);
    // The result is accepted by a row.
    let mut doc = Document::new(Settings::default(), vec![a]).unwrap();
    doc.apply(Op::InsertElement {
        scene: scene_id("a"),
        parent: Some(id("row1")),
        index: 0,
        element: made.roots[0].clone(),
    })
    .unwrap();
}

#[test]
fn names_are_kept_only_where_free() {
    let named = |n: u64, name: &str| rect(n, 0.0, 0.0).with_name(Some(name.to_string()));
    let a = scene("a", 1, vec![named(1, "title"), named(2, "other")]);
    let free = scene("b", 1, vec![]);
    let taken = scene("c", 1, vec![named(7, "title")]);
    let clip = snap(&a, &["rect1", "rect2"]);

    let made = copy_into(&clip, &free, &options("b")).unwrap();
    assert_eq!(made.roots[0].name(), Some("title"));
    assert_eq!(made.roots[1].name(), Some("other"));
    assert!(made.report.names_dropped.is_empty());

    let made = copy_into(&clip, &taken, &options("c")).unwrap();
    assert_eq!(made.roots[0].name(), None);
    assert_eq!(made.roots[1].name(), Some("other"));
    assert_eq!(made.report.names_dropped, vec!["title".to_string()]);

    // Two copies with one name in a clip: the first keeps it.
    let twin = scene("t", 1, vec![named(1, "same"), named(2, "same")]);
    let clip = snap(&twin, &["rect1", "rect2"]);
    let made = copy_into(&clip, &free, &options("b")).unwrap();
    assert_eq!(made.roots[0].name(), Some("same"));
    assert_eq!(made.roots[1].name(), None);
    assert_eq!(made.report.names_dropped, vec!["same".to_string()]);
}

#[test]
fn a_duplicate_of_a_selection_remaps_relations_among_its_members_in_each_parent() {
    let a = scene(
        "a",
        1,
        vec![
            group(1, vec![rect(1, 0.0, 0.0), text(1, below("rect1"))]),
            rect(5, 0.0, 0.0),
            arrow(1, "rect5", None),
            run(1, Direction::Column, vec![text(2, auto())]),
        ],
    );
    let clip = snap(&a, &["rect5", "path1", "text1", "text2"]);
    let mut opts = options("a");
    opts.in_place = true;
    let made = copy_into(&clip, &a, &opts).unwrap();
    assert_eq!(made.report.relations_fixed, 0);
    let rect_copy = made.roots[1].id().clone();
    let ElementKind::Path(path) = made.roots[2].kind() else {
        panic!("a path");
    };
    let Placement::Relative(end) = &path.end().unwrap().placement else {
        panic!("an attached end");
    };
    assert_eq!(end.reference.element_id(), Some(&rect_copy));
    // text1 relates to rect1, which is not in the clip: kept. text2 stays automatic in its column.
    let Placement::Relative(placed) = made.roots[0].placement() else {
        panic!("a relation");
    };
    assert_eq!(placed.reference.element_id(), Some(&id("rect1")));
    assert_eq!(*made.roots[3].placement(), auto());
}

#[test]
fn a_duplicate_drops_names_without_a_report() {
    let a = scene(
        "a",
        1,
        vec![rect(1, 0.0, 0.0).with_name(Some("title".to_string()))],
    );
    let clip = snap(&a, &["rect1"]);
    let mut opts = options("a");
    opts.keep_names = false;
    let made = copy_into(&clip, &a, &opts).unwrap();
    assert_eq!(made.roots[0].name(), None);
    assert!(made.report.is_empty());
}

fn key(segment: u64, at: u32) -> Key {
    Key {
        seg: SegmentId::new(segment),
        at,
        v: Value::Number(Ratio::from_f64(0.5).unwrap()),
        ease: Ease::Linear,
    }
}

#[test]
fn segments_map_by_index_into_a_shorter_scene() {
    let life = |from: Option<u64>, to: Option<u64>| Lifetime {
        from: from.map(SegmentId::new),
        to: to.map(SegmentId::new),
    };
    let late = rect(1, 0.0, 0.0)
        .with_lifetime(life(Some(3), None))
        .with_track(Property::Opacity, vec![key(1, 100), key(3, 200)]);
    let span = rect(2, 0.0, 0.0).with_lifetime(life(Some(2), Some(3)));
    let a = scene("a", 3, vec![late, span]);
    let b = scene("b", 1, vec![]);
    let clip = snap(&a, &["rect1", "rect2"]);
    let made = copy_into(&clip, &b, &options("b")).unwrap();

    let late = &made.roots[0];
    assert_eq!(late.lifetime().from, Some(SegmentId::new(1)));
    assert_eq!(late.lifetime().to, None);
    let keys = late.track(Property::Opacity).unwrap();
    assert_eq!(keys.len(), 1);
    assert_eq!((keys[0].seg.clone(), keys[0].at), (SegmentId::new(1), 100));
    let span = &made.roots[1];
    assert_eq!(span.lifetime().from, Some(SegmentId::new(1)));
    assert_eq!(span.lifetime().to, Some(SegmentId::new(1)));
    assert_eq!(made.report.keys_dropped, 1);

    // The result is a valid scene.
    let doc = Document::new(Settings::default(), vec![a, b]).unwrap();
    let mut doc = doc;
    for (index, element) in made.roots.iter().enumerate() {
        doc.apply(Op::InsertElement {
            scene: scene_id("b"),
            parent: None,
            index,
            element: element.clone(),
        })
        .unwrap();
    }
}

#[test]
fn segments_are_unchanged_in_the_same_scene() {
    let late = rect(1, 0.0, 0.0)
        .with_lifetime(Lifetime {
            from: Some(SegmentId::new(3)),
            to: None,
        })
        .with_track(Property::Opacity, vec![key(3, 200)]);
    let a = scene("a", 3, vec![late]);
    let clip = snap(&a, &["rect1"]);
    let made = copy_into(&clip, &a, &options("a")).unwrap();
    assert_eq!(made.roots[0].lifetime().from, Some(SegmentId::new(3)));
    assert_eq!(made.roots[0].track(Property::Opacity).unwrap().len(), 1);
    assert_eq!(made.report.keys_dropped, 0);
}

#[test]
fn drawings_are_listed_only_when_files_are_copied() {
    let a = scene(
        "a",
        1,
        vec![
            drawing(1, "assets/sketch.kra"),
            drawing(2, "assets/photo.png"),
        ],
    );
    assert!(snap(&a, &["img1"]).has_drawings);
    assert!(!snap(&a, &["img2"]).has_drawings);

    let clip = snap(&a, &["img1", "img2"]);
    let made = copy_into(&clip, &a, &options("a")).unwrap();
    assert_eq!(made.drawing_paths, vec!["assets/sketch.kra".to_string()]);

    let mut share = options("a");
    share.drawings = DrawingsChoice::Share;
    let made = copy_into(&clip, &a, &share).unwrap();
    assert!(made.drawing_paths.is_empty());

    let mut made = copy_into(&clip, &a, &options("a")).unwrap();
    rewrite_drawing_paths(&mut made.roots, &["assets/sketch2.kra".to_string()]);
    let ElementKind::Image(first) = made.roots[0].kind() else {
        panic!("an image");
    };
    assert_eq!(first.path(), "assets/sketch2.kra");
    let ElementKind::Image(second) = made.roots[1].kind() else {
        panic!("an image");
    };
    assert_eq!(second.path(), "assets/photo.png");
}

#[test]
fn a_group_and_its_child_make_one_root() {
    let a = scene(
        "a",
        1,
        vec![group(1, vec![rect(1, 0.0, 0.0)]), rect(2, 0.0, 0.0)],
    );
    let clip = snap(&a, &["rect1", "rect2", "group1"]);
    let kept: Vec<&str> = clip.roots.iter().map(|r| r.element.id().as_str()).collect();
    assert_eq!(kept, ["group1", "rect2"]);
    assert_eq!(
        snapshot(&a, &[], &Stub::default()).unwrap_err(),
        OpError::NothingToCopy
    );
    assert!(snapshot(&a, &[id("rect9")], &Stub::default()).is_err());
}

#[test]
fn the_report_reads_as_one_line() {
    let report = CopyReport {
        relations_fixed: 2,
        names_dropped: vec!["title".to_string()],
        keys_dropped: 3,
        position_tracks_dropped: 0,
    };
    assert_eq!(
        report.to_string(),
        "2 relations fixed in place; name \"title\" dropped (taken); 3 keys dropped (scene has fewer segments)"
    );
    assert_eq!(
        CopyReport {
            relations_fixed: 1,
            ..CopyReport::default()
        }
        .to_string(),
        "1 relation fixed in place"
    );
    assert!(CopyReport::default().is_empty());
}

// ---- Property test: any copy inserts into a valid scene ----

/// A random scene of up to six top-level elements. Relations point at earlier elements only, so
/// there are no cycles.
fn random_scene(
    name: &'static str,
    segment_count: u64,
    spec: &[(u8, Option<usize>, u8, u8)],
) -> Scene {
    let mut elements: Vec<Element> = Vec::new();
    for (index, (kind, target, from, key_at)) in spec.iter().enumerate() {
        let n = index as u64 + 1;
        let relative = target
            .filter(|t| *t < index)
            .map(|t| below(elements[t].id().as_str()));
        let mut element = match kind % 4 {
            0 => rect(n, 10.0 * n as f64, 5.0),
            1 => text(
                n,
                relative
                    .clone()
                    .unwrap_or_else(|| Placement::at(c(1.0), c(2.0))),
            ),
            2 => group(n, vec![rect(n * 10, 0.0, 0.0), rect(n * 10 + 1, 5.0, 5.0)]),
            _ => run(n, Direction::Column, vec![text(n * 10, auto())]),
        };
        if kind % 4 == 0
            && let Some(relative) = relative
        {
            element = element.with_placement(relative);
        }
        let first = u64::from(*from) % segment_count + 1;
        element = element
            .with_lifetime(Lifetime {
                from: (first > 1).then(|| SegmentId::new(first)),
                to: None,
            })
            .with_track(Property::Opacity, vec![key(first, u32::from(*key_at) * 10)]);
        elements.push(element);
    }
    scene(name, segment_count, elements)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn copy_instances_insert_into_valid_scenes_and_undo_exactly(
        spec in prop::collection::vec((0u8..4, prop::option::of(0usize..6), 0u8..3, 0u8..20), 2..7),
        picked in prop::collection::vec(any::<prop::sample::Index>(), 1..4),
        other_scene in any::<bool>(),
        target_segments in 1u64..4,
        into in 0u8..3,
        at in any::<prop::sample::Index>(),
    ) {
        let source = random_scene("a", 3, &spec);
        let other = random_scene("b", target_segments, &spec[..spec.len().min(3)]);
        let mut document = Document::new(Settings::default(), vec![source.clone(), other.clone()])
            .expect("the random scenes are valid");
        let original = document.clone();

        let mut all: Vec<ElementId> = Vec::new();
        source.walk(&mut |e| all.push(e.id().clone()));
        let roots: Vec<ElementId> = picked.iter().map(|p| all[p.index(all.len())].clone()).collect();
        let clip = snapshot(&source, &roots, &Stub::default()).unwrap();

        let target = if other_scene { &other } else { &source };
        let mut opts = CopyOptions::new(target.id().clone());
        opts.keep_names = false;
        // Into the top level, a free group or a column of the target, when it has one.
        let mut parent = None;
        target.walk(&mut |e| {
            let wanted = match into {
                1 => matches!(e.kind(), ElementKind::Group(g) if g.direction().is_none()),
                2 => e.kind().lays_out(),
                _ => false,
            };
            if wanted && parent.is_none() {
                parent = Some(e.id().clone());
            }
        });
        opts.parent = parent.clone();

        let made = copy_into(&clip, target, &opts).unwrap();
        let siblings = match &parent {
            None => target.elements().len(),
            Some(p) => target.element(p).unwrap().children().len(),
        };
        let start = at.index(siblings + 1);
        let mut inverses = Vec::new();
        for (offset, element) in made.roots.iter().enumerate() {
            let inverse = document.apply(Op::InsertElement {
                scene: target.id().clone(),
                parent: parent.clone(),
                index: start + offset,
                element: element.clone(),
            });
            prop_assert!(inverse.is_ok(), "{:?}", inverse);
            inverses.push(inverse.unwrap());
        }

        // Every relation of the target scene names an element of it.
        let updated = document.scene(target.id()).unwrap().clone();
        prop_assert!(updated.validate().is_ok());
        updated.walk(&mut |e| {
            for relative in e.relations() {
                if let Reference::Element { id, .. } = &relative.reference {
                    assert!(updated.element(id).is_some(), "{id} is missing");
                }
            }
        });
        // Copies share no ID with their sources.
        let mut ids = std::collections::HashSet::new();
        updated.walk(&mut |e| assert!(ids.insert(e.id().clone()), "{} twice", e.id()));

        for inverse in inverses.into_iter().rev() {
            document.apply(inverse).unwrap();
        }
        prop_assert_eq!(document, original);
    }
}
