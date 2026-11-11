//! Opening an image in its program (US2), with a stand-in program.

mod support;

use ff2_core::ElementId;
use ff2_server::external_editor::Origin;
use ff2_server::protocol::{ConsoleLineKind, ServerMessage};
use ff2_server::session::Session;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use support::*;

const FAKE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/editors/fake_editor.py"
);

/// A folder holding a program called `name` that runs the stand-in, logging to `log`.
struct Programs {
    _dir: tempfile::TempDir,
    bin: PathBuf,
    log: PathBuf,
}

/// Stand-ins must not outlive their test, and they watch for the quit file
/// inside the folder that is about to be removed.
impl Drop for Programs {
    fn drop(&mut self) {
        self.quit();
        std::thread::sleep(Duration::from_millis(200));
    }
}

impl Programs {
    fn new() -> Programs {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir(&bin).unwrap();
        let log = dir.path().join("calls.log");
        Programs {
            _dir: dir,
            bin,
            log,
        }
    }

    /// Adds a program; `exit` makes it exit at once with that code.
    fn add(&self, name: &str, exit: Option<i32>) -> PathBuf {
        let path = self.bin.join(name);
        let exit = exit.map_or(String::new(), |c| format!("FF2_FAKE_EDITOR_EXIT={c} "));
        fs::write(
            &path,
            format!(
                "#!/bin/sh\nFF2_FAKE_EDITOR_LOG='{}' {exit}exec python3 '{FAKE}' \"$@\"\n",
                self.log.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn calls(&self) -> Vec<Vec<String>> {
        fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn wait_for_calls(&self, count: usize) -> Vec<Vec<String>> {
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.calls().len() < count && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        self.calls()
    }

    /// Makes every running stand-in exit.
    fn quit(&self) {
        fs::write(format!("{}.quit", self.log.display()), "").unwrap();
    }
}

fn project(elements: &str, programs: &Programs) -> (tempfile::TempDir, PathBuf, Session) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("talk");
    let id = session_at(&root).current_scene().to_string();
    fs::write(
        root.join("scenes/scene-1.json"),
        format!(r#"{{ "schema_version": 3, "id": "{id}", "elements": [{elements}] }}"#),
    )
    .unwrap();
    let mut session = session_at(&root);
    session.launcher_mut().search_path = Some(programs.bin.clone().into_os_string());
    session.take_outbound();
    (dir, root, session)
}

fn image(id: &str, path: &str) -> String {
    format!(
        r#"{{ "id": "{id}", "kind": "image", "x": 0, "y": 0, "path": "{path}", "w": 100, "h": 100 }}"#
    )
}

fn element(id: &str) -> Origin {
    Origin::Element {
        id: id.to_string(),
        bounds: None,
    }
}

fn messages(session: &mut Session) -> Vec<String> {
    session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::ElementMessage { text, .. } => Some(text),
            ServerMessage::ConsoleLine {
                kind: ConsoleLineKind::Error,
                text,
            } => Some(text),
            _ => None,
        })
        .collect()
}

fn running(session: &mut Session) -> Option<Option<String>> {
    session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::FileStatus { files } => {
                Some(files.first().and_then(|f| f.program.clone()))
            }
            _ => None,
        })
        .last()
}

fn id(text: &str) -> ElementId {
    ElementId::parse(text).unwrap()
}

/// Waits until every started program has exited and the session has
/// noticed, returning the messages sent meanwhile.
fn wait_for_exit(session: &mut Session) -> Vec<ServerMessage> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut sent = Vec::new();
    loop {
        session.poll_editor_exits();
        sent.extend(session.take_outbound());
        let exited = sent.iter().any(|m| {
            matches!(m, ServerMessage::FileStatus { files } if files.iter().all(|f| f.program.is_none()))
        });
        if exited || Instant::now() > deadline {
            return sent;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn texts(sent: Vec<ServerMessage>) -> Vec<String> {
    sent.into_iter()
        .filter_map(|m| match m {
            ServerMessage::ElementMessage { text, .. } => Some(text),
            ServerMessage::ConsoleLine {
                kind: ConsoleLineKind::Error,
                text,
            } => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn the_program_gets_the_absolute_path_last_and_is_shown_as_editing() {
    let programs = Programs::new();
    programs.add("krita", None);
    let (_dir, root, mut session) = project(&image("img1", "assets/d.kra"), &programs);
    fs::create_dir_all(root.join("assets")).unwrap();
    fs::write(root.join("assets/d.kra"), "x").unwrap();

    session.open_file(&id("img1"), element("img1"));
    let calls = programs.wait_for_calls(1);
    let expected = std::path::absolute(root.join("assets/d.kra")).unwrap();
    assert_eq!(calls, vec![vec![expected.display().to_string()]]);
    assert_eq!(running(&mut session), Some(Some("krita".to_string())));
    programs.quit();
}

#[test]
fn a_second_open_while_it_runs_says_so_and_opens_again_after_it_closes() {
    let programs = Programs::new();
    programs.add("krita", None);
    let elements = format!("{}, {}", image("img1", "d.kra"), image("img2", "d.kra"));
    let (_dir, root, mut session) = project(&elements, &programs);
    fs::write(root.join("d.kra"), "x").unwrap();

    session.open_file(&id("img1"), element("img1"));
    programs.wait_for_calls(1);
    session.take_outbound();
    session.open_file(&id("img1"), element("img1"));
    // Another element using the same file is the same file (FR-012a).
    session.open_file(&id("img2"), Origin::Console);
    assert_eq!(
        messages(&mut session),
        vec![
            "d.kra is already open in krita.".to_string(),
            "d.kra is already open in krita.".to_string()
        ]
    );
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(programs.calls().len(), 1, "no second copy");

    programs.quit();
    wait_for_exit(&mut session);
    fs::remove_file(format!("{}.quit", programs.log.display())).unwrap();
    session.take_outbound();
    session.open_file(&id("img1"), element("img1"));
    assert_eq!(programs.wait_for_calls(2).len(), 2);
    programs.quit();
}

#[test]
fn a_missing_program_cannot_start() {
    let programs = Programs::new();
    let (_dir, root, mut session) = project(&image("img1", "d.kra"), &programs);
    fs::write(root.join("d.kra"), "x").unwrap();
    session.open_file(&id("img1"), element("img1"));
    assert_eq!(
        messages(&mut session),
        vec!["Could not start krita: it was not found".to_string()]
    );
}

#[test]
fn a_program_that_exits_with_an_error_at_once_is_reported() {
    let programs = Programs::new();
    programs.add("krita", Some(3));
    let (_dir, root, mut session) = project(&image("img1", "d.kra"), &programs);
    fs::write(root.join("d.kra"), "x").unwrap();
    session.open_file(&id("img1"), Origin::Console);
    programs.wait_for_calls(1);
    let sent = wait_for_exit(&mut session);
    assert!(texts(sent).contains(&"krita closed right after starting (exit code 3).".to_string()));
}

#[test]
fn a_program_that_hands_over_and_exits_cleanly_is_not_a_failure() {
    let programs = Programs::new();
    programs.add("krita", Some(0));
    let (_dir, root, mut session) = project(&image("img1", "d.kra"), &programs);
    fs::write(root.join("d.kra"), "x").unwrap();
    session.open_file(&id("img1"), element("img1"));
    programs.wait_for_calls(1);
    assert!(texts(wait_for_exit(&mut session)).is_empty());
}

#[test]
fn a_snap_program_cannot_reach_temporary_folders() {
    let programs = Programs::new();
    programs.add("krita", None);
    let (_dir, root, mut session) = project(&image("img1", "d.kra"), &programs);
    fs::write(root.join("d.kra"), "x").unwrap();
    session.launcher_mut().snap_bin = programs.bin.clone();
    session.launcher_mut().home = Some(PathBuf::from("/home/nobody-here"));
    session.open_file(&id("img1"), element("img1"));
    let texts = messages(&mut session);
    assert_eq!(texts.len(), 1);
    assert!(
        texts[0].starts_with("krita is installed as a snap and cannot open files in "),
        "{texts:?}"
    );
    assert!(texts[0].ends_with("Move the file into your home folder."));
    std::thread::sleep(Duration::from_millis(200));
    assert!(programs.calls().is_empty());
}

#[test]
fn a_snap_program_reaches_the_home_folder() {
    let programs = Programs::new();
    programs.add("krita", None);
    let (_dir, root, mut session) = project(&image("img1", "d.kra"), &programs);
    fs::write(root.join("d.kra"), "x").unwrap();
    session.launcher_mut().snap_bin = programs.bin.clone();
    let home = std::path::absolute(&root)
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    session.launcher_mut().home = Some(home);
    session.open_file(&id("img1"), element("img1"));
    assert_eq!(programs.wait_for_calls(1).len(), 1);
    programs.quit();
}

#[test]
fn a_missing_file_and_a_file_type_with_no_program_are_refused() {
    let programs = Programs::new();
    programs.add("krita", None);
    let elements = format!(
        "{}, {}",
        image("img1", "gone.kra"),
        image("img2", "photo.jpg")
    );
    let (_dir, root, mut session) = project(&elements, &programs);
    fs::write(root.join("photo.jpg"), "x").unwrap();
    session.open_file(&id("img1"), element("img1"));
    session.open_file(&id("img2"), element("img2"));
    assert_eq!(
        messages(&mut session),
        vec![
            "gone.kra cannot be found.".to_string(),
            "No program is set for .jpg files. Set one under [editors] in project.toml."
                .to_string(),
        ]
    );
}

#[test]
fn the_program_keeps_running_after_the_session_ends() {
    let programs = Programs::new();
    programs.add("krita", None);
    let (_dir, root, mut session) = project(&image("img1", "d.kra"), &programs);
    fs::write(root.join("d.kra"), "x").unwrap();
    session.open_file(&id("img1"), element("img1"));
    programs.wait_for_calls(1);
    drop(session);
    std::thread::sleep(Duration::from_millis(300));
    let file = std::path::absolute(root.join("d.kra")).unwrap();
    let alive = std::process::Command::new("pgrep")
        .args(["-f", &file.display().to_string()])
        .output()
        .unwrap();
    assert!(alive.status.success(), "the stand-in is still running");
    programs.quit();
}

mod configured {
    use super::*;
    use ff2_core::Op;

    /// Sets the project's editors, and keeps allowed programs in a temporary folder.
    fn configure(session: &mut Session, config: &std::path::Path, editors: &[(&str, &[&str])]) {
        session.launcher_mut().config_home = Some(config.to_path_buf());
        let mut settings = session.document().settings().clone();
        settings.editors = editors
            .iter()
            .map(|(k, v)| (k.to_string(), v.iter().map(|s| s.to_string()).collect()))
            .collect();
        session
            .commit_for_tests(vec![Op::SetProjectSettings { settings }])
            .unwrap();
        session.take_outbound();
    }

    fn question(session: &mut Session) -> Option<(u32, Vec<String>)> {
        session.take_outbound().into_iter().find_map(|m| match m {
            ServerMessage::ConfirmProgram {
                request, program, ..
            } => Some((request, program)),
            _ => None,
        })
    }

    #[test]
    fn a_configured_program_with_arguments_is_used_once_allowed() {
        let programs = Programs::new();
        programs.add("draw", None);
        let (dir, root, mut session) = project(&image("img1", "a.svg"), &programs);
        fs::write(root.join("a.svg"), "<svg/>").unwrap();
        configure(
            &mut session,
            dir.path(),
            &[("svg", &["draw", "--new-window"])],
        );

        session.open_file(&id("img1"), element("img1"));
        let (request, program) = question(&mut session).expect("the author is asked (FR-024a)");
        assert_eq!(
            program,
            vec!["draw".to_string(), "--new-window".to_string()]
        );
        std::thread::sleep(Duration::from_millis(200));
        assert!(
            programs.calls().is_empty(),
            "nothing starts before the answer"
        );

        session.handle(ff2_server::protocol::ClientMessage::ConfirmProgramAnswer {
            request,
            allow: true,
        });
        let file = std::path::absolute(root.join("a.svg")).unwrap();
        assert_eq!(
            programs.wait_for_calls(1),
            vec![vec!["--new-window".to_string(), file.display().to_string()]]
        );
        assert!(dir.path().join("ff2/allowed-editors.toml").is_file());

        // Remembered: the next open asks nothing.
        programs.quit();
        let _ = wait_for_exit(&mut session);
        fs::remove_file(format!("{}.quit", programs.log.display())).unwrap();
        session.open_file(&id("img1"), element("img1"));
        assert!(question(&mut session).is_none());
        assert_eq!(programs.wait_for_calls(2).len(), 2);
    }

    #[test]
    fn cancel_starts_nothing_and_says_so() {
        let programs = Programs::new();
        programs.add("draw", None);
        let (dir, root, mut session) = project(&image("img1", "a.svg"), &programs);
        fs::write(root.join("a.svg"), "<svg/>").unwrap();
        configure(&mut session, dir.path(), &[("svg", &["draw"])]);
        session.open_file(&id("img1"), Origin::Console);
        let (request, _) = question(&mut session).unwrap();
        session.handle(ff2_server::protocol::ClientMessage::ConfirmProgramAnswer {
            request,
            allow: false,
        });
        assert_eq!(
            texts(session.take_outbound()),
            vec!["draw was not started.".to_string()]
        );
        std::thread::sleep(Duration::from_millis(200));
        assert!(programs.calls().is_empty());
        assert!(!dir.path().join("ff2/allowed-editors.toml").exists());
    }

    #[test]
    fn an_edited_entry_asks_again_and_defaults_never_ask() {
        let programs = Programs::new();
        programs.add("draw", None);
        programs.add("krita", None);
        let elements = format!("{}, {}", image("img1", "a.svg"), image("img2", "b.kra"));
        let (dir, root, mut session) = project(&elements, &programs);
        fs::write(root.join("a.svg"), "<svg/>").unwrap();
        fs::write(root.join("b.kra"), "x").unwrap();
        // The same program as the default needs no confirmation.
        configure(
            &mut session,
            dir.path(),
            &[("svg", &["draw"]), ("kra", &["krita"])],
        );
        session.open_file(&id("img2"), element("img2"));
        assert!(question(&mut session).is_none());
        programs.wait_for_calls(1);

        session.open_file(&id("img1"), element("img1"));
        let (request, _) = question(&mut session).unwrap();
        session.handle(ff2_server::protocol::ClientMessage::ConfirmProgramAnswer {
            request,
            allow: true,
        });
        programs.wait_for_calls(2);
        programs.quit();
        let _ = wait_for_exit(&mut session);

        configure(&mut session, dir.path(), &[("svg", &["draw", "--other"])]);
        session.open_file(&id("img1"), element("img1"));
        assert!(
            question(&mut session).is_some(),
            "a changed entry asks again"
        );
    }

    #[test]
    fn a_second_open_while_a_question_waits_is_refused() {
        let programs = Programs::new();
        programs.add("draw", None);
        let elements = format!("{}, {}", image("img1", "a.svg"), image("img2", "b.svg"));
        let (dir, root, mut session) = project(&elements, &programs);
        fs::write(root.join("a.svg"), "<svg/>").unwrap();
        fs::write(root.join("b.svg"), "<svg/>").unwrap();
        configure(&mut session, dir.path(), &[("svg", &["draw"])]);
        session.open_file(&id("img1"), element("img1"));
        assert!(question(&mut session).is_some());
        session.open_file(&id("img2"), element("img2"));
        assert_eq!(
            texts(session.take_outbound()),
            vec!["Another program is waiting for your answer.".to_string()]
        );
    }

    #[test]
    fn defaults_apply_where_the_table_has_no_entry() {
        let programs = Programs::new();
        programs.add("krita", None);
        let (dir, root, mut session) = project(&image("img1", "a.kra"), &programs);
        fs::write(root.join("a.kra"), "x").unwrap();
        configure(&mut session, dir.path(), &[("svg", &["draw"])]);
        session.open_file(&id("img1"), element("img1"));
        assert!(question(&mut session).is_none());
        assert_eq!(programs.wait_for_calls(1).len(), 1);
    }
}

#[test]
fn project_settings_open_in_the_system_program() {
    let programs = Programs::new();
    programs.add("xdg-open", None);
    let (_dir, root, mut session) = project("", &programs);

    session.open_project_settings(Origin::Settings);
    let calls = programs.wait_for_calls(1);
    let expected = std::path::absolute(root.join("project.toml")).unwrap();
    assert_eq!(calls, vec![vec![expected.display().to_string()]]);
    programs.quit();
}

#[test]
fn project_settings_without_a_system_program_are_reported_as_a_notice() {
    let programs = Programs::new();
    let (_dir, _root, mut session) = project("", &programs);

    session.open_project_settings(Origin::Settings);
    let notices: Vec<String> = session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Notice { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(notices, vec!["Could not start xdg-open: it was not found"]);
}
