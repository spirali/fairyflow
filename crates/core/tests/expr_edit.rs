//! Binding and unbinding as ops, and names checked against the scene (feature 017, US1).

use fairyflow_core::expr::edit::{Current, set_expression_ops, unbind_ops};
use fairyflow_core::expr::scope::{check, reference_text, relativize};
use fairyflow_core::{
    Color, Coord, Document, Element, ElementId, ElementKind, Group, Op, Placement, PropKey,
    Property, Ratio, Rect, Scene, SceneId, Settings, Transaction, Value, evaluate,
};

fn rect(n: u64, name: &str, x: i32, y: i32) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::at(px(x), px(y)),
        ElementKind::Rect(Rect::new(
            (px(100), px(40)),
            Color::from_rgba8(1, 2, 3, 255),
            None,
            Coord::ZERO,
        )),
    )
    .with_name(name)
}

fn group(n: u64, name: &str, children: Vec<Element>) -> Element {
    Element::new(
        ElementId::new("group", n),
        Placement::at(px(0), px(0)),
        ElementKind::Group(Group::default()),
    )
    .with_name(name)
    .with_children(children)
}

fn document(elements: Vec<Element>) -> Document {
    let scene = Scene::new(SceneId::parse("s").unwrap(), "s".to_string(), elements);
    Document::new(Settings::default(), vec![scene]).unwrap()
}

fn id(n: u64) -> ElementId {
    ElementId::new("rect", n)
}

fn apply(doc: &mut Document, ops: Vec<Op>) {
    let mut history = fairyflow_core::History::new();
    history.commit(doc, Transaction::new(ops)).unwrap();
}

fn bind(doc: &Document, element: &ElementId, key: PropKey, text: &str) -> Vec<Op> {
    let scene = &doc.scenes()[0];
    let checked = check(scene, doc.settings(), element, key, text).unwrap();
    set_expression_ops(scene, element, key, checked).unwrap()
}

#[test]
fn binding_a_keyed_property_replaces_its_keys_in_one_list() {
    let keyed = rect(2, "label", 0, 0).with_track(
        Property::Y,
        vec![fairyflow_core::Key {
            seg: fairyflow_core::SegmentId::new(1),
            at: 0,
            v: Value::Number(Ratio::from_f64(5.0).unwrap()),
            ease: fairyflow_core::Ease::Linear,
        }],
    );
    let mut doc = document(vec![rect(1, "title", 0, 100), keyed]);
    let before = doc.clone();
    let ops = bind(&doc, &id(2), PropKey::Y, "title.y + 50");
    assert!(matches!(ops[0], Op::SetTrack { .. }));
    apply(&mut doc, ops);
    let label = doc.scenes()[0].element(&id(2)).unwrap();
    assert_eq!(label.expr(PropKey::Y).unwrap().text(), "title.y + 50");
    assert!(label.track(Property::Y).is_none());
    let resolved = evaluate(
        &doc.scenes()[0],
        doc.settings(),
        0,
        0.0,
        &fairyflow_core::eval::NullMeasurer,
    );
    assert_eq!(resolved.get(&id(2)).unwrap().local.y, 150.0);
    assert_ne!(doc, before);
}

#[test]
fn unknown_names_and_type_mismatches_are_refused_with_a_position() {
    let doc = document(vec![rect(1, "title", 0, 0), rect(2, "label", 0, 0)]);
    let scene = &doc.scenes()[0];
    let at = |text: &str, key| check(scene, doc.settings(), &id(2), key, text);
    let unknown = at("nosuch.y + 1", PropKey::Y).unwrap_err();
    assert!(unknown.unknown_name, "{unknown}");
    assert_eq!((unknown.start, unknown.end), (0, 6));
    let syntax = at("title.bottom +", PropKey::Y).unwrap_err();
    assert!(!syntax.unknown_name);
    assert_eq!(syntax.start, 14);
    // A point where a number is wanted, and the other way round.
    assert!(at("title.center", PropKey::Y).is_err());
    assert!(at("title.y", PropKey::Pos).is_err());
    assert!(at("title.center + (1, 2)", PropKey::Pos).is_ok());
    // fill and rel are for w and h only.
    assert!(
        at("fill", PropKey::Y)
            .unwrap_err()
            .message
            .contains("w and h")
    );
    assert!(at("fill - 40", PropKey::W).is_ok());
}

#[test]
fn a_pair_binding_splits_when_one_axis_is_bound_on_its_own() {
    let mut doc = document(vec![rect(1, "box", 100, 100), rect(2, "badge", 0, 0)]);
    let ops = bind(&doc, &id(2), PropKey::Pos, "box.top_right + (8, -8)");
    apply(&mut doc, ops);
    let ops = bind(&doc, &id(2), PropKey::X, "5");
    apply(&mut doc, ops);
    let badge = doc.scenes()[0].element(&id(2)).unwrap();
    assert!(badge.expr(PropKey::Pos).is_none());
    assert_eq!(badge.expr(PropKey::X).unwrap().text(), "5");
    assert_eq!(
        badge.expr(PropKey::Y).unwrap().text(),
        "(box.top_right + (8, -8)).y"
    );
    // The split does not move anything.
    let resolved = evaluate(
        &doc.scenes()[0],
        doc.settings(),
        0,
        0.0,
        &fairyflow_core::eval::NullMeasurer,
    );
    let local = resolved.get(&id(2)).unwrap().local;
    assert_eq!((local.x, local.y), (5.0, 92.0));
}

#[test]
fn binding_a_pair_replaces_both_axes() {
    let mut doc = document(vec![rect(1, "box", 100, 100), rect(2, "badge", 0, 0)]);
    let ops = bind(&doc, &id(2), PropKey::X, "10");
    apply(&mut doc, ops);
    let ops = bind(&doc, &id(2), PropKey::Pos, "box.center");
    apply(&mut doc, ops);
    let badge = doc.scenes()[0].element(&id(2)).unwrap();
    assert!(badge.expr(PropKey::X).is_none());
    assert!(badge.expr(PropKey::Pos).is_some());
}

#[test]
fn unbinding_stores_the_current_value_and_undo_restores_the_binding() {
    let mut doc = document(vec![rect(1, "title", 0, 100), rect(2, "label", 7, 7)]);
    let ops = bind(&doc, &id(2), PropKey::Y, "title.y + 50");
    apply(&mut doc, ops);
    let bound = doc.clone();
    let scene = &doc.scenes()[0];
    let current = Current {
        value: Value::Number(Ratio::from_f64(150.0).unwrap()),
        position: (7.0, 150.0),
        bounds: (0.0, 0.0, 100.0, 40.0),
    };
    let ops = unbind_ops(scene, &id(2), PropKey::Y, &current).unwrap();
    let mut history = fairyflow_core::History::new();
    history.commit(&mut doc, Transaction::new(ops)).unwrap();
    let label = doc.scenes()[0].element(&id(2)).unwrap();
    assert!(label.expr(PropKey::Y).is_none());
    assert_eq!(
        label.placement(),
        &Placement::at(px(7), px(150)),
        "the other axis stays"
    );
    history.undo(&mut doc).unwrap().unwrap();
    assert_eq!(doc, bound);
}

#[test]
fn unbinding_a_size_stores_it_on_every_sized_kind() {
    let component = Element::new(
        ElementId::new("component", 1),
        Placement::at(px(0), px(0)),
        ElementKind::Component(fairyflow_core::Component::new("stack", px(300), px(200))),
    );
    let mut doc = document(vec![rect(1, "box", 0, 0), component]);
    let target = ElementId::new("component", 1);
    let ops = bind(&doc, &target, PropKey::W, "box.w");
    apply(&mut doc, ops);
    let current = Current {
        value: Value::Number(Ratio::from_f64(100.0).unwrap()),
        position: (0.0, 0.0),
        bounds: (0.0, 0.0, 100.0, 200.0),
    };
    let ops = unbind_ops(&doc.scenes()[0], &target, PropKey::W, &current).unwrap();
    apply(&mut doc, ops);
    let element = doc.scenes()[0].element(&target).unwrap();
    assert!(element.expr(PropKey::W).is_none());
    assert_eq!(element.kind().size(), Some((Some(px(100)), Some(px(200)))));
}

#[test]
fn references_are_written_as_the_shortest_name_that_reaches_the_element() {
    let doc = document(vec![
        group(
            1,
            "card",
            vec![rect(1, "title", 0, 0), rect(2, "body", 0, 0)],
        ),
        group(2, "other", vec![rect(3, "title", 0, 0)]),
        rect(4, "label", 0, 0),
    ]);
    let scene = &doc.scenes()[0];
    // From a top-level reader, `title` is not reachable by its bare name (a group child), so
    // the path is used.
    assert_eq!(reference_text(scene, &id(4), &id(1)).unwrap(), "card.title");
    assert_eq!(
        reference_text(scene, &id(4), &id(3)).unwrap(),
        "other.title"
    );
    // A sibling is reached by its name alone.
    assert_eq!(reference_text(scene, &id(2), &id(1)).unwrap(), "title");
    // From inside the other group, `title` means its own child; the first one needs its path.
    assert_eq!(reference_text(scene, &id(3), &id(1)).unwrap(), "card.title");
    assert_eq!(
        relativize(scene, &id(4), "⟨rect1⟩.bottom + 10 + ⟨rect4⟩.h").unwrap(),
        "card.title.bottom + 10 + label.h"
    );
    assert!(relativize(scene, &id(4), "⟨rect99⟩.y").is_err());
}

#[test]
fn references_list_the_elements_an_element_reads() {
    let doc = document(vec![
        group(1, "card", vec![rect(1, "title", 0, 0)]),
        rect(2, "note", 0, 0),
        rect(3, "label", 0, 0),
    ]);
    let mut doc = doc;
    let ops = bind(
        &doc,
        &id(3),
        PropKey::Pos,
        "card.title.right_center + (note.w, 0)",
    );
    apply(&mut doc, ops);
    let scene = &doc.scenes()[0];
    let mut found = fairyflow_core::expr::scope::references(scene, &id(3));
    found.sort();
    assert_eq!(found, vec![(PropKey::Pos, id(1)), (PropKey::Pos, id(2))]);
}

// ---- renaming ------------------------------------------------------------------

use fairyflow_core::expr::edit::{RenameTarget, rename_ops};

mod support;
use support::px;

fn expr_text(doc: &Document, element: &ElementId, key: PropKey) -> String {
    doc.scenes()[0]
        .element(element)
        .unwrap()
        .expr(key)
        .unwrap()
        .text()
        .to_string()
}

#[test]
fn renaming_rewrites_siblings_nested_groups_and_nothing_else() {
    let mut doc = document(vec![
        rect(1, "title", 0, 0),
        rect(2, "label", 0, 0),
        group(
            1,
            "card",
            vec![rect(3, "inner", 0, 0), rect(4, "title", 5, 5)],
        ),
    ]);
    let a = bind(&doc, &id(2), PropKey::Y, "title.bottom  +  24");
    apply(&mut doc, a);
    // Inside the card, `title` is the card's own homonym and must not be touched.
    let b = bind(&doc, &id(3), PropKey::Y, "title.y + 1");
    apply(&mut doc, b);
    let c = bind(&doc, &id(3), PropKey::X, "parent.title.x + 1");
    apply(&mut doc, c);
    let ops = rename_ops(&doc.scenes()[0], &RenameTarget::Element(id(1)), "heading").unwrap();
    apply(&mut doc, ops);
    // Formatting outside the renamed token is kept byte for byte.
    assert_eq!(expr_text(&doc, &id(2), PropKey::Y), "heading.bottom  +  24");
    assert_eq!(expr_text(&doc, &id(3), PropKey::Y), "title.y + 1");
    assert_eq!(
        doc.scenes()[0].element(&id(1)).unwrap().name(),
        Some("heading")
    );
    let resolved = evaluate(
        &doc.scenes()[0],
        doc.settings(),
        0,
        0.0,
        &fairyflow_core::eval::NullMeasurer,
    );
    assert!(
        resolved.diagnostics.is_empty(),
        "{:?}",
        resolved.diagnostics
    );
}

#[test]
fn renaming_rewrites_substitutions_where_evaluation_finds_them() {
    let code = Element::new(
        ElementId::new("code", 1),
        Placement::at(px(0), px(0)),
        ElementKind::Code(fairyflow_core::Code::new(
            "if (ok) { draw({box.w}); }\nfn f() {\n    box\n}",
            "rust",
            "InspiredGitHub",
            Default::default(),
        )),
    );
    let text = Element::new(
        ElementId::new("text", 1),
        Placement::at(px(0), px(0)),
        ElementKind::Text(fairyflow_core::Text::new(
            "Type {{ then {box.w:.1f}",
            Default::default(),
        )),
    );
    let mut doc = document(vec![rect(1, "box", 0, 0), code, text]);
    let ops = rename_ops(&doc.scenes()[0], &RenameTarget::Element(id(1)), "card").unwrap();
    apply(&mut doc, ops);
    let source = |kind: &str| {
        let element = doc.scenes()[0].element(&ElementId::new(kind, 1)).unwrap();
        element.kind().source().unwrap().to_string()
    };
    // A block over several lines is code, not a substitution, and stays as written.
    assert_eq!(
        source("code"),
        "if (ok) { draw({card.w}); }\nfn f() {\n    box\n}"
    );
    assert_eq!(source("text"), "Type {{ then {card.w:.1f}");
}

#[test]
fn renaming_a_variable_rewrites_its_readers() {
    let holder = group(1, "clock", vec![rect(2, "hand", 0, 0)]).with_var(
        "hours",
        fairyflow_core::Variable::constant(
            fairyflow_core::VarType::Number,
            Value::Number(Ratio::from_f64(3.0).unwrap()),
        ),
    );
    let mut doc = document(vec![holder]);
    let a = bind(&doc, &id(2), PropKey::X, "hours * 10");
    apply(&mut doc, a);
    let ops = rename_ops(
        &doc.scenes()[0],
        &RenameTarget::Variable(Some(ElementId::new("group", 1)), "hours".to_string()),
        "hrs",
    )
    .unwrap();
    apply(&mut doc, ops);
    assert_eq!(expr_text(&doc, &id(2), PropKey::X), "hrs * 10");
    let clock = doc.scenes()[0]
        .element(&ElementId::new("group", 1))
        .unwrap();
    assert!(clock.vars().contains_key("hrs") && !clock.vars().contains_key("hours"));
}

#[test]
fn renaming_an_element_leaves_a_function_of_the_same_name_alone() {
    use fairyflow_core::expr::scope::check_with_functions;
    let mut doc = document(vec![rect(1, "wave", 0, 0), rect(2, "label", 0, 0)]);
    let scene = &doc.scenes()[0];
    let expr = check_with_functions(
        scene,
        doc.settings(),
        &id(2),
        PropKey::Y,
        "wave.x + wave(1)",
        &|name| name == "wave",
    )
    .expect("the call checks as a registered function");
    let ops = set_expression_ops(scene, &id(2), PropKey::Y, expr).unwrap();
    apply(&mut doc, ops);
    let ops = rename_ops(&doc.scenes()[0], &RenameTarget::Element(id(1)), "w2").unwrap();
    apply(&mut doc, ops);
    assert_eq!(expr_text(&doc, &id(2), PropKey::Y), "w2.x + wave(1)");
}

// ---- elements nobody named: reached by their IDs ---------------------------------

fn unnamed_rect(n: u64, x: i32, y: i32) -> Element {
    Element::new(
        ElementId::new("rect", n),
        Placement::at(px(x), px(y)),
        ElementKind::Rect(Rect::new(
            (px(100), px(40)),
            Color::from_rgba8(1, 2, 3, 255),
            None,
            Coord::ZERO,
        )),
    )
}

fn clean(doc: &Document) {
    let resolved = evaluate(
        &doc.scenes()[0],
        doc.settings(),
        0,
        0.0,
        &fairyflow_core::eval::NullMeasurer,
    );
    assert!(
        resolved.diagnostics.is_empty(),
        "{:?}",
        resolved.diagnostics
    );
}

#[test]
fn ids_reach_an_element_with_or_without_a_name_from_anywhere() {
    let mut doc = document(vec![
        unnamed_rect(1, 0, 40),
        group(
            1,
            "card",
            vec![rect(2, "inner", 0, 0), unnamed_rect(3, 0, 0)],
        ),
        rect(4, "label", 0, 0),
    ]);
    // Inside the card, from a sibling, and from the top level.
    let a = bind(&doc, &id(2), PropKey::Y, "ids.rect1.y + 1");
    apply(&mut doc, a);
    let b = bind(&doc, &id(4), PropKey::Y, "ids.rect2.bottom + ids.rect3.y");
    apply(&mut doc, b);
    clean(&doc);
    let scene = &doc.scenes()[0];
    // A bare ID is not a name: an element nobody named has none to write.
    assert!(check(scene, doc.settings(), &id(4), PropKey::Y, "rect1.y").is_err());
    assert!(check(scene, doc.settings(), &id(4), PropKey::Y, "ids.rect99.y").is_err());
    let found = fairyflow_core::expr::scope::references(scene, &id(4));
    assert_eq!(found.len(), 2, "{found:?}");
}

#[test]
fn an_element_nobody_named_is_written_as_ids_in_a_reference() {
    let doc = document(vec![
        unnamed_rect(1, 0, 0),
        group(
            1,
            "card",
            vec![unnamed_rect(2, 0, 0), rect(3, "note", 0, 0)],
        ),
    ]);
    let scene = &doc.scenes()[0];
    assert_eq!(reference_text(scene, &id(3), &id(1)).unwrap(), "ids.rect1");
    // The unnamed one inside the card is reached by its ID; the named sibling by its path.
    assert_eq!(
        relativize(scene, &id(1), "⟨rect2⟩.y + ⟨rect3⟩.y").unwrap(),
        "ids.rect2.y + card.note.y"
    );
}

#[test]
fn taking_a_name_away_rewrites_what_read_it_to_ids() {
    let mut doc = document(vec![
        rect(1, "title", 0, 0),
        rect(2, "label", 0, 0),
        group(1, "card", vec![rect(3, "inner", 0, 0)]),
    ]);
    let a = bind(&doc, &id(2), PropKey::Y, "title.bottom  +  24");
    apply(&mut doc, a);
    let b = bind(&doc, &id(2), PropKey::X, "card.inner.x + 1");
    apply(&mut doc, b);
    let ops = fairyflow_core::expr::edit::clear_name_ops(&doc.scenes()[0], &id(1)).unwrap();
    apply(&mut doc, ops);
    assert_eq!(doc.scenes()[0].element(&id(1)).unwrap().name(), None);
    assert_eq!(
        expr_text(&doc, &id(2), PropKey::Y),
        "ids.rect1.bottom  +  24"
    );
    // A name in the middle of a path takes the whole path in front of it.
    let ops = fairyflow_core::expr::edit::clear_name_ops(&doc.scenes()[0], &id(3)).unwrap();
    apply(&mut doc, ops);
    assert_eq!(expr_text(&doc, &id(2), PropKey::X), "ids.rect3.x + 1");
    clean(&doc);
}

#[test]
fn giving_an_unnamed_element_a_name_leaves_its_ids_references_alone() {
    let mut doc = document(vec![unnamed_rect(1, 0, 0), rect(2, "label", 0, 0)]);
    let a = bind(&doc, &id(2), PropKey::Y, "ids.rect1.bottom");
    apply(&mut doc, a);
    let ops = rename_ops(&doc.scenes()[0], &RenameTarget::Element(id(1)), "title").unwrap();
    apply(&mut doc, ops);
    assert_eq!(expr_text(&doc, &id(2), PropKey::Y), "ids.rect1.bottom");
    clean(&doc);
}

#[test]
fn a_name_that_matches_another_elements_id_is_allowed() {
    let doc = document(vec![rect(1, "rect2", 0, 0), unnamed_rect(2, 0, 0)]);
    let scene = &doc.scenes()[0];
    // `rect2` is a name here; the element with that ID is `ids.rect2`.
    assert!(check(scene, doc.settings(), &id(2), PropKey::Y, "rect2.y").is_ok());
    assert!(check(scene, doc.settings(), &id(1), PropKey::Y, "ids.rect2.y").is_ok());
}
