//! The image tool places the chosen file at once, at its own size (FR-005).

mod support;

use fairyflow_core::{Coord, Direction, Element, ElementKind, Group, Op, Placement, Ratio};
use fairyflow_server::protocol::{ClientMessage, ServerMessage};
use fairyflow_server::session::Session;
use std::fs;
use std::path::PathBuf;
use support::*;

fn project() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let session = session_at(&root);
    fs::create_dir_all(root.join("assets")).unwrap();
    let fixture =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/content/gradient.png");
    fs::copy(fixture, root.join("assets/g.png")).unwrap();
    (dir, session)
}

fn place(s: &mut Session) {
    s.handle(ClientMessage::PlaceImage {
        path: "assets/g.png".into(),
    });
}

fn image_size(s: &Session) -> (f64, f64) {
    use fairyflow_core::eval::Measurer;
    s.render_context().image_size("assets/g.png").unwrap()
}

fn last_echo(out: &[ServerMessage]) -> String {
    out.iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::ConsoleLine { text, .. } => Some(text.clone()),
            _ => None,
        })
        .unwrap()
}

#[test]
fn choosing_an_image_places_it_centered_at_its_own_size() {
    let (_dir, mut s) = project();
    let (w, h) = image_size(&s);
    s.take_outbound();
    place(&mut s);
    let out = s.take_outbound();
    assert_eq!(element_ids(&s), ["img1"]);
    let (x, y) = (((1920.0 - w) / 2.0).round(), ((1080.0 - h) / 2.0).round());
    assert_eq!(rect_position(&s, "img1"), (x, y));
    let scene = s.document().scene(s.current_scene()).unwrap();
    let ElementKind::Image(image) = scene.elements()[0].kind() else {
        panic!("an image");
    };
    assert_eq!((image.w(), image.h()), (None, None));
    assert_eq!(
        last_echo(&out),
        format!("Image(\"assets/g.png\", x={x}, y={y})")
    );
    assert_eq!(s.selection(), [eid("img1")]);
}

#[test]
fn an_image_goes_into_the_selected_column() {
    let (_dir, mut s) = project();
    let scene = s.current_scene().clone();
    s.commit_for_tests(vec![Op::InsertElement {
        scene,
        parent: None,
        index: 0,
        element: Element::new(
            eid("column1"),
            Placement::at(Coord::from_pixels(100), Coord::from_pixels(100)),
            ElementKind::Group(Group::run(
                Direction::Column,
                Ratio::ZERO,
                Coord::ZERO,
                true,
            )),
        ),
    }])
    .unwrap();
    s.handle(ClientMessage::Select {
        ids: vec![eid("column1")],
    });
    s.take_outbound();
    place(&mut s);
    let out = s.take_outbound();
    let scene = s.document().scene(s.current_scene()).unwrap();
    let column = scene.element(&eid("column1")).unwrap();
    assert_eq!(column.children().len(), 1);
    assert_eq!(column.children()[0].id(), &eid("img1"));
    assert_eq!(last_echo(&out), "column1.add(Image(\"assets/g.png\"), 0)");
}

#[test]
fn an_unreadable_image_is_refused() {
    let (_dir, mut s) = project();
    s.take_outbound();
    s.handle(ClientMessage::PlaceImage {
        path: "assets/missing.png".into(),
    });
    assert!(!refusals(&mut s).is_empty());
    assert!(element_ids(&s).is_empty());
}
