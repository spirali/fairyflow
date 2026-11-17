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

fn placement_of(session: &Session, number: u64) -> Placement {
    let scene = session.document().scene(session.current_scene()).unwrap();
    scene
        .element(&ElementId::new("rect", number))
        .unwrap()
        .placement()
        .clone()
}

#[test]
fn dragging_a_dependent_keeps_its_relation() {
    use ff2_server::protocol::Tool;
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(dir.path());
    insert(&mut session, 0, rect(1, Placement::at(px(0), px(0))));
    insert(&mut session, 1, rect(2, relation_to(1)));

    // Dragging rect2 changes only its offset.
    support::drag(&mut session, (750.0, 50.0), (770.0, 80.0), Tool::Select);
    let Placement::Relative(relative) = placement_of(&session, 2) else {
        panic!("the drag replaced the relation");
    };
    assert_eq!((relative.dx, relative.dy), (px(620), px(30)));

    // Moving rect1 afterwards still moves rect2.
    support::drag(&mut session, (50.0, 50.0), (150.0, 50.0), Tool::Select);
    assert!(matches!(placement_of(&session, 2), Placement::Relative(_)));
    let job = loop {
        let job = session.next_render().expect("a frame");
        session.handle(ff2_server::protocol::ClientMessage::FrameAck { seq: job.seq });
        if session.next_render().is_none() {
            break job;
        }
    };
    let followed = job.resolved.bounds_of(&ElementId::new("rect", 2)).unwrap();
    assert_eq!((followed.x, followed.y), (820.0, 30.0));
}

fn shown_relations(session: &mut Session) -> Vec<ff2_server::protocol::OverlayRelation> {
    use ff2_server::protocol::{ClientMessage, ServerMessage};
    while let Some(job) = session.next_render() {
        session.handle(ClientMessage::FrameAck { seq: job.seq });
    }
    session
        .take_outbound()
        .into_iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::Geometry { overlay, .. } => Some(overlay),
            _ => None,
        })
        .flatten()
        .map(|o| o.relations)
        .unwrap_or_default()
}

#[test]
fn a_selected_dependent_shows_its_relation_and_its_target_its_followers() {
    use ff2_server::protocol::ClientMessage;
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(dir.path());
    insert(&mut session, 0, rect(1, Placement::at(px(0), px(0))));
    insert(&mut session, 1, rect(2, relation_to(1)));

    session.handle(ClientMessage::Select {
        ids: vec!["rect2".to_string()],
    });
    let shown = shown_relations(&mut session);
    assert_eq!(shown.len(), 1);
    let line = &shown[0];
    assert_eq!((line.id.as_str(), line.follower), ("rect2", false));
    // From rect1's right to rect2's left: the line is the offset.
    assert_eq!((line.from, line.to), ([100.0, 50.0], [700.0, 50.0]));
    assert_eq!(line.target.as_ref().map(|t| t.id.as_str()), Some("rect1"));
    assert_eq!(line.label, "rect1.right + (600, 0)");

    session.handle(ClientMessage::Select {
        ids: vec!["rect1".to_string()],
    });
    let shown = shown_relations(&mut session);
    assert_eq!(shown.len(), 1);
    assert_eq!((shown[0].id.as_str(), shown[0].follower), ("rect2", true));
}

#[test]
fn while_dragging_a_dependent_its_link_stays_on_the_target() {
    use ff2_server::protocol::{ClientMessage, Tool};
    for record in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut session = session_at(dir.path());
        insert(&mut session, 0, rect(1, Placement::at(px(0), px(0))));
        insert(&mut session, 1, rect(2, relation_to(1)));
        session.handle(ClientMessage::SetRecord { on: record });
        support::down(&mut session, 750.0, 50.0, Tool::Select, false);
        for (x, y) in [(760.0, 60.0), (800.0, 120.0)] {
            session.handle(ClientMessage::PointerMove {
                x,
                y,
                snap: false,
                constrain: false,
                alt: false,
            });
            let shown = shown_relations(&mut session);
            // From rect1's right, wherever rect2 is dragged.
            assert_eq!(shown[0].from, [100.0, 50.0], "record {record}");
            assert_eq!(
                shown[0].to,
                [700.0 + x - 750.0, 50.0 + y - 50.0],
                "record {record}"
            );
        }
    }
}
