//! Jumping to the project's code (feature 029, research R-08), with a stand-in program.

mod support;

use fairyflow_core::component::{GenerateError, Generators, Inputs, Output, ParamSpec};
use fairyflow_core::model::Component;
use fairyflow_core::{Coord, Element, ElementId, ElementKind, Op, Placement};
use fairyflow_server::protocol::{ClientMessage, CodeLocation, PanelView, ServerMessage};
use fairyflow_server::session::Session;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use support::eid;
use support::*;

/// A project with `parts/stack.py`, a stand-in program that logs its arguments, and an empty
/// list of allowed programs.
struct Setup {
    dir: tempfile::TempDir,
    root: PathBuf,
    program: PathBuf,
    session: Session,
}

fn setup(editors: Option<&str>) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    drop(session_at(&root));
    fs::create_dir_all(root.join("parts")).unwrap();
    fs::write(root.join("parts/stack.py"), "def stack(c):\n    pass\n").unwrap();
    fs::write(root.join("notes.txt"), "").unwrap();
    let program = dir.path().join("open-it");
    fs::write(
        &program,
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do printf '%s|' \"$a\"; done >> '{}'\n",
            dir.path().join("calls").display()
        ),
    )
    .unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    if let Some(value) = editors {
        let value = value.replace("PROGRAM", &program.display().to_string());
        let manifest = root.join("project.toml");
        let text = fs::read_to_string(&manifest).unwrap();
        fs::write(&manifest, format!("{text}\n[editors]\npy = {value}\n")).unwrap();
    }
    let mut session = session_at(&root);
    session.launcher_mut().config_home = Some(dir.path().join("config"));
    session.take_outbound();
    Setup {
        dir,
        root,
        program,
        session,
    }
}

impl Setup {
    fn open(&mut self, file: &str, line: u32) -> Vec<ServerMessage> {
        self.session.handle(ClientMessage::OpenCode {
            file: file.to_string(),
            line,
        });
        self.session.take_outbound()
    }

    /// Allows the program the session asks about.
    fn allow(&mut self, messages: &[ServerMessage]) {
        let request = asked(messages).expect("asks before the first use").0;
        self.session.confirm_program_answer(request, true);
    }

    /// The arguments the program was started with, once it has written them.
    fn call(&self) -> Vec<String> {
        let log = self.dir.path().join("calls");
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let text = fs::read_to_string(&log).unwrap_or_default();
            if text.ends_with('|') {
                let _ = fs::remove_file(&log);
                return text
                    .trim_end_matches('|')
                    .split('|')
                    .map(str::to_string)
                    .collect();
            }
            assert!(Instant::now() < deadline, "the program was not started");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn path(&self, file: &str) -> String {
        self.root
            .canonicalize()
            .unwrap()
            .join(file)
            .display()
            .to_string()
    }
}

fn asked(messages: &[ServerMessage]) -> Option<(u32, Vec<String>)> {
    messages.iter().find_map(|m| match m {
        ServerMessage::ConfirmProgram {
            request, program, ..
        } => Some((*request, program.clone())),
        _ => None,
    })
}

fn notices(messages: &[ServerMessage]) -> Vec<&str> {
    messages
        .iter()
        .filter_map(|m| match m {
            ServerMessage::Notice { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_file_and_line_replace_the_placeholders() {
    let mut s = setup(Some(r#""PROGRAM -g {file}:{line}""#));
    let sent = s.open("parts/stack.py", 2);
    // Asked about as written in the settings, placeholders and all.
    let program = format!("{} -g {{file}}:{{line}}", s.program.display());
    assert_eq!(asked(&sent).unwrap().1, [program]);
    s.allow(&sent);
    assert_eq!(
        s.call(),
        ["-g".to_string(), format!("{}:2", s.path("parts/stack.py"))]
    );
    // Allowed once, started at once.
    let sent = s.open("parts/stack.py", 0);
    assert!(asked(&sent).is_none());
    assert_eq!(s.call()[1], format!("{}:1", s.path("parts/stack.py")));
}

#[test]
fn a_list_keeps_arguments_apart() {
    let mut s = setup(Some(r#"["PROGRAM", "+{line}", "{file}"]"#));
    let sent = s.open("parts/stack.py", 2);
    s.allow(&sent);
    assert_eq!(s.call(), ["+2".to_string(), s.path("parts/stack.py")]);
}

#[test]
fn a_program_without_a_file_placeholder_gets_the_file_last() {
    let mut s = setup(Some(r#"["PROGRAM", "--wait"]"#));
    let sent = s.open("parts/stack.py", 2);
    s.allow(&sent);
    assert_eq!(s.call(), ["--wait".to_string(), s.path("parts/stack.py")]);
}

#[test]
fn only_project_code_is_opened() {
    let mut s = setup(Some(r#""PROGRAM""#));
    for file in [
        "notes.txt",
        "../talk/parts/stack.py",
        "/etc/hostname",
        "parts/gone.py",
    ] {
        let sent = s.open(file, 1);
        assert!(asked(&sent).is_none(), "{file}");
        assert_eq!(
            notices(&sent),
            [format!("{file} is not one of the project's code files.")]
        );
    }
}

#[test]
fn without_a_program_the_notice_names_the_setting_and_the_place() {
    let mut s = setup(None);
    let sent = s.open("parts/stack.py", 12);
    assert_eq!(
        notices(&sent),
        [
            "No program is set for Python files. Add py = \"…\" under [editors] in project.toml. parts/stack.py:12"
        ]
    );
}

/// `stack` is registered, defined in `parts/stack.py`.
struct Sourced;

impl Generators for Sourced {
    fn has(&self, name: &str) -> bool {
        name == "stack"
    }
    fn signature(&self, _: &str) -> Option<Vec<ParamSpec>> {
        None
    }
    fn generate(
        &self,
        _: &str,
        _: &Inputs,
        _: &dyn std::any::Any,
    ) -> Result<Output, GenerateError> {
        Ok(Output {
            children: Vec::new(),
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
    fn source(&self, name: &str) -> Option<(String, u32)> {
        self.has(name).then(|| ("parts/stack.py".to_string(), 1))
    }
}

fn with_component(s: &mut Setup, generator: &str) -> PanelView {
    let scene = s.session.current_scene().clone();
    let component = Component::new(generator, Coord::from_pixels(10), Coord::from_pixels(10));
    s.session
        .commit_for_tests(vec![Op::InsertElement {
            scene,
            parent: None,
            index: 0,
            element: Element::new(
                ElementId::new("component", 1),
                Placement::origin(),
                ElementKind::Component(component),
            ),
        }])
        .unwrap();
    s.session.take_outbound();
    s.session.handle(ClientMessage::Select {
        ids: vec![eid("component1")],
    });
    s.session
        .take_outbound()
        .into_iter()
        .find_map(|m| match m {
            ServerMessage::Properties { view } => Some(*view),
            _ => None,
        })
        .expect("the panel's view")
}

#[test]
fn edit_code_opens_the_generators_source() {
    let mut s = setup(Some(r#""PROGRAM {file}:{line}""#));
    s.session.set_generators(Arc::new(Sourced));
    let view = with_component(&mut s, "stack")
        .single
        .unwrap()
        .component
        .unwrap();
    assert_eq!(
        view.code,
        Some(CodeLocation {
            file: "parts/stack.py".to_string(),
            line: 1
        })
    );
    assert_eq!(view.code_unavailable, None);
    s.session.handle(ClientMessage::EditComponentCode {
        id: eid("component1"),
    });
    let sent = s.session.take_outbound();
    s.allow(&sent);
    assert_eq!(s.call(), [format!("{}:1", s.path("parts/stack.py"))]);
}

#[test]
fn edit_code_is_unavailable_without_the_generator() {
    let mut s = setup(Some(r#""PROGRAM""#));
    let view = with_component(&mut s, "gone")
        .single
        .unwrap()
        .component
        .unwrap();
    assert_eq!(view.code, None);
    assert!(
        view.code_unavailable
            .as_deref()
            .is_some_and(|reason| reason.contains("'gone' is not registered")),
        "{view:?}"
    );
    s.session.handle(ClientMessage::EditComponentCode {
        id: eid("component1"),
    });
    assert!(asked(&s.session.take_outbound()).is_none());
}
