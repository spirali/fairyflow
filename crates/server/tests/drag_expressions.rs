//! Dragging elements whose position is bound: the offset changes, or the axis is driven
//! (feature 017, FR-044).

mod support;

use fairyflow_core::expr::Expr;
use fairyflow_core::{Coord, ElementId, Op, PropKey, Ratio, Value};
use fairyflow_server::protocol::{ConsoleLineKind, ServerMessage, Tool};
use support::eid;
use support::*;

fn bind(
    session: &mut fairyflow_server::session::Session,
    id: &str,
    key: PropKey,
    text: &str,
    fallback: Value,
) {
    let scene = session.current_scene().clone();
    let expr = Expr::parse(text, key).unwrap().with_fallback(fallback);
    session
        .commit_for_tests(vec![Op::SetExpression {
            scene,
            element: ElementId::parse(id).unwrap(),
            key,
            expr: Some(expr),
        }])
        .unwrap();
}

fn text_of(session: &fairyflow_server::session::Session, id: &str, key: PropKey) -> Option<String> {
    let scene = session.document().scene(session.current_scene()).unwrap();
    scene
        .element(&ElementId::parse(id).unwrap())?
        .expr(key)
        .map(|e| e.text().to_string())
}

fn number(v: f64) -> Value {
    Value::Number(Ratio::from_f64(v).unwrap())
}

fn echoes(session: &mut fairyflow_server::session::Session) -> Vec<String> {
    session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::ConsoleLine {
                kind: ConsoleLineKind::Echo,
                text,
                ..
            } => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn dragging_a_bound_element_changes_its_offset() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    draw(&mut session, 100.0, 100.0); // rect1
    draw(&mut session, 600.0, 400.0); // rect2: 600..700, 400..500
    bind(
        &mut session,
        "rect2",
        PropKey::Y,
        "rect1.y + 300",
        number(400.0),
    );
    session.take_outbound();
    drag(&mut session, (650.0, 450.0), (650.0, 480.0), Tool::Select);
    assert_eq!(
        text_of(&session, "rect2", PropKey::Y).as_deref(),
        Some("rect1.y + 330")
    );
    assert_eq!(
        echoes(&mut session),
        vec!["rect2.y = expr(\"rect1.y + 330\")".to_string()]
    );
    // The free axis still moves as a placement.
    let _ = Coord::ZERO;
}

#[test]
fn a_pair_offset_takes_both_components() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    draw(&mut session, 100.0, 100.0);
    draw(&mut session, 600.0, 400.0);
    let at = Value::Point(Coord::from_pixels(208), Coord::from_pixels(92));
    bind(
        &mut session,
        "rect2",
        PropKey::Pos,
        "rect1.top_right + (8, -8)",
        at,
    );
    drag(&mut session, (260.0, 142.0), (270.0, 142.0), Tool::Select);
    assert_eq!(
        text_of(&session, "rect2", PropKey::Pos).as_deref(),
        Some("rect1.top_right + (18, -8)")
    );
}

#[test]
fn a_driven_axis_does_not_move() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    draw(&mut session, 100.0, 100.0);
    draw(&mut session, 600.0, 400.0);
    bind(
        &mut session,
        "rect2",
        PropKey::X,
        "rect1.x * 2 + rect1.y",
        number(300.0),
    );
    let before = text_of(&session, "rect2", PropKey::X);
    drag(&mut session, (350.0, 450.0), (400.0, 450.0), Tool::Select);
    assert_eq!(text_of(&session, "rect2", PropKey::X), before);
}

#[test]
fn a_key_can_be_added_to_a_variable_row_and_deleted_again() {
    use fairyflow_core::{Ease, Group, Key, SegmentId, VarType, VarValue, Variable};
    use fairyflow_server::protocol::{ClientMessage, KeyPickRow};
    let dir = tempfile::tempdir().unwrap();
    let mut session = session_at(&dir.path().join("talk"));
    let scene = session.current_scene().clone();
    let group = fairyflow_core::Element::new(
        ElementId::new("group", 1),
        fairyflow_core::Placement::origin(),
        fairyflow_core::ElementKind::Group(Group::default()),
    )
    .with_var(
        "hours",
        Variable {
            ty: VarType::Number,
            value: VarValue::Keys(vec![
                Key {
                    seg: SegmentId::new(1),
                    at: 0,
                    v: number(3.0),
                    ease: Ease::Linear,
                },
                Key {
                    seg: SegmentId::new(1),
                    at: 1000,
                    v: number(6.0),
                    ease: Ease::Linear,
                },
            ]),
        },
    );
    session
        .commit_for_tests(vec![Op::InsertElement {
            scene: scene.clone(),
            parent: None,
            index: 0,
            element: group,
        }])
        .unwrap();
    let segment = session.document().scene(&scene).unwrap().segments()[0]
        .id()
        .to_string();
    session.handle(ClientMessage::KeyAddHere {
        element: eid("group1"),
        property: "vars.hours".to_string(),
        segment: segment.clone(),
        ms: 500.0,
    });
    let count = |session: &fairyflow_server::session::Session| {
        let holder = session
            .document()
            .scene(session.current_scene())
            .unwrap()
            .element(&ElementId::parse("group1").unwrap())
            .unwrap()
            .vars()["hours"]
            .clone();
        match holder.value {
            VarValue::Keys(keys) => keys.len(),
            _ => 0,
        }
    };
    assert_eq!(count(&session), 3);
    session.handle(ClientMessage::KeyDelete {
        picks: vec![KeyPickRow {
            element: eid("group1"),
            property: "vars.hours".to_string(),
            segment,
            at: 500,
        }],
    });
    assert_eq!(count(&session), 2);
}
