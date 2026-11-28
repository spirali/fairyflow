//! Creating with a tool inside the selected row or column makes the element its child.

mod support;

use fairyflow_core::{
    Coord, Direction, Element, ElementId, ElementKind, Group, Op, Placement, Ratio,
};
use fairyflow_server::protocol::{ClientMessage, ServerMessage, Tool};
use fairyflow_server::session::Session;
use support::layout::run;
use support::*;

fn project() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let session = session_at(&dir.path().join("talk"));
    (dir, session)
}

fn empty_column(s: &mut Session) {
    let scene = s.current_scene().clone();
    s.commit_for_tests(vec![Op::InsertElement {
        scene,
        parent: None,
        index: 0,
        element: Element::new(
            ElementId::parse("column1").unwrap(),
            Placement::at(Coord::from_pixels(900), Coord::from_pixels(500)),
            ElementKind::Group(Group::run(
                Direction::Column,
                Ratio::ZERO,
                Coord::ZERO,
                true,
            )),
        ),
    }])
    .unwrap();
}

fn select(s: &mut Session, id: &str) {
    s.handle(ClientMessage::Select {
        ids: vec![id.to_string()],
    });
}

fn click(s: &mut Session, tool: Tool, x: f64, y: f64) {
    s.handle(ClientMessage::PointerDown {
        x,
        y,
        tool,
        extend: false,
        snap: false,
        alt: false,
        image: None,
        tool_session: 1,
    });
    s.handle(ClientMessage::PointerUp {
        x,
        y,
        snap: false,
        constrain: false,
        alt: false,
    });
}

/// The parent and index of the newest element, `rect<N>` or `text<N>`.
fn place_of(s: &Session, id: &str) -> (Option<String>, usize) {
    let scene = s.document().scene(s.current_scene()).unwrap();
    let id = ElementId::parse(id).unwrap();
    let parent = scene
        .locate(&id)
        .and_then(|(p, _)| p.map(|p| p.id().to_string()));
    let siblings: Vec<ElementId> = match &parent {
        Some(p) => scene
            .element(&ElementId::parse(p).unwrap())
            .unwrap()
            .children()
            .iter()
            .map(|c| c.id().clone())
            .collect(),
        None => scene.elements().iter().map(|c| c.id().clone()).collect(),
    };
    (parent, siblings.iter().position(|c| *c == id).unwrap())
}

fn echoes(s: &mut Session) -> Vec<String> {
    s.take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::ConsoleLine { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn a_rect_clicked_in_the_selected_empty_column_becomes_its_child() {
    let (_dir, mut s) = project();
    empty_column(&mut s);
    select(&mut s, "column1");
    s.take_outbound();
    click(&mut s, Tool::Rect, 900.0, 500.0);
    assert_eq!(place_of(&s, "rect1"), (Some("column1".into()), 0));
    assert!(
        echoes(&mut s)
            .iter()
            .any(|t| t.starts_with("column1.add(Rect(w="))
    );
}

#[test]
fn outside_the_column_or_without_selecting_it_the_rect_goes_on_the_slide() {
    let (_dir, mut s) = project();
    empty_column(&mut s);
    select(&mut s, "column1");
    click(&mut s, Tool::Rect, 100.0, 100.0);
    assert_eq!(place_of(&s, "rect1").0, None);

    select(&mut s, "rect1");
    click(&mut s, Tool::Rect, 900.0, 500.0);
    assert_eq!(place_of(&s, "rect2").0, None);
}

#[test]
fn in_a_column_with_children_the_click_picks_the_place() {
    let (_dir, mut s) = project();
    run(
        &mut s,
        "column1",
        Direction::Column,
        24,
        true,
        &[None, None, None],
    );
    select(&mut s, "column1");
    // Children are 100×40 from (100, 100): the second one's top half starts at y = 164.
    click(&mut s, Tool::Ellipse, 150.0, 170.0);
    assert_eq!(place_of(&s, "ellipse1"), (Some("column1".into()), 1));
}

#[test]
fn text_clicked_in_the_selected_column_is_added_to_it() {
    let (_dir, mut s) = project();
    empty_column(&mut s);
    select(&mut s, "column1");
    s.take_outbound();
    click(&mut s, Tool::Text, 900.0, 500.0);
    s.handle(ClientMessage::EditorUpdate {
        source: "Hi".into(),
    });
    s.handle(ClientMessage::EditorCommit);
    assert_eq!(place_of(&s, "text1"), (Some("column1".into()), 0));
    assert!(echoes(&mut s).contains(&"column1.add(Text(\"Hi\"), 0)".to_string()));
}

#[test]
fn with_a_child_selected_the_click_inside_its_column_adds_a_sibling() {
    let (_dir, mut s) = project();
    run(
        &mut s,
        "column1",
        Direction::Column,
        24,
        true,
        &[None, None],
    );
    select(&mut s, "code11");
    click(&mut s, Tool::Rect, 150.0, 170.0);
    assert_eq!(place_of(&s, "rect1"), (Some("column1".into()), 1));
    // Outside the column it still goes on the slide.
    select(&mut s, "code11");
    click(&mut s, Tool::Rect, 1500.0, 900.0);
    assert_eq!(place_of(&s, "rect2").0, None);
}

#[test]
fn a_new_drawing_goes_into_the_selected_column_or_after_the_selected_child() {
    let (dir, mut s) = project();
    // No program will be found, so nothing starts.
    s.launcher_mut().search_path = Some(dir.path().join("no-programs").into_os_string());
    run(
        &mut s,
        "column1",
        Direction::Column,
        24,
        true,
        &[None, None],
    );
    let new = |s: &mut Session| {
        s.handle(ClientMessage::NewDrawing {
            name: None,
            w: 200.0,
            h: 100.0,
        })
    };
    select(&mut s, "code11");
    new(&mut s);
    assert_eq!(place_of(&s, "img1"), (Some("column1".into()), 1));
    select(&mut s, "column1");
    new(&mut s);
    assert_eq!(place_of(&s, "img2"), (Some("column1".into()), 3));
    s.handle(ClientMessage::Select { ids: vec![] });
    new(&mut s);
    assert_eq!(place_of(&s, "img3").0, None);
}
