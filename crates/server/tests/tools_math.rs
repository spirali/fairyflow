//! The math tool and its source editor, and the gate that keeps formulas which do not typeset
//! out of the document (feature 031, research R-10).

mod support;

use fairyflow_core::component::{GenerateError, Generators, Inputs, Output, ParamArg, ParamSpec};
use fairyflow_core::model::{Component, Param};
use fairyflow_core::{
    Coord, Element, ElementId, ElementKind, Math, Op, OpError, Placement, Scene, SceneId, Value,
    VarType,
};
use fairyflow_server::console::{CommandStatus, ConsoleReply};
use fairyflow_server::protocol::{ClientMessage, NoticeLevel, ServerMessage, Tool};
use fairyflow_server::session::Session;
use std::sync::Arc;
use support::code::command_result;
use support::*;

const BROKEN: &str = "x + foo(3)";

fn project() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let session = session_at(&dir.path().join("talk"));
    (dir, session)
}

fn click_math(session: &mut Session, x: f64, y: f64) {
    down(session, x, y, Tool::Math, false);
    session.handle(ClientMessage::PointerUp {
        x,
        y,
        snap: false,
        constrain: false,
        alt: false,
    });
}

fn typed(session: &mut Session, source: &str) {
    session.handle(ClientMessage::EditorUpdate {
        source: source.to_string(),
    });
}

fn echoes(out: &[ServerMessage]) -> Vec<String> {
    out.iter()
        .filter_map(|m| match m {
            ServerMessage::ConsoleLine { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn source_of(session: &Session, id: &str) -> String {
    let scene = session.document().scene(session.current_scene()).unwrap();
    let found = scene.element(&eid(id)).unwrap();
    found.kind().source().unwrap().to_string()
}

fn shown_source(session: &Session) -> String {
    let scene = session.displayed_scene_for_tests();
    scene.elements()[0].kind().source().unwrap().to_string()
}

#[test]
fn the_math_tool_previews_and_commits_one_step_with_one_echo() {
    let (_dir, mut s) = project();
    s.take_outbound();
    click_math(&mut s, 120.0, 80.0);
    let out = s.take_outbound();
    assert!(out.iter().any(|m| matches!(m,
        ServerMessage::EditorOpened { pending: true, kind, source, .. }
            if kind == "math" && source.is_empty())));
    typed(&mut s, "a \\ b");
    assert_eq!(shown_source(&s), "a \\ b");
    assert!(
        element_ids(&s).is_empty() && !s.can_undo(),
        "typing only previews"
    );
    s.take_outbound();
    s.handle(ClientMessage::EditorCommit);
    let out = s.take_outbound();
    assert_eq!(element_ids(&s), ["math1"]);
    // A Typst line break is escaped for Python.
    assert_eq!(echoes(&out), [r#"Math("a \\ b", x=120, y=80)"#]);
    assert!(out.iter().any(|m| matches!(m,
        ServerMessage::ToolFinished { id, tool: Tool::Math, .. } if id == "math1")));
    s.handle(ClientMessage::Undo);
    assert!(element_ids(&s).is_empty() && !s.can_undo(), "one step");
}

#[test]
fn closing_an_empty_formula_creates_nothing() {
    let (_dir, mut s) = project();
    click_math(&mut s, 120.0, 80.0);
    typed(&mut s, "x");
    typed(&mut s, "");
    s.handle(ClientMessage::EditorCommit);
    assert!(element_ids(&s).is_empty() && !s.can_undo());
}

#[test]
fn an_error_is_underlined_and_the_last_valid_source_is_kept() {
    let (_dir, mut s) = project();
    click_math(&mut s, 120.0, 80.0);
    typed(&mut s, "x");
    s.handle(ClientMessage::EditorCommit);
    s.take_outbound();
    // The tool on a formula edits it.
    click_math(&mut s, 125.0, 90.0);
    assert!(s.take_outbound().iter().any(|m| matches!(m,
        ServerMessage::EditorOpened { pending: false, id, .. } if id == "math1")));
    typed(&mut s, "y");
    s.take_outbound();
    // Two UTF-16 units come before the name, for the one character outside the BMP.
    typed(&mut s, "𝛼 + foo(3)");
    let problem = s.take_outbound().into_iter().find_map(|m| match m {
        ServerMessage::EditorError { problem } => problem,
        _ => None,
    });
    let problem = problem.expect("a problem to underline");
    assert_eq!((problem.from, problem.to), (5, 8));
    assert_eq!(problem.message, "line 1, column 5: unknown variable: foo");
    assert_eq!(shown_source(&s), "y");
    s.handle(ClientMessage::EditorCommit);
    let out = s.take_outbound();
    assert_eq!(echoes(&out), [r#"math1.source = "y""#]);
    assert!(out.iter().any(|m| matches!(m,
        ServerMessage::Notice { level: NoticeLevel::Warning, text, .. }
            if text == "The formula had an error, so the last valid version was kept.")));
    assert_eq!(source_of(&s, "math1"), "y");
}

fn formula(number: u64, source: &str) -> Element {
    Element::new(
        ElementId::new("math", number),
        Placement::origin(),
        ElementKind::Math(Math::new(source, Default::default())),
    )
}

fn insert(s: &Session, element: Element) -> Op {
    Op::InsertElement {
        scene: s.current_scene().clone(),
        parent: None,
        index: 0,
        element,
    }
}

fn refused_as_math(result: Result<(), OpError>) {
    assert!(
        matches!(&result, Err(OpError::InvalidMath { message, line: 1, column: 5, .. })
            if message == "unknown variable: foo"),
        "{result:?}"
    );
}

#[test]
fn both_commit_paths_refuse_a_formula_that_does_not_typeset() {
    let (_dir, mut s) = project();
    let pasted = insert(&s, formula(1, BROKEN));
    refused_as_math(s.commit_for_tests(vec![pasted.clone()]));
    // A whole scene, as duplicating or pasting one inserts it.
    let scene = Scene::new(
        SceneId::parse("other").unwrap(),
        "other".to_string(),
        vec![formula(1, BROKEN)],
    );
    refused_as_math(s.commit_for_tests(vec![Op::InsertScene { index: 1, scene }]));
    assert!(!s.can_undo());

    s.take_console_jobs();
    s.console_reply(ConsoleReply::Trust(
        fairyflow_server::console::TrustStatus::NoCode { known: false },
    ));
    s.handle(ClientMessage::ConsoleRun {
        text: "paste()".to_string(),
    });
    s.take_console_jobs();
    s.take_outbound();
    let mut result = command_result(CommandStatus::Ok);
    result.ops = vec![pasted];
    s.console_reply(ConsoleReply::Result(Box::new(result)));
    let lines = echoes(&s.take_outbound());
    assert!(
        lines.contains(&"line 1, column 5: unknown variable: foo".to_string()),
        "{lines:?}"
    );
    assert!(element_ids(&s).is_empty() && !s.can_undo());
}

/// `formula`: one math element with the source its parameter gives.
struct Formula;

impl Generators for Formula {
    fn has(&self, name: &str) -> bool {
        name == "formula"
    }
    fn signature(&self, _: &str) -> Option<Vec<ParamSpec>> {
        None
    }
    fn generate(
        &self,
        _: &str,
        inputs: &Inputs,
        _: &dyn std::any::Any,
    ) -> Result<Output, GenerateError> {
        let source = inputs.params.iter().find_map(|(_, arg)| match arg {
            ParamArg::Scalar(Value::Str(source)) => Some(source.clone()),
            _ => None,
        });
        Ok(Output {
            children: vec![formula(1, &source.unwrap_or_default()).with_name("f")],
            ports: Vec::new(),
            values: Vec::new(),
        })
    }
    fn generation(&self, _: &str) -> u64 {
        1
    }
    fn changes(&self) -> u64 {
        0
    }
}

#[test]
fn regenerated_component_output_is_checked() {
    let (_dir, mut s) = project();
    s.set_generators(Arc::new(Formula));
    let component = |source: &str| {
        let mut component =
            Component::new("formula", Coord::from_pixels(300), Coord::from_pixels(200));
        component.params = vec![Param::constant(
            "source",
            VarType::Str,
            Value::Str(source.to_string()),
        )];
        Element::new(
            ElementId::new("component", 1),
            Placement::origin(),
            ElementKind::Component(component),
        )
    };
    let broken = insert(&s, component(BROKEN));
    refused_as_math(s.commit_for_tests(vec![broken]));
    assert!(element_ids(&s).is_empty());
    let good = insert(&s, component("x"));
    s.commit_for_tests(vec![good]).unwrap();
    assert_eq!(element_ids(&s), ["component1"]);
}

#[test]
fn a_broken_formula_from_a_file_opens_and_can_be_duplicated() {
    let (dir, mut s) = project();
    let id = s.current_scene().to_string();
    let path = dir.path().join("talk/scenes/scene-1.json");
    let text = format!(
        r#"{{"schema_version": 9, "id": "{id}", "elements": [
            {{"id": "math1", "kind": "math", "source": "{BROKEN}", "x": 0, "y": 0}}]}}"#
    );
    std::fs::write(&path, text).unwrap();
    s.files_changed(&[path]);
    assert_eq!(source_of(&s, "math1"), BROKEN);
    // As duplicating inserts the copy.
    let copy = insert(&s, formula(2, BROKEN));
    s.commit_for_tests(vec![copy]).unwrap();
    assert_eq!(source_of(&s, "math2"), BROKEN);
}
