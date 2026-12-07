//! What the properties panel shows (research R-03).

mod support;

use fairyflow_core::track::{Key, Property, Value};
use fairyflow_core::{Coord, Ease, ElementId, Op, Ratio};
use fairyflow_server::protocol::{
    ClientMessage, PanelView, RowSource, RowState, RowValue, ServerMessage,
};
use fairyflow_server::session::Session;
use support::eid;
use support::*;

fn setup() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let session = session_at(&dir.path().join("talk"));
    (dir, session)
}

fn select(session: &mut Session, ids: &[&str]) -> PanelView {
    // An unchanged view is not sent again, so start from no selection.
    session.handle(ClientMessage::Select { ids: Vec::new() });
    session.take_outbound();
    session.handle(ClientMessage::Select {
        ids: ids.iter().map(|i| eid(i)).collect(),
    });
    latest_view(session).expect("a properties message after selecting")
}

fn latest_view(session: &mut Session) -> Option<PanelView> {
    session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Properties { view } => Some(*view),
            _ => None,
        })
        .last()
}

fn members(view: &PanelView) -> Vec<String> {
    view.single
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .map(|r| r.member.clone())
        .collect()
}

#[test]
fn nothing_selected_shows_nothing() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    select(&mut s, &["rect1"]);
    s.handle(ClientMessage::Select { ids: Vec::new() });
    let view = latest_view(&mut s).unwrap();
    assert!(view.single.is_none() && view.multi.is_none());
}

#[test]
fn a_rectangle_shows_its_header_and_rows_in_order() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    let view = select(&mut s, &["rect1"]);
    let single = view.single.as_ref().unwrap();
    assert_eq!(
        (single.id.as_str(), single.kind.as_str()),
        ("rect1", "rect")
    );
    assert_eq!(
        members(&view),
        [
            "style",
            "x",
            "y",
            "w",
            "h",
            "fill",
            "stroke",
            "corner_radius",
            "scale",
            "rotation",
            "opacity",
            "clip",
            "origin",
            "pivot"
        ]
    );
    let x = &single.rows[1];
    assert_eq!(x.value, RowValue::Number { value: 100.0 });
    assert_eq!(x.state, RowState::Static);
    let stroke = single.rows.iter().find(|r| r.member == "stroke").unwrap();
    assert!(stroke.optional);
    assert_eq!(
        single.position.mode,
        fairyflow_server::protocol::PositionMode::Absolute
    );
}

#[test]
fn several_selected_elements_are_counted_by_kind() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    draw(&mut s, 500.0, 100.0);
    let view = select(&mut s, &["rect1", "rect2"]);
    let multi = view.multi.unwrap();
    assert_eq!(multi.count, 2);
    assert_eq!(multi.kinds[0].kind, "rect");
    assert_eq!(multi.kinds[0].count, 2);
    assert!(
        !multi
            .rows
            .iter()
            .any(|r| r.member == "x" || r.member == "y")
    );
    assert_eq!(multi.strip.align, None);
    assert_eq!(
        multi.strip.distribute.as_deref(),
        Some("select at least 3 elements")
    );
}

#[test]
fn keyframe_states_follow_the_playhead() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    let scene = s.current_scene().clone();
    let segment = s.document().scene(&scene).unwrap().segments()[0]
        .id()
        .clone();
    let key = |at: u32, v: i32| Key {
        seg: segment.clone(),
        at,
        v: Value::Number(Ratio::from_f64(f64::from(v)).unwrap()),
        ease: Ease::Linear,
    };
    s.commit_for_tests(vec![Op::SetTrack {
        scene: scene.clone(),
        id: ElementId::parse("rect1").unwrap(),
        property: Property::Y,
        track: vec![key(0, 100), key(1000, 500)],
    }])
    .unwrap();
    let view = select(&mut s, &["rect1"]);
    let y = row(&view, "y").clone();
    assert_eq!((y.state, y.keys), (RowState::OnKey, 2));
    s.handle(ClientMessage::Seek {
        segment: segment.to_string(),
        ms: 500.0,
    });
    s.publish_state_for_tests();
    let view = latest_view(&mut s).unwrap();
    let y = view.single.unwrap().rows[2].clone();
    assert_eq!(y.state, RowState::Interpolated);
    assert_eq!(y.value, RowValue::Number { value: 300.0 });
    let x = &latest_or_select(&mut s);
    assert_eq!(x.state, RowState::Static);
}

fn latest_or_select(s: &mut Session) -> fairyflow_server::protocol::PropertyRow {
    let view = select(s, &["rect1"]);
    view.single.unwrap().rows[1].clone()
}

#[test]
fn rows_are_read_only_during_playback() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    select(&mut s, &["rect1"]);
    let _ = Coord::ZERO;
    s.handle(ClientMessage::Play);
    s.publish_state_for_tests();
    if let Some(view) = latest_view(&mut s)
        && s.is_playing()
    {
        assert!(view.read_only);
        assert!(view.single.unwrap().rows.iter().all(|r| !r.editable));
    }
}

/// Adds a text and a code element straight into the current scene (feature 015).
fn add_text_and_code(session: &mut Session) {
    use fairyflow_core::{Code, Element, ElementKind, Placement, Text, TextStyle};
    let scene = session.current_scene().clone();
    let at = |x| Placement::at(Coord::from_pixels(x), Coord::from_pixels(10));
    let ops = vec![
        Op::InsertElement {
            scene: scene.clone(),
            parent: None,
            index: 0,
            element: Element::new(
                ElementId::new("text", 1),
                at(10),
                ElementKind::Text(Text::new("hi", TextStyle::default())),
            ),
        },
        Op::InsertElement {
            scene,
            parent: None,
            index: 1,
            element: Element::new(
                ElementId::new("code", 1),
                at(400),
                ElementKind::Code(Code::new(
                    "x",
                    "rust",
                    "base16-ocean.dark",
                    fairyflow_core::style::code_text_style(),
                )),
            ),
        },
    ];
    session.commit_for_tests(ops).unwrap();
}

fn row<'a>(view: &'a PanelView, member: &str) -> &'a fairyflow_server::protocol::PropertyRow {
    view.single
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .find(|r| r.member == member)
        .unwrap_or_else(|| panic!("no {member} row"))
}

#[test]
fn text_and_code_show_their_whole_style_with_concrete_values() {
    let (_dir, mut s) = setup();
    add_text_and_code(&mut s);
    let view = select(&mut s, &["text1"]);
    let all = members(&view);
    for member in ["font", "size", "weight", "italic", "color"] {
        assert!(all.contains(&member.to_string()), "{member} in {all:?}");
        let row = row(&view, member);
        assert!(row.hint.is_none(), "{member} has no default placeholder");
        assert!(!matches!(row.value, RowValue::Off), "{member} is concrete");
    }
    assert!(matches!(row(&view, "weight").value, RowValue::Number { value } if value == 400.0));
    assert!(matches!(
        row(&view, "italic").value,
        RowValue::Bool { value: false }
    ));
    assert!(!all.contains(&"theme".to_string()));

    let view = select(&mut s, &["code1"]);
    let all = members(&view);
    for member in ["font", "size", "weight", "italic", "color", "theme"] {
        assert!(all.contains(&member.to_string()), "{member} in {all:?}");
    }
}

#[test]
fn a_missing_font_is_a_problem_at_the_font_field_until_it_is_fixed() {
    let (_dir, mut s) = setup();
    add_text_and_code(&mut s);
    let set_font = |s: &mut Session, font: &str| {
        let op = font_op(s, "text1", font);
        s.commit_for_tests(vec![op]).unwrap();
    };
    set_font(&mut s, "Nonexistent Sans");
    let view = select(&mut s, &["text1"]);
    assert_eq!(
        row(&view, "font").problem.as_deref(),
        Some("The font \"Nonexistent Sans\" was not found.")
    );
    set_font(&mut s, "sans-serif");
    let view = select(&mut s, &["text1"]);
    assert_eq!(row(&view, "font").problem, None);
}

#[test]
fn a_span_font_is_not_a_problem_of_the_field() {
    use fairyflow_core::{ElementKind, TextStyle};
    let (_dir, mut s) = setup();
    add_text_and_code(&mut s);
    let id = ElementId::parse("text1").unwrap();
    let scene = s.current_scene().clone();
    let kind = ElementKind::Text(fairyflow_core::Text::new(
        "<text font='Nonexistent Sans'>x</text>",
        TextStyle::default(),
    ));
    s.commit_for_tests(vec![Op::SetElementKind { scene, id, kind }])
        .unwrap();
    let view = select(&mut s, &["text1"]);
    assert_eq!(row(&view, "font").problem, None);
}

fn keyed(s: &mut Session, id: &str, property: Property, keys: &[(u32, f64)]) {
    let scene = s.current_scene().clone();
    let segment = s.document().scene(&scene).unwrap().segments()[0]
        .id()
        .clone();
    let track = keys
        .iter()
        .map(|(at, v)| Key {
            seg: segment.clone(),
            at: *at,
            v: Value::Number(Ratio::from_f64(*v).unwrap()),
            ease: Ease::Linear,
        })
        .collect();
    s.commit_for_tests(vec![Op::SetTrack {
        scene,
        id: ElementId::parse(id).unwrap(),
        property,
        track,
    }])
    .unwrap();
}

fn seek(s: &mut Session, ms: f64) -> PanelView {
    let scene = s.current_scene().clone();
    let segment = s.document().scene(&scene).unwrap().segments()[0]
        .id()
        .to_string();
    s.handle(ClientMessage::Seek { segment, ms });
    s.publish_state_for_tests();
    latest_view(s).unwrap()
}

#[test]
fn a_rows_source_follows_its_track_and_the_playhead() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    keyed(&mut s, "rect1", Property::Y, &[(0, 100.0), (1000, 500.0)]);
    let view = select(&mut s, &["rect1"]);
    assert_eq!(row(&view, "x").source, RowSource::Static);
    assert_eq!(row(&view, "x").sources, vec![RowSource::Static]);
    assert!(row(&view, "x").keyable);
    assert!(
        view.single
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .any(|r| !r.keyable)
    );
    assert_eq!(row(&view, "y").source, RowSource::OnKey);
    let view = seek(&mut s, 500.0);
    assert_eq!(row(&view, "y").source, RowSource::Interpolated);
}

#[test]
fn a_combined_row_is_mixed_when_only_one_part_is_keyed() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    keyed(
        &mut s,
        "rect1",
        Property::StrokeWidth,
        &[(0, 2.0), (1000, 6.0)],
    );
    let view = select(&mut s, &["rect1"]);
    let stroke = row(&view, "stroke");
    assert_eq!(stroke.source, RowSource::Mixed);
    let parts: Vec<_> = stroke
        .parts
        .iter()
        .map(|p| (p.member.as_str(), p.source))
        .collect();
    assert_eq!(
        parts,
        vec![
            ("stroke_color", RowSource::Inherited),
            ("stroke_width", RowSource::OnKey)
        ]
    );
    assert_eq!(row(&view, "scale").parts.len(), 2);
}

#[test]
fn a_selections_source_is_mixed_only_when_the_sources_differ() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    draw(&mut s, 500.0, 100.0);
    let multi_row = |view: &PanelView, member: &str| {
        view.multi
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .find(|r| r.member == member)
            .unwrap()
            .clone()
    };
    // Different values, same source: not mixed.
    keyed(&mut s, "rect1", Property::Rotation, &[(0, 10.0)]);
    keyed(&mut s, "rect2", Property::Rotation, &[(0, 30.0)]);
    let view = select(&mut s, &["rect1", "rect2"]);
    let rotation = multi_row(&view, "rotation");
    assert_eq!(rotation.value, RowValue::Mixed);
    assert_eq!(rotation.source, RowSource::OnKey);
    // Equal values, different sources: mixed.
    keyed(&mut s, "rect1", Property::Opacity, &[(0, 1.0)]);
    let view = select(&mut s, &["rect1", "rect2"]);
    let opacity = multi_row(&view, "opacity");
    assert_eq!(opacity.source, RowSource::Mixed);
    assert_eq!(opacity.sources, vec![RowSource::Static, RowSource::OnKey]);
}

#[test]
fn going_to_a_key_can_run_backwards_and_wraps_round() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    keyed(
        &mut s,
        "rect1",
        Property::Y,
        &[(0, 100.0), (1000, 200.0), (2000, 300.0)],
    );
    seek(&mut s, 1000.0);
    let go = |s: &mut Session, forward| {
        s.handle(ClientMessage::GoPropertyKey {
            id: eid("rect1"),
            member: "y".to_string(),
            forward,
        });
        s.playhead_ms()
    };
    assert_eq!(go(&mut s, true), 2000.0);
    seek(&mut s, 1000.0);
    assert_eq!(go(&mut s, false), 0.0);
    assert_eq!(go(&mut s, false), 2000.0);
}

#[test]
fn double_clicking_a_rect_in_a_column_selects_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let id = session_at(&root).current_scene().to_string();
    let scene = format!(
        r##"{{ "schema_version": 9, "id": "{id}", "elements": [
            {{ "id": "column1", "kind": "group", "x": 100, "y": 100, "direction": "column",
               "children": [
                 {{ "id": "rect1", "kind": "rect", "w": 100, "h": 40, "fill": "#112233ff", "corner_radius": 0 }}
               ] }}
        ] }}"##
    );
    std::fs::write(root.join("scenes/scene-1.json"), scene).unwrap();
    let mut s = session_at(&root);
    select(&mut s, &["column1"]);
    s.handle(ClientMessage::OpenEditorAt { x: 150.0, y: 120.0 });
    let view = latest_view(&mut s).expect("the selection changed");
    assert_eq!(view.single.unwrap().id, "rect1");
}

#[test]
fn the_keyframe_buttons_reach_the_keys_of_a_selected_groups_children() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let id = session_at(&root).current_scene().to_string();
    let scene = format!(
        r##"{{ "schema_version": 9, "id": "{id}", "elements": [
            {{ "id": "column1", "kind": "group", "x": 100, "y": 100, "direction": "column",
               "children": [
                 {{ "id": "rect1", "kind": "rect", "w": 100, "h": 40, "fill": "#112233ff", "corner_radius": 0 }}
               ] }}
        ] }}"##
    );
    std::fs::write(root.join("scenes/scene-1.json"), scene).unwrap();
    let mut s = session_at(&root);
    keyed(&mut s, "rect1", Property::W, &[(0, 100.0), (500, 200.0)]);
    select(&mut s, &["column1"]);
    s.handle(ClientMessage::GoKey { forward: true });
    assert_eq!(s.playhead_ms(), 500.0);
    s.handle(ClientMessage::GoKey { forward: false });
    assert_eq!(s.playhead_ms(), 0.0);
}

fn add_images(session: &mut Session, stretch: &[bool]) {
    use fairyflow_core::{Coord, Element, ElementKind, Image, Placement};
    let scene = session.current_scene().clone();
    for (i, stretch) in stretch.iter().enumerate() {
        session
            .commit_for_tests(vec![Op::InsertElement {
                scene: scene.clone(),
                parent: None,
                index: i,
                element: Element::new(
                    ElementId::new("img", i as u64 + 1),
                    Placement::at(Coord::from_pixels(10), Coord::from_pixels(10)),
                    ElementKind::Image(
                        Image::new(
                            "a.png",
                            Some(Coord::from_pixels(100)),
                            Some(Coord::from_pixels(300)),
                        )
                        .with_stretch(*stretch),
                    ),
                ),
            }])
            .unwrap();
    }
}

#[test]
fn an_image_has_a_stretch_row_after_its_size_and_two_images_can_differ() {
    let (_dir, mut s) = setup();
    add_images(&mut s, &[false, true]);
    let view = select(&mut s, &["img1"]);
    let all = members(&view);
    let at = |m: &str| {
        all.iter()
            .position(|x| x == m)
            .unwrap_or_else(|| panic!("{m} in {all:?}"))
    };
    assert!(at("path") < at("w") && at("w") < at("h") && at("h") < at("stretch"));
    assert!(matches!(
        row(&view, "stretch").value,
        RowValue::Bool { value: false }
    ));
    let both = select(&mut s, &["img1", "img2"]);
    let merged = both.multi.as_ref().unwrap();
    let stretch = merged.rows.iter().find(|r| r.member == "stretch").unwrap();
    assert!(
        matches!(stretch.state, RowState::Mixed),
        "{:?}",
        stretch.state
    );
}

fn bind_h(session: &mut Session, id: &str, text: &str) {
    use fairyflow_core::{Expr, PropKey};
    let scene = session.current_scene().clone();
    session
        .commit_for_tests(vec![Op::SetExpression {
            scene,
            element: ElementId::parse(id).unwrap(),
            key: PropKey::H,
            expr: Some(Expr::parse(text, PropKey::H).unwrap()),
        }])
        .unwrap();
}

#[test]
fn a_fixed_image_size_offers_automatic_only_next_to_a_bound_size() {
    let (_dir, mut s) = setup();
    // img1: stretch off; img2: stretch on; img3: stretch off, h stays plain.
    add_images(&mut s, &[false, true, false]);
    bind_h(&mut s, "img1", "100");
    bind_h(&mut s, "img2", "100");

    let view = select(&mut s, &["img1"]);
    let offer = row(&view, "w").offer.as_ref().expect("an offer on w");
    assert_eq!(
        (offer.label.as_str(), offer.member.as_str()),
        ("Make automatic", "w")
    );
    // h has its own expression, so it gets no offer; neither does the bound one's partner.
    assert!(row(&view, "h").offer.is_none());

    // Stretch on: sizes are not independent.
    assert!(row(&select(&mut s, &["img2"]), "w").offer.is_none());
    // No expression on either size.
    assert!(row(&select(&mut s, &["img3"]), "w").offer.is_none());
}

#[test]
fn a_child_whose_size_across_is_fill_shows_as_stretched() {
    use fairyflow_core::{
        Color, Coord, Direction, Element, ElementKind, Expr, Group, Placement, PropKey, Ratio, Rect,
    };
    let (_dir, mut s) = setup();
    let rect = |n: u64, stretched: bool| {
        let element = Element::new(
            ElementId::new("rect", n),
            Placement::Auto { align: None },
            ElementKind::Rect(Rect::new(
                (Coord::from_pixels(30), Coord::from_pixels(20)),
                Color::from_rgba8(1, 2, 3, 255),
                None,
                Coord::ZERO,
            )),
        );
        if stretched {
            element.with_expr(PropKey::H, Expr::parse("fill", PropKey::H).unwrap())
        } else {
            element
        }
    };
    let row = Element::new(
        ElementId::new("group", 1),
        Placement::at(Coord::from_pixels(0), Coord::from_pixels(0)),
        ElementKind::Group(Group::run(Direction::Row, Ratio::ZERO, Coord::ZERO, true)),
    )
    .with_children(vec![rect(1, false), rect(2, true)]);
    let scene = s.current_scene().clone();
    s.commit_for_tests(vec![Op::InsertElement {
        scene,
        parent: None,
        index: 0,
        element: row,
    }])
    .unwrap();
    let cross = |view: &PanelView| {
        view.single
            .as_ref()
            .unwrap()
            .child
            .as_ref()
            .unwrap()
            .cross_axis
            .clone()
    };
    use fairyflow_server::protocol::CrossAxis;
    assert_eq!(cross(&select(&mut s, &["rect2"])), Some(CrossAxis::Stretch));
    assert_eq!(cross(&select(&mut s, &["rect1"])), Some(CrossAxis::Group));
}

#[test]
fn text_and_code_have_a_markup_row_in_the_text_tab_with_their_own_default() {
    let (_dir, mut s) = setup();
    add_text_and_code(&mut s);
    for (id, on) in [("text1", true), ("code1", false)] {
        let view = select(&mut s, &[id]);
        let rich = row(&view, "rich");
        assert_eq!(rich.label, "markup");
        assert_eq!(rich.tab, fairyflow_server::protocol::PanelTab::Text);
        assert!(
            matches!(rich.value, RowValue::Bool { value } if value == on),
            "{id}"
        );
    }
}

#[test]
fn a_stroke_brings_rows_for_its_dashes_and_line_ends() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    let bare = select(&mut s, &["rect1"]);
    assert!(!members(&bare).iter().any(|m| m == "dash"));
    stroked(&mut s, "rect1", 2, |_| {});
    let view = select(&mut s, &["rect1"]);
    let names = members(&view);
    let stroke = names.iter().position(|m| m == "stroke").unwrap();
    assert_eq!(
        names[stroke + 1..stroke + 4],
        ["dash", "dash_offset", "line_cap"]
    );
    let RowValue::Dash {
        text,
        preset,
        presets,
    } = &row(&view, "dash").value
    else {
        panic!("a dash row");
    };
    assert_eq!((text.as_str(), preset.as_str()), ("", "solid"));
    let offered: Vec<(&str, &str)> = presets
        .iter()
        .map(|p| (p.name.as_str(), p.text.as_str()))
        .collect();
    assert_eq!(
        offered,
        [
            ("solid", ""),
            ("dashed", "8 4"),
            ("dotted", "0 4"),
            ("dash-dot", "8 4 0 4")
        ]
    );
    assert!(row(&view, "dash").keyable && !row(&view, "dash").bindable);
    assert!(row(&view, "dash_offset").keyable && row(&view, "dash_offset").bindable);
    assert!(!row(&view, "line_cap").keyable);
    assert_eq!(row(&view, "line_cap").label, "Ends");
}

/// The pattern text and preset the dash row of the selection shows.
fn shown_dash(s: &mut Session, ids: &[&str]) -> (String, String) {
    let view = select(s, ids);
    let rows = match (&view.single, &view.multi) {
        (Some(single), _) => &single.rows,
        (_, Some(multi)) => &multi.rows,
        _ => panic!("nothing shown"),
    };
    match &rows.iter().find(|r| r.member == "dash").unwrap().value {
        RowValue::Dash { text, preset, .. } => (text.clone(), preset.clone()),
        RowValue::Mixed => (String::new(), "mixed".to_string()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_preset_is_named_only_where_the_stroke_matches_it_exactly() {
    use fairyflow_core::LineCap;
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    let cases: [(i32, &[i32], LineCap, &str); 7] = [
        (2, &[8, 4], LineCap::Flat, "dashed"),
        (2, &[0, 4], LineCap::Round, "dotted"),
        (2, &[0, 4], LineCap::Flat, "custom"),
        (2, &[8, 4, 0, 4], LineCap::Round, "dash-dot"),
        // The same lengths at another width.
        (3, &[8, 4], LineCap::Flat, "custom"),
        (2, &[0, 0], LineCap::Flat, "solid"),
        (2, &[], LineCap::Round, "solid"),
    ];
    for (width, lengths, cap, expected) in cases {
        stroked(&mut s, "rect1", width, |stroke| {
            stroke.dash = pixels(lengths);
            stroke.line_cap = cap;
        });
        let (_, preset) = shown_dash(&mut s, &["rect1"]);
        assert_eq!(preset, expected, "{width} {lengths:?} {cap:?}");
    }
}

#[test]
fn selected_patterns_share_a_row_unless_their_lengths_differ() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    draw(&mut s, 500.0, 100.0);
    stroked(&mut s, "rect1", 2, |stroke| stroke.dash = pixels(&[8, 4]));
    stroked(&mut s, "rect2", 3, |stroke| stroke.dash = pixels(&[8, 4]));
    assert_eq!(
        shown_dash(&mut s, &["rect1", "rect2"]),
        ("8 4".to_string(), "custom".to_string())
    );
    stroked(&mut s, "rect2", 2, |stroke| stroke.dash = pixels(&[5, 5]));
    assert_eq!(shown_dash(&mut s, &["rect1", "rect2"]).1, "mixed");
}

#[test]
fn an_animated_pattern_shows_its_value_and_state_at_the_playhead() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    stroked(&mut s, "rect1", 2, |_| {});
    let scene = s.current_scene().clone();
    let segment = *s.document().scene(&scene).unwrap().segments()[0].id();
    let key = |at: u32, lengths: &[i32]| Key {
        seg: segment,
        at,
        v: Value::Dash(pixels(lengths).into()),
        ease: Ease::Linear,
    };
    s.commit_for_tests(vec![Op::SetTrack {
        scene,
        id: ElementId::parse("rect1").unwrap(),
        property: Property::Dash,
        track: vec![key(0, &[12, 6]), key(1000, &[4, 4])],
    }])
    .unwrap();
    select(&mut s, &["rect1"]);
    let view = seek(&mut s, 500.0);
    let dash = row(&view, "dash");
    assert_eq!(dash.source, RowSource::Interpolated);
    assert!(
        matches!(&dash.value, RowValue::Dash { text, preset, .. } if text == "8 5" && preset == "custom"),
        "{:?}",
        dash.value
    );
    let view = seek(&mut s, 0.0);
    assert_eq!(row(&view, "dash").source, RowSource::OnKey);
}

#[test]
fn the_clip_row_shows_each_side_and_which_ones_are_keyed() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    let view = select(&mut s, &["rect1"]);
    let clip = row(&view, "clip").clone();
    assert_eq!(
        clip.value,
        RowValue::Insets {
            left: 0.0,
            top: 0.0,
            right: 0.0,
            bottom: 0.0
        }
    );
    assert_eq!(clip.state, RowState::Static);
    let parts: Vec<&str> = clip.parts.iter().map(|p| p.member.as_str()).collect();
    assert_eq!(
        parts,
        ["clip_left", "clip_top", "clip_right", "clip_bottom"]
    );

    let scene = s.current_scene().clone();
    let segment = s.document().scene(&scene).unwrap().segments()[0]
        .id()
        .clone();
    let key = |at: u32, v: f64| Key {
        seg: segment.clone(),
        at,
        v: Value::Number(Ratio::from_f64(v).unwrap()),
        ease: Ease::Linear,
    };
    s.commit_for_tests(vec![Op::SetTrack {
        scene,
        id: ElementId::parse("rect1").unwrap(),
        property: Property::ClipRight,
        track: vec![key(0, 1.0), key(1000, 0.0)],
    }])
    .unwrap();
    s.handle(ClientMessage::Seek {
        segment: segment.to_string(),
        ms: 500.0,
    });
    s.publish_state_for_tests();
    let view = latest_view(&mut s).unwrap();
    let clip = row(&view, "clip").clone();
    assert_eq!(clip.state, RowState::Interpolated);
    let RowValue::Insets { right, left, .. } = clip.value else {
        panic!("an insets row");
    };
    assert_eq!((left, right), (0.0, 0.5));
    // Only the keyed side is animated.
    let sources: Vec<_> = clip.parts.iter().map(|p| p.source).collect();
    assert_eq!(sources[0], RowSource::Static);
    assert_ne!(sources[2], RowSource::Static);
}

#[test]
fn the_lifetime_view_reads_wipes_back_from_the_clip_keys() {
    use fairyflow_core::timeline::{FadeSide, WipeDirection, set_wipe};
    use fairyflow_server::protocol::WipeKind;
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    let view = select(&mut s, &["rect1"]);
    let lifetime = &view.single.as_ref().unwrap().lifetime;
    assert_eq!(lifetime.wipe_in.kind, WipeKind::None);

    let scene = s.current_scene().clone();
    let element = s
        .document()
        .scene(&scene)
        .unwrap()
        .element(&ElementId::parse("rect1").unwrap())
        .unwrap()
        .clone();
    let ops = set_wipe(
        s.document().scene(&scene).unwrap(),
        &element,
        FadeSide::In,
        Some((WipeDirection::Down, 500)),
        s.document().settings(),
    )
    .unwrap();
    s.commit_for_tests(ops).unwrap();
    let view = select(&mut s, &["rect1"]);
    let lifetime = &view.single.as_ref().unwrap().lifetime;
    assert_eq!(lifetime.wipe_in.kind, WipeKind::Wipe);
    assert_eq!(lifetime.wipe_in.direction.as_deref(), Some("down"));
    assert_eq!(lifetime.wipe_in.seconds, Some(0.5));
    assert_eq!(lifetime.wipe_out.kind, WipeKind::None);
}

fn fill_row(view: &PanelView) -> RowValue {
    view.single
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .find(|r| r.member == "fill")
        .unwrap()
        .value
        .clone()
}

/// A gradient fill shows its stops as stored, with each color resolved for the preview; a
/// stop naming a constant shows the name (feature 033).
#[test]
fn a_gradient_fill_row_shows_stops_with_resolved_colors() {
    use fairyflow_server::protocol::GradientStopRow;
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    let mut settings = s.document().settings().clone();
    let accent = fairyflow_core::Color::from_rgba8(255, 128, 0, 255);
    settings.constants.push((
        "accent".to_string(),
        fairyflow_core::ConstValue::Color(accent),
    ));
    s.commit_for_tests(vec![Op::SetProjectSettings { settings }])
        .unwrap();
    let scene = s.current_scene().clone();
    let element = s
        .document()
        .scene(&scene)
        .unwrap()
        .element(&eid("rect1"))
        .unwrap();
    let mut own = element.own().clone();
    own.set(
        "fill",
        serde_json::json!({"linear": {"angle": 90, "stops": [[0, "accent"], [1, "#ffffff80"]]}}),
    )
    .unwrap();
    let style = element.style().map(str::to_string);
    s.commit_for_tests(vec![Op::SetElementStyle {
        scene,
        id: eid("rect1"),
        style,
        own,
    }])
    .unwrap();
    let stop = |position: f64, color: &str, hex: &str| GradientStopRow {
        position,
        color: color.to_string(),
        hex: hex.to_string(),
    };
    assert_eq!(
        fill_row(&select(&mut s, &["rect1"])),
        RowValue::Gradient {
            angle: 90.0,
            stops: vec![
                stop(0.0, "accent", "#ff8000"),
                stop(1.0, "#ffffff80", "#ffffff80"),
            ],
        }
    );
}

/// Between a solid key and a gradient key the row shows the blended gradient, with the key
/// markers as for any animated row (feature 033).
#[test]
fn a_fill_between_a_solid_and_a_gradient_key_shows_the_blend() {
    let (_dir, mut s) = setup();
    draw(&mut s, 100.0, 100.0);
    let scene = s.current_scene().clone();
    let segment = *s.document().scene(&scene).unwrap().segments()[0].id();
    let key = |at: u32, v: Value| Key {
        seg: segment,
        at,
        v,
        ease: Ease::Linear,
    };
    let gradient: fairyflow_core::Gradient = serde_json::from_value(
        serde_json::json!({"linear": {"angle": 90, "stops": [[0, "#0000ff"], [1, "#ffffff"]]}}),
    )
    .unwrap();
    s.commit_for_tests(vec![Op::SetTrack {
        scene,
        id: eid("rect1"),
        property: Property::Fill,
        track: vec![
            key(
                0,
                Value::Color(fairyflow_core::Color::from_rgba8(255, 0, 0, 255).into()),
            ),
            key(1000, Value::Linear(std::sync::Arc::new(gradient))),
        ],
    }])
    .unwrap();
    select(&mut s, &["rect1"]);
    let view = seek(&mut s, 500.0);
    let fill = view
        .single
        .unwrap()
        .rows
        .into_iter()
        .find(|r| r.member == "fill")
        .unwrap();
    assert_eq!((fill.state, fill.keys), (RowState::Interpolated, 2));
    let RowValue::Gradient { angle, stops } = fill.value else {
        panic!("expected a gradient row, got {:?}", fill.value);
    };
    assert_eq!(angle, 90.0);
    let colors: Vec<_> = stops.iter().map(|s| (s.position, s.hex.as_str())).collect();
    assert_eq!(colors, vec![(0.0, "#800080"), (1.0, "#ff8080")]);
}
