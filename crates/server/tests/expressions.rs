//! Expressions in the editor: the panel shows them, fields are checked as they are typed, and
//! the canvas draws what the selection reads (feature 017, US1).

mod support;

use fairyflow_server::protocol::{ClientMessage, PanelView, ServerMessage};
use fairyflow_server::session::Session;
use std::fs;
use support::*;

const RECT: &str =
    r##""kind": "rect", "w": 100, "h": 40, "fill": "#112233ff", "corner_radius": 0"##;

/// A project with `title` at the top and `label` bound to it, opened in a new session.
fn project() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let id = session_at(&root).current_scene().to_string();
    let scene = format!(
        r#"{{ "schema_version": 9, "id": "{id}", "elements": [
            {{ "id": "rect1", "name": "title", "x": 100, "y": 100, {RECT} }},
            {{ "id": "rect2", "name": "label", "x": 100, "y": 0, {RECT},
               "exprs": {{ "y": {{ "=": "title.y + 50", "fallback": 150 }} }} }},
            {{ "id": "rect3", "name": "broken", "x": 100, "y": 0, {RECT},
               "exprs": {{ "y": {{ "=": "nosuch.y", "fallback": 7 }} }} }}
        ] }}"#
    );
    fs::write(root.join("scenes/scene-1.json"), scene).unwrap();
    let session = session_at(&root);
    (dir, session)
}

fn view_of(session: &mut Session, id: &str) -> PanelView {
    session.handle(ClientMessage::Select { ids: Vec::new() });
    session.take_outbound();
    session.handle(ClientMessage::Select {
        ids: vec![id.to_string()],
    });
    session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Properties { view } => Some(*view),
            _ => None,
        })
        .last()
        .expect("a properties message")
}

#[test]
fn a_bound_row_shows_its_expression_and_a_failing_one_says_why() {
    let (_dir, mut session) = project();
    let view = view_of(&mut session, "rect2");
    let rows = &view.single.unwrap().rows;
    let y = rows.iter().find(|r| r.member == "y").unwrap();
    let binding = y.binding.as_ref().expect("y is bound");
    assert_eq!(
        (binding.key.as_str(), binding.text.as_str()),
        ("y", "title.y + 50")
    );
    assert_eq!(binding.error, None);
    assert!(
        rows.iter()
            .find(|r| r.member == "x")
            .unwrap()
            .binding
            .is_none()
    );

    let view = view_of(&mut session, "rect3");
    let y = view
        .single
        .unwrap()
        .rows
        .into_iter()
        .find(|r| r.member == "y")
        .unwrap();
    let error = y.binding.unwrap().error.expect("the name does not resolve");
    assert!(error.contains("nosuch"), "{error}");
}

fn check(session: &mut Session, id: &str, key: &str, text: &str) -> Option<(u32, u32, bool)> {
    session.take_outbound();
    session.handle(ClientMessage::CheckExpression {
        request: 5,
        id: id.to_string(),
        key: key.to_string(),
        text: text.to_string(),
        others: Vec::new(),
    });
    session
        .take_outbound()
        .into_iter()
        .find_map(|m| match m {
            ServerMessage::ExpressionChecked {
                request: 5, error, ..
            } => Some(error.map(|e| (e.start, e.end, e.unknown_name))),
            _ => None,
        })
        .expect("an answer")
}

#[test]
fn typed_expressions_are_checked_with_positions() {
    let (_dir, mut session) = project();
    assert_eq!(check(&mut session, "rect2", "y", "title.y + 50"), None);
    assert_eq!(
        check(&mut session, "rect2", "y", "title.y +"),
        Some((9, 9, false))
    );
    assert_eq!(
        check(&mut session, "rect2", "y", "nosuch.y"),
        Some((0, 6, true))
    );
    let (_, _, unknown) = check(&mut session, "rect2", "y", "title.center").unwrap();
    assert!(!unknown, "a type problem is not an unknown name");
}

#[test]
fn the_overlay_draws_what_the_selection_reads_and_what_reads_it() {
    let (_dir, mut session) = project();
    for (selected, other, follower) in [("rect2", "rect1", false), ("rect1", "rect2", true)] {
        session.handle(ClientMessage::Select {
            ids: vec![selected.to_string()],
        });
        while let Some(job) = session.next_render() {
            session.handle(ClientMessage::FrameAck { seq: job.seq });
        }
        let overlay = session
            .take_outbound()
            .into_iter()
            .rev()
            .find_map(|m| match m {
                ServerMessage::Geometry { overlay, .. } => overlay,
                _ => None,
            })
            .expect("an overlay");
        let line = overlay
            .relations
            .iter()
            .find(|r| r.target.as_ref().is_some_and(|t| t.id == other) || r.id == other)
            .unwrap_or_else(|| panic!("a line for {selected}: {:?}", overlay.relations));
        assert_eq!(line.follower, follower);
        assert!(line.label.contains("title.y + 50"), "{}", line.label);
    }
}

/// `a` is 200 wide; `b` and `c` are bound to half of it, `d` is a plain 100, `e` is bound to a
/// quarter of it, and `f` reads a name that does not exist.
fn widths() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let id = session_at(&root).current_scene().to_string();
    let rect = |n: u32, name: &str, w: u32, expr: Option<(&str, u32)>| {
        let exprs = expr.map_or(String::new(), |(text, fallback)| {
            format!(r#", "exprs": {{ "w": {{ "=": "{text}", "fallback": {fallback} }} }}"#)
        });
        format!(
            r##"{{ "id": "rect{n}", "name": "{name}", "x": 10, "y": {n}0, "kind": "rect", "w": {w}, "h": 40, "fill": "#112233ff", "corner_radius": 0{exprs} }}"##
        )
    };
    let elements = [
        rect(1, "a", 200, None),
        rect(2, "b", 100, Some(("a.w / 2", 100))),
        rect(3, "c", 100, Some(("a.w / 2", 100))),
        rect(4, "d", 100, None),
        rect(5, "e", 50, Some(("a.w / 4", 50))),
        rect(6, "f", 100, Some(("nosuch.w", 100))),
    ]
    .join(",");
    let scene = format!(r#"{{ "schema_version": 9, "id": "{id}", "elements": [ {elements} ] }}"#);
    fs::write(root.join("scenes/scene-1.json"), scene).unwrap();
    let session = session_at(&root);
    (dir, session)
}

fn multi_view(session: &mut Session, ids: &[&str]) -> fairyflow_server::protocol::PropertyRow {
    session.handle(ClientMessage::Select { ids: Vec::new() });
    session.take_outbound();
    session.handle(ClientMessage::Select {
        ids: ids.iter().map(|i| i.to_string()).collect(),
    });
    let view = session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Properties { view } => Some(*view),
            _ => None,
        })
        .last()
        .expect("a properties message");
    view.multi
        .unwrap()
        .rows
        .into_iter()
        .find(|r| r.member == "w")
        .expect("a w row")
}

#[test]
fn a_bound_row_has_a_source_and_names_the_element_it_reads() {
    use fairyflow_server::protocol::RowSource;
    let (_dir, mut session) = widths();
    let view = view_of(&mut session, "rect2");
    let rows = view.single.unwrap().rows;
    let w = rows.iter().find(|r| r.member == "w").unwrap();
    assert_eq!(w.source, RowSource::Bound);
    assert!(w.any_bound);
    assert_eq!(w.binding.as_ref().unwrap().source.as_deref(), Some("rect1"));
    let view = view_of(&mut session, "rect6");
    let rows = view.single.unwrap().rows;
    let w = rows.iter().find(|r| r.member == "w").unwrap();
    assert_eq!(w.source, RowSource::BoundError);
}

#[test]
fn a_selection_of_bound_rows_shows_a_value_only_when_they_agree() {
    use fairyflow_server::protocol::RowSource;
    let (_dir, mut session) = widths();
    let both = multi_view(&mut session, &["rect2", "rect3"]);
    assert_eq!(both.source, RowSource::Bound);
    assert_eq!(both.bound_value.as_deref(), Some("100"));
    assert!(both.binding.is_some());
    let differ = multi_view(&mut session, &["rect2", "rect5"]);
    assert_eq!(differ.bound_value, None);
    let half = multi_view(&mut session, &["rect2", "rect4"]);
    assert_eq!(half.binding, None);
    assert!(half.any_bound);
    assert_eq!(half.source, RowSource::Mixed);
    assert_eq!(half.sources, vec![RowSource::Static, RowSource::Bound]);
}

#[test]
fn a_typed_expression_comes_back_with_its_value_at_the_playhead() {
    let (_dir, mut session) = widths();
    let value = |session: &mut Session, id: &str, text: &str, others: &[&str]| {
        session.take_outbound();
        session.handle(ClientMessage::CheckExpression {
            request: 9,
            id: id.to_string(),
            key: "w".to_string(),
            text: text.to_string(),
            others: others.iter().map(|o| o.to_string()).collect(),
        });
        session
            .take_outbound()
            .into_iter()
            .find_map(|m| match m {
                ServerMessage::ExpressionChecked {
                    request: 9,
                    error,
                    value,
                } => Some((error.is_some(), value)),
                _ => None,
            })
            .expect("an answer")
    };
    assert_eq!(
        value(&mut session, "rect4", "a.w / 2", &[]),
        (false, Some("100".to_string()))
    );
    // The document is untouched: rect4 still has no expression.
    assert!(
        view_of(&mut session, "rect4")
            .single
            .unwrap()
            .rows
            .iter()
            .all(|r| r.binding.is_none())
    );
    assert_eq!(value(&mut session, "rect4", "nosuch.w", &[]), (true, None));
    // Another target reads something else, so the result differs between targets.
    assert_eq!(
        value(&mut session, "rect4", "self.y", &["rect5"]),
        (false, Some("mixed".to_string()))
    );
}

// ----- The bind-time gate for Python functions (feature 021) -----

mod gate {
    use super::*;
    use fairyflow_core::expr::{EvalValue, Problem};
    use fairyflow_core::{CallSite, Calls, Expr, Moment, Op, PropKey, Reader};
    use std::sync::Arc;

    type Rule = dyn Fn(&str, &[EvalValue], Moment) -> Result<EvalValue, Problem> + Send + Sync;

    /// A host whose functions are one closure.
    struct Rules(Box<Rule>);

    impl Calls for Rules {
        fn call(
            &self,
            _: &CallSite,
            name: &str,
            args: &[EvalValue],
            moment: Moment,
            _: &mut dyn Reader,
        ) -> Result<EvalValue, Problem> {
            (self.0)(name, args, moment)
        }
        fn has(&self, _: &str) -> bool {
            true
        }
    }

    fn bind_call(session: &mut Session, text: &str) -> Result<(), fairyflow_core::OpError> {
        let scene = session.current_scene().clone();
        let expr = Expr::parse(text, PropKey::Y).unwrap();
        session.commit_for_tests(vec![Op::SetExpression {
            scene,
            element: fairyflow_core::ElementId::parse("rect1").unwrap(),
            key: PropKey::Y,
            expr: Some(expr),
        }])
    }

    fn y_text(session: &Session) -> Option<String> {
        session
            .document()
            .scene(session.current_scene())
            .unwrap()
            .element(&fairyflow_core::ElementId::parse("rect1").unwrap())
            .unwrap()
            .expr(PropKey::Y)
            .map(|e| e.text().to_string())
    }

    #[test]
    fn a_function_that_fails_at_the_playhead_refuses_the_binding() {
        let (_dir, mut session) = project();
        session.set_calls(Arc::new(Rules(Box::new(|_, _, _| {
            Err(Problem::Function("boom".to_string()))
        }))));
        let error = bind_call(&mut session, "wave(1)").unwrap_err();
        assert!(error.to_string().contains("title.y: boom"), "{error}");
        assert_eq!(y_text(&session), None);
        assert!(!session.can_undo(), "a refusal leaves no undo step");
    }

    #[test]
    fn a_function_that_works_is_accepted() {
        let (_dir, mut session) = project();
        session.set_calls(Arc::new(Rules(Box::new(|_, _, _| {
            Ok(EvalValue::Number(42.0))
        }))));
        bind_call(&mut session, "wave(1)").unwrap();
        assert_eq!(y_text(&session).as_deref(), Some("wave(1)"));
    }

    #[test]
    fn a_failure_in_a_later_segment_is_accepted_now_and_shown_when_the_playhead_gets_there() {
        let (_dir, mut session) = project();
        session.set_calls(Arc::new(Rules(Box::new(|_, _, moment| {
            if moment.segment > 0 {
                Err(Problem::Function("late".to_string()))
            } else {
                Ok(EvalValue::Number(42.0))
            }
        }))));
        bind_call(&mut session, "wave(1)").unwrap();
        // A cue makes a second segment, where the function fails.
        session.handle(ClientMessage::AddCue);
        let second = session
            .document()
            .scene(session.current_scene())
            .unwrap()
            .segments()[1]
            .id()
            .to_string();
        session.handle(ClientMessage::Seek {
            segment: second,
            ms: 0.0,
        });
        let view = view_of(&mut session, "rect1");
        let rows = &view.single.unwrap().rows;
        let y = rows.iter().find(|r| r.member == "y").unwrap();
        assert_eq!(y.binding.as_ref().unwrap().error.as_deref(), Some("late"));
    }

    #[test]
    fn a_function_that_reads_its_own_elements_bottom_is_refused_as_a_cycle() {
        let (_dir, mut session) = project();
        session.set_calls(Arc::new(Rules(Box::new(|_, _, _| {
            Ok(EvalValue::Number(0.0))
        }))));
        // A host that reads through the reader.
        struct Reads;
        impl Calls for Reads {
            fn call(
                &self,
                _: &CallSite,
                _: &str,
                args: &[EvalValue],
                _: Moment,
                reader: &mut dyn Reader,
            ) -> Result<EvalValue, Problem> {
                match args {
                    [EvalValue::Element(index)] => reader.member(*index, "bottom", &[]),
                    _ => Err(Problem::Function("one element".into())),
                }
            }
            fn has(&self, _: &str) -> bool {
                true
            }
        }
        session.set_calls(Arc::new(Reads));
        let error = bind_call(&mut session, "f(title)").unwrap_err();
        assert!(error.to_string().contains("depends on itself"), "{error}");
        assert_eq!(y_text(&session), None);
        assert!(!session.can_undo());
    }
}
