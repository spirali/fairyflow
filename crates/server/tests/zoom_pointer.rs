//! Pointer editing on a zoomed slide (feature 036, research R-07): what is made or moved lands
//! under the pointer. The slide camera is 2× about (600, 400), so a content point p is drawn
//! at (960, 540) + 2·(p − (600, 400)).

mod support;

use fairyflow_core::{
    Color, Coord, Element, ElementId, ElementKind, NullMeasurer, Op, Placement, Ratio, Rect,
    SceneCamera, evaluate,
};
use fairyflow_server::protocol::{ClientMessage, Tool};
use fairyflow_server::session::Session;
use support::*;

fn px(v: i32) -> Coord {
    Coord::from_pixels(v)
}

/// Where a content point is drawn.
fn drawn(x: f64, y: f64) -> (f64, f64) {
    (960.0 + 2.0 * (x - 600.0), 540.0 + 2.0 * (y - 400.0))
}

fn zoomed() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    let scene = session.current_scene().clone();
    session
        .commit_for_tests(vec![Op::SetSceneCamera {
            scene,
            camera: SceneCamera {
                zoom: Ratio::from_f64(2.0).unwrap(),
                focus: Some((px(600), px(400))),
                ..Default::default()
            },
        }])
        .unwrap();
    (dir, session)
}

/// A 100×50 rectangle at (400, 300) in content coordinates: drawn at (560, 340), 200×100.
fn add_rect(session: &mut Session) {
    let scene = session.current_scene().clone();
    session
        .commit_for_tests(vec![Op::InsertElement {
            scene,
            parent: None,
            index: 0,
            element: Element::new(
                ElementId::new("rect", 1),
                Placement::at(px(400), px(300)),
                ElementKind::Rect(Rect::new(
                    (px(100), px(50)),
                    Color::from_rgba8(1, 2, 3, 255),
                    None,
                    Coord::ZERO,
                )),
            ),
        }])
        .unwrap();
}

fn size(session: &Session, id: &str) -> (f64, f64) {
    let scene = session.document().scene(session.current_scene()).unwrap();
    match scene.element(&eid(id)).unwrap().kind() {
        ElementKind::Rect(rect) => (rect.w().to_f64(), rect.h().to_f64()),
        other => panic!("{id} is a {}", other.name()),
    }
}

fn close(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 0.6 && (a.1 - b.1).abs() < 0.6
}

#[test]
fn a_rectangle_drawn_on_a_zoomed_slide_is_under_the_pointer() {
    let (_dir, mut s) = zoomed();
    drag(&mut s, drawn(370.0, 280.0), drawn(470.0, 380.0), Tool::Rect);
    let at = rect_position(&s, "rect1");
    assert!(close(at, (370.0, 280.0)), "{at:?}");
    let wh = size(&s, "rect1");
    assert!(close(wh, (100.0, 100.0)), "{wh:?}");
}

#[test]
fn dragging_an_element_follows_the_pointer() {
    let (_dir, mut s) = zoomed();
    add_rect(&mut s);
    // 100 drawn pixels right and 20 down are 50 and 10 in content coordinates.
    drag(&mut s, (600.0, 380.0), (700.0, 400.0), Tool::Select);
    let at = rect_position(&s, "rect1");
    assert!(close(at, (450.0, 310.0)), "{at:?}");
}

#[test]
fn resizing_follows_the_pointer() {
    let (_dir, mut s) = zoomed();
    add_rect(&mut s);
    s.handle(ClientMessage::Select {
        ids: vec![eid("rect1")],
    });
    // The bottom-right handle is drawn at (760, 440); dragged 100 right and 40 down.
    drag(&mut s, (760.0, 440.0), (860.0, 480.0), Tool::Select);
    let wh = size(&s, "rect1");
    assert!(close(wh, (150.0, 70.0)), "{wh:?}");
    assert!(close(rect_position(&s, "rect1"), (400.0, 300.0)));
}

/// The drawn points of a path's nodes, by evaluating it.
fn drawn_nodes(session: &Session, id: &str) -> Vec<(f64, f64)> {
    let scene = session.document().scene(session.current_scene()).unwrap();
    let resolved = evaluate(scene, session.document().settings(), 0, 0.0, &NullMeasurer);
    let element = resolved.get(&eid(id)).unwrap();
    let fairyflow_core::ResolvedKind::Path { segments, .. } = &element.kind else {
        panic!("{id} is not a path");
    };
    let mut points: Vec<kurbo::Point> = segments.first().map(|s| vec![s.p0]).unwrap_or_default();
    points.extend(segments.iter().map(|s| s.p3));
    points
        .into_iter()
        .map(|p| element.transform.apply(p.x, p.y))
        .collect()
}

#[test]
fn the_pen_puts_nodes_under_the_pointer() {
    let (_dir, mut s) = zoomed();
    for point in [(300.0, 300.0), (700.0, 300.0), (500.0, 600.0)] {
        drag(&mut s, point, point, Tool::Pen);
    }
    s.handle(ClientMessage::PenFinish { close: false });
    let nodes = drawn_nodes(&s, "path1");
    assert_eq!(nodes.len(), 3, "{nodes:?}");
    for (node, expected) in nodes
        .iter()
        .zip([(300.0, 300.0), (700.0, 300.0), (500.0, 600.0)])
    {
        assert!(close(*node, expected), "{nodes:?}");
    }
}

#[test]
fn the_node_tool_moves_a_node_under_the_pointer() {
    let (_dir, mut s) = zoomed();
    for point in [(300.0, 300.0), (700.0, 300.0), (500.0, 600.0)] {
        drag(&mut s, point, point, Tool::Pen);
    }
    s.handle(ClientMessage::PenFinish { close: false });
    s.handle(ClientMessage::Select {
        ids: vec![eid("path1")],
    });
    drag(&mut s, (500.0, 600.0), (500.0, 600.0), Tool::Node);
    drag(&mut s, (500.0, 600.0), (560.0, 700.0), Tool::Node);
    let nodes = drawn_nodes(&s, "path1");
    assert!(close(nodes[2], (560.0, 700.0)), "{nodes:?}");
    assert!(close(nodes[0], (300.0, 300.0)), "{nodes:?}");
}
