//! The copy engine (feature 016): snapshots, instances, relations, names, segments and drawings.

use fairyflow_core::copy::{
    Clip, CopyOptions, DrawingsChoice, ResolvedPositions, instantiate, rewrite_drawing_paths,
    snapshot,
};
use fairyflow_core::expr::Expr;
use fairyflow_core::{
    Color, Coord, Direction, Document, Ease, Element, ElementId, ElementKind, Group, IdAllocator,
    Image, Key, Lifetime, Op, OpError, Placement, PropKey, Property, Ratio, Rect, Scene, SceneId,
    Segment, SegmentId, Settings, Text, TextStyle, Value,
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
        ElementKind::Text(Text::new("hello", TextStyle::default())),
    )
}

fn math(n: u64, placement: Placement) -> Element {
    Element::new(
        ElementId::new("math", n),
        placement,
        ElementKind::Math(fairyflow_core::Math::new(
            "x \\ \"{n}\"",
            TextStyle::default(),
        )),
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
    origin: HashMap<String, (f64, f64)>,
}

impl ResolvedPositions for Stub {
    fn placement_point(&self, id: &ElementId) -> Option<(f64, f64)> {
        self.placement.get(&id.to_string()).copied()
    }
    fn parent_origin(&self, id: &ElementId) -> (f64, f64) {
        self.origin
            .get(&id.to_string())
            .copied()
            .unwrap_or((0.0, 0.0))
    }
}

/// Instantiates with a fresh allocator over `target`.
fn copy_into(
    clip: &Clip,
    target: &Scene,
    options: &CopyOptions,
) -> Result<fairyflow_core::copy::Instantiated, OpError> {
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
    assert_eq!(root.id().to_string(), "group2");
    assert_eq!(root.children()[0].id().to_string(), "rect2");
    assert_eq!(root.children()[1].id().to_string(), "text2");
    assert_eq!(made.id_map.len(), 3);
    assert_eq!(made.id_map[&id("rect1")], id("rect2"));
    assert!(made.report.is_empty());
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
    assert_eq!((keys[0].seg, keys[0].at), (SegmentId::new(1), 100));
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
    let kept: Vec<String> = clip
        .roots
        .iter()
        .map(|r| r.element.id().to_string())
        .collect();
    assert_eq!(kept, ["group1", "rect2"]);
    assert_eq!(
        snapshot(&a, &[], &Stub::default()).unwrap_err(),
        OpError::NothingToCopy
    );
    assert!(snapshot(&a, &[id("rect9")], &Stub::default()).is_err());
}

#[test]
fn unnamed_copies_stay_unnamed_and_chosen_names_get_a_suffix_when_taken() {
    let a = scene(
        "a",
        1,
        vec![rect(1, 0.0, 0.0).with_name("box"), rect(2, 0.0, 0.0)],
    );
    let clip = snap(&a, &["rect1", "rect2"]);

    // Next to the originals, "box" is taken; the unnamed one stays unnamed.
    let made = copy_into(&clip, &a, &options("a")).unwrap();
    assert_eq!(made.roots[0].name(), Some("box_2"));
    assert_eq!(made.roots[1].name(), None);
    assert_ne!(made.roots[1].id().to_string(), "rect2");
    assert_eq!(
        made.report.names_changed,
        vec![("box".to_string(), "box_2".to_string())]
    );
    assert_eq!(
        made.report.to_string(),
        "name \"box\" became \"box_2\" (taken)"
    );

    // A scene where "box" is free keeps it.
    let b = scene("b", 1, vec![]);
    let made = copy_into(&clip, &b, &options("b")).unwrap();
    assert_eq!(made.roots[0].name(), Some("box"));
    assert!(made.report.is_empty());
}

#[test]
fn a_name_only_clashes_among_siblings() {
    let a = scene(
        "a",
        1,
        vec![
            group(1, vec![rect(1, 0.0, 0.0).with_name("box")]),
            group(2, vec![]),
        ],
    );
    let clip = snap(&a, &["rect1"]);
    let mut into_other_group = options("a");
    into_other_group.parent = Some(id("group2"));
    let made = copy_into(&clip, &a, &into_other_group).unwrap();
    assert_eq!(made.roots[0].name(), Some("box"));
    let mut beside = options("a");
    beside.parent = Some(id("group1"));
    let made = copy_into(&clip, &a, &beside).unwrap();
    assert_eq!(made.roots[0].name(), Some("box_2"));
}

#[test]
fn a_copy_into_a_row_loses_its_position_bindings() {
    use fairyflow_core::expr::Expr;
    let bound = rect(1, 0.0, 0.0)
        .with_expr(PropKey::X, Expr::parse("10", PropKey::X).unwrap())
        .with_expr(PropKey::Pos, Expr::parse("(1, 2)", PropKey::Pos).unwrap());
    let a = scene("a", 1, vec![bound, run(1, Direction::Row, vec![])]);
    let clip = snap(&a, &["rect1"]);
    let mut opts = options("a");
    opts.parent = Some(id("row1"));
    let made = copy_into(&clip, &a, &opts).unwrap();
    assert!(made.roots[0].exprs().is_empty());
    assert_eq!(made.report.position_bindings_dropped, 2);
}

// ---- Property test: any copy inserts into a valid scene ----

/// A random scene of up to six top-level elements. Expressions read earlier elements only, so
/// there are no cycles.
fn random_scene(
    name: &'static str,
    segment_count: u64,
    spec: &[(u8, Option<usize>, u8, u8)],
) -> Scene {
    let mut elements: Vec<Element> = Vec::new();
    for (index, (kind, target, from, key_at)) in spec.iter().enumerate() {
        let n = index as u64 + 1;
        let bound = target
            .filter(|t| *t < index)
            .map(|t| format!("ids.{}.y + 5", elements[t].id()));
        let mut element = match kind % 5 {
            0 => rect(n, 10.0 * n as f64, 5.0),
            1 => text(n, Placement::at(c(1.0), c(2.0))),
            2 => group(n, vec![rect(n * 10, 0.0, 0.0), rect(n * 10 + 1, 5.0, 5.0)]),
            3 => run(n, Direction::Column, vec![text(n * 10, auto())]),
            _ => math(n, Placement::at(c(3.0), c(4.0))),
        };
        if matches!(kind % 5, 0 | 1 | 4)
            && let Some(text) = bound
        {
            element = element.with_expr(PropKey::Y, Expr::parse(&text, PropKey::Y).unwrap());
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
        spec in prop::collection::vec((0u8..5, prop::option::of(0usize..6), 0u8..3, 0u8..20), 2..7),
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
        source.walk(&mut |e| all.push(*e.id()));
        let roots: Vec<ElementId> = picked.iter().map(|p| all[p.index(all.len())]).collect();
        let clip = snapshot(&source, &roots, &Stub::default()).unwrap();

        let target = if other_scene { &other } else { &source };
        let mut opts = CopyOptions::new(target.id().clone());
        // Into the top level, a free group or a column of the target, when it has one.
        let mut parent = None;
        target.walk(&mut |e| {
            let wanted = match into {
                1 => matches!(e.kind(), ElementKind::Group(g) if g.direction().is_none()),
                2 => e.kind().lays_out(),
                _ => false,
            };
            if wanted && parent.is_none() {
                parent = Some(*e.id());
            }
        });
        opts.parent = parent;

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
                parent,
                index: start + offset,
                element: element.clone(),
            });
            prop_assert!(inverse.is_ok(), "{:?}", inverse);
            inverses.push(inverse.unwrap());
        }

        let updated = document.scene(target.id()).unwrap().clone();
        prop_assert!(updated.validate().is_ok());
        // Copies share no ID with their sources.
        let mut ids = std::collections::HashSet::new();
        updated.walk(&mut |e| assert!(ids.insert(*e.id()), "{} twice", e.id()));

        for inverse in inverses.into_iter().rev() {
            document.apply(inverse).unwrap();
        }
        prop_assert_eq!(document, original);
    }
}

// ----- Components (feature 023) -----

fn component_with_cells() -> Element {
    use fairyflow_core::{Anchor, Component, Param, Port, PortAt, VarType};
    let mut component = Component::new("stack", c(300.0), c(200.0));
    component.params = vec![Param::constant(
        "gap",
        VarType::Number,
        Value::Number(Ratio::from_f64(12.0).unwrap()),
    )];
    component.ports = vec![Port {
        name: "input".to_string(),
        at: PortAt::Anchor {
            child: vec!["cell0".to_string()],
            anchor: Anchor::Left,
        },
    }];
    Element::new(
        ElementId::new("component", 1),
        Placement::at(c(10.0), c(10.0)),
        ElementKind::Component(component),
    )
    .with_name("s")
    .with_children(vec![
        rect(1, 0.0, 0.0).with_name("cell0"),
        rect(2, 0.0, 60.0).with_name("cell1"),
    ])
}

#[test]
fn a_copied_component_keeps_its_generator_parameters_ports_and_children() {
    let a = scene("a", 1, vec![component_with_cells()]);
    let clip = snap(&a, &["component1"]);
    let b = scene("b", 1, vec![]);
    let made = copy_into(&clip, &b, &options("b")).unwrap();
    let root = &made.roots[0];
    let (ElementKind::Component(copy), ElementKind::Component(original)) =
        (root.kind(), component_with_cells().kind().clone())
    else {
        panic!("not a component");
    };
    assert_eq!(copy.generator, original.generator);
    assert_eq!(copy.params, original.params);
    // Ports name children by path, which a copy keeps.
    assert_eq!(copy.ports, original.ports);
    assert_eq!(root.children().len(), 2);
    assert_eq!(root.children()[0].name(), Some("cell0"));
    // Fresh IDs all through.
    assert_eq!(root.id().to_string(), "component1");
    assert_eq!(root.children()[0].id().to_string(), "rect1");
    assert_eq!(made.id_map.len(), 3);
}

#[test]
fn ids_references_inside_a_copy_follow_the_copied_elements() {
    let reader = rect(2, 0.0, 0.0).with_expr(
        PropKey::Y,
        Expr::parse("ids.rect1.y + 5 + ids.rect9.y", PropKey::Y)
            .unwrap()
            .with_fallback(Value::Number(Ratio::ZERO)),
    );
    let a = scene("a", 1, vec![rect(1, 0.0, 0.0), reader]);
    let clip = snap(&a, &["rect1", "rect2"]);
    let made = copy_into(&clip, &a, &options("a")).unwrap();
    let new_rect = made.roots[0].id().to_string();
    assert_ne!(new_rect, "rect1");
    // What was copied is read from its copy; what was not stays as it was.
    assert_eq!(
        made.roots[1].expr(PropKey::Y).unwrap().text(),
        format!("ids.{new_rect}.y + 5 + ids.rect9.y")
    );
}

#[test]
fn ids_references_to_uncopied_elements_find_nothing_in_another_scene() {
    let reader = rect(2, 0.0, 0.0).with_expr(
        PropKey::Y,
        Expr::parse("ids.rect1.y + 5", PropKey::Y)
            .unwrap()
            .with_fallback(Value::Number(Ratio::ZERO)),
    );
    let a = scene("a", 1, vec![rect(1, 0.0, 0.0), reader]);
    let b = scene("b", 1, vec![]);
    // The copy gets the ID it reads, `rect1`, and must not read itself.
    let made = copy_into(&snap(&a, &["rect2"]), &b, &options("b")).unwrap();
    assert_eq!(made.roots[0].id().to_string(), "rect1");
    assert_eq!(
        made.roots[0].expr(PropKey::Y).unwrap().text(),
        "ids.rect0.y + 5"
    );
    let mut document = Document::new(Settings::default(), vec![a, b]).unwrap();
    document
        .apply(Op::InsertElement {
            scene: scene_id("b"),
            parent: None,
            index: 0,
            element: made.roots[0].clone(),
        })
        .unwrap();
}

#[test]
fn copying_an_animated_component_gives_its_baked_children_fresh_ids_by_path() {
    use fairyflow_core::bake::TimePoint;
    use fairyflow_core::component::Output;
    use fairyflow_core::component::bake::{SegmentSamples, build_bake};
    let mut element = component_with_cells();
    // A third cell exists only in the later output.
    let later = Output {
        children: vec![
            rect(1, 0.0, 0.0).with_name("cell0"),
            rect(2, 0.0, 60.0).with_name("cell1"),
            rect(7, 0.0, 120.0).with_name("cell2"),
        ],
        ports: Vec::new(),
        values: Vec::new(),
    };
    let first = Output {
        children: element.children().to_vec(),
        ports: Vec::new(),
        values: Vec::new(),
    };
    let points = [TimePoint::Frame(0), TimePoint::Frame(1)];
    let outputs = [&first, &later];
    let bake = build_bake(&[SegmentSamples {
        points: &points,
        outputs: &outputs,
    }]);
    let ElementKind::Component(mut component) = element.kind().clone() else {
        panic!()
    };
    component.bake = Some(bake);
    element = Element::new(
        *element.id(),
        element.placement().clone(),
        ElementKind::Component(component),
    )
    .with_name("s")
    .with_children(first.children.clone());
    // Into a scene that already has these IDs, so every copied ID must change.
    let a = scene("a", 1, vec![element]);
    let clip = snap(&a, &["component1"]);
    let made = copy_into(&clip, &a, &options("a")).unwrap();
    let root = &made.roots[0];
    let ElementKind::Component(copy) = root.kind() else {
        panic!()
    };
    let outputs = copy.bake.as_ref().unwrap().outputs();
    let id_of = |output: &Output, name: &str| {
        *output
            .children
            .iter()
            .find(|c| c.name() == Some(name))
            .unwrap()
            .id()
    };
    // One ID per path across the base and every stored output, none of them the originals.
    let base_cell1 = *root
        .children()
        .iter()
        .find(|c| c.name() == Some("cell1"))
        .unwrap()
        .id();
    for output in &outputs {
        assert_eq!(id_of(output, "cell1"), base_cell1);
    }
    let cell2 = id_of(outputs.last().unwrap(), "cell2");
    assert_ne!(cell2, ElementId::new("rect", 7));
    assert_ne!(base_cell1, ElementId::new("rect", 2));
}

#[test]
fn copying_a_component_keeps_its_outputs_and_baked_values() {
    use fairyflow_core::OutputValue;
    use fairyflow_core::bake::TimePoint;
    use fairyflow_core::component::Output;
    use fairyflow_core::component::bake::{SegmentSamples, build_bake};
    let theta = |n: f64| {
        vec![OutputValue::new(
            "theta",
            fairyflow_core::Value::Number(fairyflow_core::Ratio::from_f64(n).unwrap()),
        )]
    };
    let element = component_with_cells();
    let at = |n: f64| Output {
        children: element.children().to_vec(),
        ports: Vec::new(),
        values: theta(n),
    };
    let (a, b) = (at(0.0), at(90.0));
    let points = [TimePoint::Frame(0), TimePoint::Frame(1)];
    let outputs = [&a, &b];
    let bake = build_bake(&[SegmentSamples {
        points: &points,
        outputs: &outputs,
    }]);
    let ElementKind::Component(mut component) = element.kind().clone() else {
        panic!()
    };
    component.bake = Some(bake.clone());
    component.outputs = theta(0.0);
    let element = Element::new(
        *element.id(),
        element.placement().clone(),
        ElementKind::Component(component),
    )
    .with_name("s")
    .with_children(a.children.clone());
    let home = scene("a", 1, vec![element]);
    let clip = snap(&home, &["component1"]);
    let made = copy_into(&clip, &home, &options("a")).unwrap();
    let ElementKind::Component(copy) = made.roots[0].kind() else {
        panic!()
    };
    assert_eq!(copy.outputs, theta(0.0));
    let values: Vec<_> = copy
        .bake
        .as_ref()
        .unwrap()
        .outputs()
        .into_iter()
        .map(|o| o.values)
        .collect();
    assert_eq!(values, vec![theta(0.0), theta(90.0)]);
}
