//! The image tool places the chosen file by click or drag (FR-005, research R-05).

mod support;

use ff2_core::ElementKind;
use ff2_server::protocol::{ClientMessage, ServerMessage, Tool};
use ff2_server::session::Session;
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

fn press_image(s: &mut Session, x: f64, y: f64) {
    s.handle(ClientMessage::PointerDown {
        x,
        y,
        tool: Tool::Image,
        extend: false,
        keep_relation: false,
        snap: false,
        image: Some("assets/g.png".into()),
        tool_session: 0,
    });
}

fn release(s: &mut Session, x: f64, y: f64) {
    s.handle(ClientMessage::PointerUp {
        x,
        y,
        snap: false,
        constrain: false,
        alt: false,
    });
}

fn image_size(s: &Session) -> (f64, f64) {
    use ff2_core::eval::Measurer;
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
fn a_click_places_the_image_at_its_own_size() {
    let (_dir, mut s) = project();
    s.take_outbound();
    press_image(&mut s, 300.0, 200.0);
    release(&mut s, 300.0, 200.0);
    let out = s.take_outbound();
    assert_eq!(element_ids(&s), ["image1"]);
    assert_eq!(rect_position(&s, "image1"), (300.0, 200.0));
    let scene = s.document().scene(s.current_scene()).unwrap();
    let ElementKind::Image(image) = scene.elements()[0].kind() else {
        panic!("an image");
    };
    assert_eq!((image.w(), image.h()), (None, None));
    assert_eq!(last_echo(&out), "Image(\"assets/g.png\", x=300, y=200)");
    assert!(out.iter().any(|m| matches!(
        m,
        ServerMessage::ToolFinished {
            tool: Tool::Image,
            ..
        }
    )));
}

#[test]
fn a_drag_fits_the_box_keeping_the_aspect_ratio() {
    let (_dir, mut s) = project();
    let (w, h) = image_size(&s);
    // A box much wider than the image is tall: the height limits it.
    press_image(&mut s, 100.0, 100.0);
    for (x, y) in [(600.0, 120.0), (1100.0, 150.0)] {
        s.handle(ClientMessage::PointerMove {
            x,
            y,
            snap: false,
            constrain: false,
            alt: false,
        });
    }
    s.take_outbound();
    release(&mut s, 1100.0, 150.0);
    let echo = last_echo(&s.take_outbound());
    let scene = s.document().scene(s.current_scene()).unwrap();
    let ElementKind::Image(image) = scene.elements()[0].kind() else {
        panic!("an image");
    };
    let limited_by_height = 1000.0 / w > 50.0 / h;
    if limited_by_height {
        assert!(image.w().is_none());
        assert_eq!(image.h().unwrap().px().unwrap().to_f64(), 50.0);
        assert_eq!(echo, "Image(\"assets/g.png\", x=100, y=100, h=50)");
    } else {
        assert!(image.h().is_none());
        assert_eq!(image.w().unwrap().px().unwrap().to_f64(), 1000.0);
    }
}

#[test]
fn a_locked_image_tool_places_again_on_each_click() {
    let (_dir, mut s) = project();
    for x in [100.0, 400.0, 700.0] {
        press_image(&mut s, x, 100.0);
        release(&mut s, x, 100.0);
    }
    assert_eq!(element_ids(&s), ["image1", "image2", "image3"]);
}

#[test]
fn without_a_chosen_image_nothing_happens() {
    let (_dir, mut s) = project();
    s.take_outbound();
    down(&mut s, 100.0, 100.0, Tool::Image, false);
    assert!(!refusals(&mut s).is_empty());
    assert!(element_ids(&s).is_empty());
}
