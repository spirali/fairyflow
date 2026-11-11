//! Starts the program that edits an image file, and keeps track of it (R-07, R-08).

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// An exit with an error this soon after starting means the program could not open the file.
pub const QUICK_EXIT: Duration = Duration::from_secs(3);

/// The programs used for an extension the project does not set.
pub fn default_program(extension: &str) -> Option<Vec<String>> {
    match extension {
        "kra" | "png" => Some(vec!["krita".to_string()]),
        "svg" => Some(vec!["inkscape".to_string()]),
        _ => None,
    }
}

/// The program for a file: the project's setting for its extension, or the default.
pub fn program_for(
    editors: &BTreeMap<String, Vec<String>>,
    extension: &str,
) -> Option<Vec<String>> {
    editors
        .get(extension)
        .cloned()
        .or_else(|| default_program(extension))
}

/// The project file the settings button opens.
const MANIFEST_FILE: &str = "project.toml";

/// The system's "open with the default program" command.
pub fn system_opener() -> Vec<String> {
    let name = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    vec![name.to_string()]
}

/// The program's name, as shown to the author.
pub fn program_name(program: &[String]) -> String {
    program
        .first()
        .map(|p| {
            Path::new(p)
                .file_name()
                .map_or_else(|| p.clone(), |n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_default()
}

/// The lower-case extension of a file, without the dot.
pub fn extension_of(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Where an open attempt came from, which decides where its messages go.
#[derive(Debug, Clone, PartialEq)]
pub enum Origin {
    /// The canvas, with the element's bounds on the slide, or Properties without them.
    Element {
        id: String,
        bounds: Option<crate::protocol::ElementBounds>,
    },
    Console,
    /// The top bar's project settings button: problems become notices.
    Settings,
}

/// An open attempt waiting for the author to allow its program.
pub struct PendingConfirmation {
    pub request: u32,
    pub full: PathBuf,
    pub file: PathBuf,
    pub program: Vec<String>,
    pub origin: Origin,
}

/// A program the editor started that has exited.
pub struct Exit {
    pub file: PathBuf,
    pub success: bool,
    pub code: Option<i32>,
    pub after: Duration,
}

/// What the editor needs to find and start programs. Tests replace the
/// search path and the snap folder.
pub struct Launcher {
    /// Where to look for program names. `None` uses `PATH`.
    pub search_path: Option<OsString>,
    /// Programs found here are snaps, which can only reach some folders.
    pub snap_bin: PathBuf,
    pub home: Option<PathBuf>,
    /// Where the programs the author allowed are remembered, outside any project.
    pub config_home: Option<PathBuf>,
    exits: Arc<Mutex<Vec<Exit>>>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl Default for Launcher {
    fn default() -> Self {
        Launcher {
            search_path: None,
            snap_bin: PathBuf::from("/snap/bin"),
            home: std::env::var_os("HOME").map(PathBuf::from),
            config_home: std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))),
            exits: Default::default(),
            wake: None,
        }
    }
}

impl Launcher {
    /// Calls `wake` whenever a started program exits, so the session can look.
    pub fn set_wake(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        self.wake = Some(Arc::new(wake));
    }

    /// Finds a program by name on the search path, or takes a path as given.
    pub fn resolve(&self, program: &str) -> Option<PathBuf> {
        if program.contains('/') {
            let path = PathBuf::from(program);
            return path.is_file().then_some(path);
        }
        let search = self
            .search_path
            .clone()
            .or_else(|| std::env::var_os("PATH"))?;
        std::env::split_paths(&search)
            .map(|dir| dir.join(program))
            .find(|candidate| candidate.is_file())
    }

    /// Why a snap program cannot open `file`, if it cannot.
    pub fn snap_refusal(&self, resolved: &Path, file: &Path, name: &str) -> Option<String> {
        if !resolved.starts_with(&self.snap_bin) {
            return None;
        }
        let reachable_home = self.home.as_ref().is_some_and(|home| {
            file.strip_prefix(home).is_ok_and(|rest| {
                rest.components()
                    .next()
                    .is_some_and(|first| !first.as_os_str().to_string_lossy().starts_with('.'))
            })
        });
        let removable = ["/media", "/run/media", "/mnt"]
            .iter()
            .any(|root| file.starts_with(root));
        if reachable_home || removable {
            return None;
        }
        let folder = file.parent().unwrap_or(file).display();
        Some(format!(
            "{name} is installed as a snap and cannot open files in {folder}. Move the file into your home folder."
        ))
    }

    /// Starts `program` with `file` as its last argument, without waiting for
    /// it. The program keeps running after the editor exits.
    pub fn start(&self, resolved: &Path, program: &[String], file: &Path) -> std::io::Result<()> {
        let mut child = Command::new(resolved)
            .args(&program[1..])
            .arg(file)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            // Ctrl-C in the editor's terminal must not close the program.
            .process_group(0)
            .spawn()?;
        let exits = self.exits.clone();
        let wake = self.wake.clone();
        let file = file.to_path_buf();
        let started = Instant::now();
        std::thread::spawn(move || {
            let status = child.wait();
            exits.lock().unwrap().push(Exit {
                file,
                success: status.as_ref().is_ok_and(|s| s.success()),
                code: status.ok().and_then(|s| s.code()),
                after: started.elapsed(),
            });
            if let Some(wake) = wake {
                wake();
            }
        });
        Ok(())
    }

    fn allowed_file(&self) -> Option<PathBuf> {
        self.config_home
            .as_ref()
            .map(|c| c.join("ff2").join("allowed-editors.toml"))
    }

    fn read_allowed(&self) -> Result<toml_edit::DocumentMut, String> {
        let Some(file) = self.allowed_file() else {
            return Ok(Default::default());
        };
        match std::fs::read_to_string(&file) {
            Ok(text) => text
                .parse()
                .map_err(|e| format!("{} could not be read: {e}", file.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
            Err(e) => Err(format!("{} could not be read: {e}", file.display())),
        }
    }

    /// Whether the author allowed `program` for the project in `project`.
    /// An unreadable list counts as empty, with the reason.
    pub fn is_allowed(&self, project: &Path, program: &[String]) -> (bool, Option<String>) {
        let document = match self.read_allowed() {
            Ok(document) => document,
            Err(reason) => return (false, Some(reason)),
        };
        let key = project.to_string_lossy();
        let allowed = document
            .get(&key)
            .and_then(|table| table.get("allowed"))
            .and_then(|list| list.as_array())
            .is_some_and(|list| {
                list.iter().any(|entry| {
                    entry.as_array().is_some_and(|parts| {
                        parts.iter().map(|p| p.as_str()).collect::<Vec<_>>()
                            == program.iter().map(|p| Some(p.as_str())).collect::<Vec<_>>()
                    })
                })
            });
        (allowed, None)
    }

    /// Remembers that the author allowed `program` for the project in `project`.
    pub fn allow(&self, project: &Path, program: &[String]) -> Result<(), String> {
        let file = self
            .allowed_file()
            .ok_or("there is no folder to remember allowed programs in")?;
        let mut document = self.read_allowed().unwrap_or_default();
        let key = project.to_string_lossy().into_owned();
        if !document.contains_table(&key) {
            document[&key] = toml_edit::Item::Table(toml_edit::Table::new());
        }
        let table = document[&key].as_table_mut().expect("a table");
        if !table.contains_key("allowed") {
            table["allowed"] = toml_edit::value(toml_edit::Array::new());
        }
        let list = table["allowed"]
            .as_array_mut()
            .ok_or("the allowed programs are not a list")?;
        list.push(
            program
                .iter()
                .map(String::as_str)
                .collect::<toml_edit::Array>(),
        );
        let folder = file.parent().expect("the file is in a folder");
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        let temporary = folder.join(".allowed-editors.toml.tmp");
        std::fs::write(&temporary, document.to_string()).map_err(|e| e.to_string())?;
        std::fs::rename(&temporary, &file).map_err(|e| e.to_string())
    }

    /// The programs that have exited since the last call.
    pub fn take_exits(&self) -> Vec<Exit> {
        std::mem::take(&mut *self.exits.lock().unwrap())
    }
}

use crate::protocol::{ConsoleLineKind, ElementBounds, ServerMessage};
use crate::session::Session;
use ff2_core::ElementId;
use ff2_core::model::ElementKind;
use ff2_raster::image_cache::image_file;

/// Where a question about a program goes, from where the open attempt came.
fn confirm_target(
    origin: &Origin,
) -> (
    Option<String>,
    crate::protocol::ConfirmOrigin,
    Option<ElementBounds>,
) {
    match origin {
        Origin::Element { id, bounds } => (
            Some(id.clone()),
            crate::protocol::ConfirmOrigin::Element,
            bounds.clone(),
        ),
        Origin::Console | Origin::Settings => (None, crate::protocol::ConfirmOrigin::Console, None),
    }
}

/// The file name, for messages.
fn display_name(file: &Path) -> String {
    file.file_name().map_or_else(
        || file.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

impl Session {
    /// The launcher, for the run loop's wake-up and for tests.
    pub fn launcher_mut(&mut self) -> &mut Launcher {
        &mut self.launcher
    }

    /// Where on the slide an element of the current scene is, for messages next to it.
    pub(crate) fn element_bounds(&self, id: &ElementId) -> Option<ElementBounds> {
        self.resolved().bounds_of(id).map(|b| ElementBounds {
            id: id.to_string(),
            x: b.x,
            y: b.y,
            w: b.w,
            h: b.h,
        })
    }

    /// Shows a message about an open attempt where it came from.
    pub(crate) fn report_open(&mut self, origin: &Origin, text: String) {
        match origin {
            Origin::Element { id, bounds } => self.send(ServerMessage::ElementMessage {
                id: id.clone(),
                text,
                bounds: bounds.clone(),
            }),
            Origin::Console => self.send(ServerMessage::ConsoleLine {
                kind: ConsoleLineKind::Error,
                text,
            }),
            Origin::Settings => self.notice(crate::protocol::NoticeLevel::Warning, &text, None),
        }
    }

    /// Opens project.toml in the program set under `[editors]` for `toml`, or else in the
    /// system's default program for it. Saved changes are picked up by the file watcher.
    pub fn open_project_settings(&mut self, origin: Origin) {
        let full = self.files.root().join(MANIFEST_FILE);
        let file = std::path::absolute(&full).unwrap_or(full.clone());
        if !file.is_file() {
            return self.report_open(&origin, format!("{MANIFEST_FILE} cannot be found."));
        }
        let editors = self.document.settings().editors.clone();
        let (program, from_project) = match editors.get("toml") {
            Some(program) => (program.clone(), true),
            None => (system_opener(), false),
        };
        if from_project && !self.program_allowed(&program) {
            return self.ask_to_allow(full, file, "toml".to_string(), program, origin);
        }
        self.launch(full, file, program, origin);
    }

    /// Opens an image element's file of the current scene in its program.
    /// Problems go to `origin`. Nothing in the document changes.
    pub fn open_file(&mut self, id: &ElementId, origin: Origin) {
        let scene = self.current_scene.clone();
        self.open_file_in(&scene, id, origin);
    }

    /// Opens an image element's file of any scene in its program.
    pub fn open_file_in(&mut self, scene: &ff2_core::SceneId, id: &ElementId, origin: Origin) {
        let path = self
            .document
            .scene(scene)
            .and_then(|scene| scene.element(id))
            .and_then(|element| match element.kind() {
                ElementKind::Image(image) => Some(image.path().to_string()),
                _ => None,
            });
        let Some(path) = path else {
            return self.report_open(&origin, format!("{id} is not an image."));
        };
        let full = image_file(&self.context, &path);
        let file = std::path::absolute(&full).unwrap_or(full.clone());
        let name = display_name(&file);
        if !file.is_file() {
            return self.report_open(&origin, format!("{name} cannot be found."));
        }
        let extension = extension_of(&file);
        let editors = self.document.settings().editors.clone();
        let Some(program) = program_for(&editors, &extension) else {
            return self.report_open(
                &origin,
                format!(
                    "No program is set for .{extension} files. Set one under [editors] in project.toml."
                ),
            );
        };
        if let Some(running) = self.watched.get(&full).and_then(|f| f.running.clone()) {
            return self.report_open(&origin, format!("{name} is already open in {running}."));
        }
        let from_project = editors.contains_key(&extension)
            && default_program(&extension).as_ref() != Some(&program);
        if from_project && !self.program_allowed(&program) {
            return self.ask_to_allow(full, file, extension, program, origin);
        }
        self.launch(full, file, program, origin);
    }

    fn project_folder(&self) -> PathBuf {
        let root = self.files.root();
        root.canonicalize().unwrap_or_else(|_| root.to_path_buf())
    }

    fn program_allowed(&mut self, program: &[String]) -> bool {
        let (allowed, problem) = self.launcher.is_allowed(&self.project_folder(), program);
        if let Some(problem) = problem {
            self.notice(crate::protocol::NoticeLevel::Warning, &problem, None);
        }
        allowed
    }

    /// Asks the author to allow a program the project names (FR-024a).
    fn ask_to_allow(
        &mut self,
        full: PathBuf,
        file: PathBuf,
        extension: String,
        program: Vec<String>,
        origin: Origin,
    ) {
        if self.pending_confirmation.is_some() {
            return self.report_open(
                &origin,
                "Another program is waiting for your answer.".to_string(),
            );
        }
        self.next_confirmation += 1;
        let request = self.next_confirmation;
        let (id, where_, bounds) = confirm_target(&origin);
        self.send(ServerMessage::ConfirmProgram {
            request,
            id,
            extension,
            program: program.clone(),
            origin: where_,
            bounds,
        });
        self.pending_confirmation = Some(PendingConfirmation {
            request,
            full,
            file,
            program,
            origin,
        });
    }

    /// Asks again for a new window.
    pub(crate) fn resend_confirmation(&mut self) {
        let Some(pending) = &self.pending_confirmation else {
            return;
        };
        let (id, origin, bounds) = confirm_target(&pending.origin);
        let message = ServerMessage::ConfirmProgram {
            request: pending.request,
            id,
            extension: extension_of(&pending.file),
            program: pending.program.clone(),
            origin,
            bounds,
        };
        self.send(message);
    }

    /// The author's answer to `ConfirmProgram`.
    pub fn confirm_program_answer(&mut self, request: u32, allow: bool) {
        let Some(pending) = self
            .pending_confirmation
            .take_if(|pending| pending.request == request)
        else {
            return;
        };
        let label = program_name(&pending.program);
        if !allow {
            return self.report_open(&pending.origin, format!("{label} was not started."));
        }
        if let Err(problem) = self
            .launcher
            .allow(&self.project_folder(), &pending.program)
        {
            let text = format!(
                "{label} is allowed this time only, as it could not be remembered: {problem}"
            );
            self.notice(crate::protocol::NoticeLevel::Warning, &text, None);
        }
        self.launch(pending.full, pending.file, pending.program, pending.origin);
    }

    /// Starts an allowed program for a file and records that it runs.
    pub(crate) fn launch(
        &mut self,
        full: PathBuf,
        file: PathBuf,
        program: Vec<String>,
        origin: Origin,
    ) {
        let label = program_name(&program);
        let Some(resolved) = self.launcher.resolve(&program[0]) else {
            return self.report_open(
                &origin,
                format!("Could not start {label}: it was not found"),
            );
        };
        if let Some(refusal) = self.launcher.snap_refusal(&resolved, &file, &label) {
            return self.report_open(&origin, refusal);
        }
        if let Err(error) = self.launcher.start(&resolved, &program, &file) {
            return self.report_open(&origin, format!("Could not start {label}: {error}"));
        }
        self.running_origins.insert(full.clone(), origin);
        if let Some(watched) = self.watched.get_mut(&full) {
            watched.running = Some(label);
            watched.opened = true;
        }
        self.publish_files();
    }

    /// Notes programs that have exited, and reports those that failed at once.
    pub fn poll_editor_exits(&mut self) {
        for exit in self.launcher.take_exits() {
            let full = self
                .watched
                .iter()
                .find(|(full, _)| std::path::absolute(full).ok().as_ref() == Some(&exit.file))
                .map(|(full, _)| full.clone());
            let origin = full.as_ref().and_then(|f| self.running_origins.remove(f));
            let label = full
                .as_ref()
                .and_then(|f| self.watched.get_mut(f))
                .and_then(|watched| watched.running.take());
            if !exit.success
                && exit.after < QUICK_EXIT
                && let (Some(origin), Some(label)) = (origin, label)
            {
                let code = exit.code.map_or("none".to_string(), |c| c.to_string());
                self.report_open(
                    &origin,
                    format!("{label} closed right after starting (exit code {code})."),
                );
            }
            self.publish_files();
        }
    }
}
