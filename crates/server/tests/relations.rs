//! A target and whatever depends on it change in the same frame.

mod support;

use ff2_core::{
    Anchor, Color, Coord, Element, ElementId, ElementKind, Op, Placement, Rect, Reference, Relative,
};
use ff2_server::session::Session;
use support::session_at;

fn px(value: i32) -> Coord {
    Coord::from_pixels(value)
}

fn rect(number: u64, placement: Placement) -> Element {
    Element::new(
        ElementId::new("rect", number),
        placement,
        ElementKind::Rect(Rect::new(
            (px(100), px(100)),
            Color::from_rgba8(150, 138, 224, 255),
            None,
            Coord::ZERO,
        )),
    )
}

fn relation_to(number: u64) -> Placement {
    Placement::Relative(Relative {
        own_anchor: Anchor::Left,
        reference: Reference::Element {
            id: ElementId::new("rect", number),
            part: None,
        },
        anchor: Anchor::Right,
        dx: px(600),
        dy: Coord::ZERO,
        held: None,
    })
}

fn insert(session: &mut Session, index: usize, element: Element) {
    let op = Op::InsertElement {
        scene: session.current_scene().clone(),
        parent: None,
        index,
        element,
    };
    session.commit_for_tests(vec![op]).unwrap();
}

#[test]
fn a_dependent_far_from_its_target_is_redrawn_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(dir.path());
    insert(&mut session, 0, rect(1, Placement::at(px(0), px(0))));
    insert(&mut session, 1, rect(2, relation_to(1)));
    let first = session.next_render().expect("a first frame");
    session.handle(ff2_server::protocol::ClientMessage::FrameAck { seq: first.seq });

    let move_target = Op::SetPlacement {
        scene: session.current_scene().clone(),
        id: ElementId::new("rect", 1),
        placement: Placement::at(px(50), px(0)),
    };
    session.commit_for_tests(vec![move_target]).unwrap();
    let job = session.next_render().expect("a frame for the change");

    let moved = job.resolved.bounds_of(&ElementId::new("rect", 2)).unwrap();
    assert_eq!(moved.x, 750.0);
    let regions = job.regions.expect("a partial frame");
    // At 960 pixels wide, the target is near the left and the dependent far to
    // the right, so together the rectangles must reach both.
    let left = regions.iter().map(|r| r.x).min().unwrap();
    let right = regions.iter().map(|r| r.x + r.width).max().unwrap();
    assert!(left <= 3);
    assert!(right >= 425);
}
