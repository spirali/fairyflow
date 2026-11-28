//! Steps and progress in a document of several scenes (feature 022).

mod support;

use fairyflow_core::{
    Coord, Element, ElementId, ElementKind, Op, Placement, ResolvedKind, Segment, SegmentId, Text,
    TextStyle,
};
use fairyflow_server::protocol::ClientMessage;
use support::*;

fn shown(session: &fairyflow_server::session::Session) -> String {
    match &session
        .resolved_for_tests()
        .get(&ElementId::new("text", 1))
        .unwrap()
        .kind
    {
        ResolvedKind::Text { text } => text.markup().to_string(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_text_reading_the_decks_steps_follows_a_cue_added_in_another_scene() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session_at(&dir.path().join("talk"));
    let first = s.current_scene().clone();
    s.commit_for_tests(vec![Op::InsertElement {
        scene: first.clone(),
        parent: None,
        index: 0,
        element: Element::new(
            ElementId::new("text", 1),
            Placement::at(Coord::from_pixels(10), Coord::from_pixels(10)),
            ElementKind::Text(Text::new(
                "{deck.step + 1} of {deck.steps} in {deck.scenes}",
                TextStyle::default(),
            )),
        ),
    }])
    .unwrap();
    assert_eq!(shown(&s), "1 of 1 in 1");

    s.handle(ClientMessage::AddScene);
    let second = s.current_scene().clone();
    assert_ne!(first, second);
    s.handle(ClientMessage::OpenScene {
        id: first.to_string(),
    });
    assert_eq!(shown(&s), "1 of 2 in 2", "a scene of one step was added");

    // A cue in the other scene is a step of the presentation.
    s.commit_for_tests(vec![Op::InsertSegment {
        scene: second,
        index: 0,
        segment: Segment::new(SegmentId::new(900), Some("more".to_string())),
    }])
    .unwrap();
    assert_eq!(shown(&s), "1 of 3 in 2");
}
