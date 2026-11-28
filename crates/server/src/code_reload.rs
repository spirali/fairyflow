//! The project's code in the session (feature 029): whether it may run, when it is loaded
//! again, and which folders are watched for it.
//!
//! Loading is a console job. A load waits for whatever it must not interrupt (a console
//! command, playback, presenting, a stale check, a gesture), and takes every change made by
//! then, so saves made while it waits or runs cause one more load.

use crate::console::{CodeLoad, CodeLoaded, CodeState, ConsoleJob, ConsoleState, TrustStatus};
use crate::protocol::{
    CodeLocation, CodeStateName, ConsoleLineKind, NoticeAction, NoticeLevel, ServerMessage,
};
use crate::session::Session;
use fairyflow_project::code;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The most folders watched for code; each one costs a watch.
pub const FOLDER_CAP: usize = 500;
const ENTRY_FILE: &str = "prologue.py";
const ABANDONED: &str = "The load of the project's code was abandoned";
const DECLINED: &str = "The project's code was not run. Its slides show their stored output.";
const SAVED_UNTRUSTED: &str =
    "prologue.py was saved. It will not run until the project's code is trusted.";

/// What a load waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waiting {
    Console,
    Playing,
    Presenting,
    /// Play or Present is preparing: their bake runs the project's functions.
    Bake,
    StaleCheck,
    Gesture,
}

/// The loads still to run.
#[derive(Debug, Default)]
pub(crate) struct CodeReload {
    /// Code files changed since the last load started.
    pub changed: BTreeSet<String>,
    /// The first unmet condition of a load that is due.
    pub waiting: Option<Waiting>,
    /// A load asked for by more than a save: the first one, or after the author trusted the
    /// project. The value says whether to record that trust.
    requested: Option<bool>,
    /// The files whose saving started the load that is running, for its line in the log.
    loading: BTreeSet<String>,
}

/// The folders and files of the project's code, as last walked.
#[derive(Debug, Default)]
pub(crate) struct CodeTree {
    folders: BTreeSet<PathBuf>,
    files: BTreeSet<String>,
    capped: bool,
    /// Changes whenever the folders may need watching anew.
    generation: u64,
}

impl CodeTree {
    pub(crate) fn scan(root: &Path) -> CodeTree {
        let found = code::scan(root, FOLDER_CAP);
        CodeTree {
            folders: found.folders,
            files: found.files.into_iter().map(|file| file.path).collect(),
            capped: found.capped,
            generation: 1,
        }
    }
}

fn cap_text() -> String {
    format!(
        "This project has more than {FOLDER_CAP} folders. Only {FOLDER_CAP} are watched, so \
         code saved in the others does not reload by itself."
    )
}

impl Session {
    // ---- the folders ------------------------------------------------------

    /// The folders to watch for code.
    pub fn code_folders(&self) -> &BTreeSet<PathBuf> {
        &self.code_tree.folders
    }

    /// Changes whenever `code_folders` must be given to the watcher again.
    pub fn code_folders_generation(&self) -> u64 {
        self.code_tree.generation
    }

    /// New folders are watched now: what was written in them before is taken as changed.
    pub fn code_folders_watched(&mut self) {
        let moved = self.walk_code();
        if !moved.is_empty() {
            self.files_changed(&moved);
        }
    }

    /// Walks the project again when `paths` include a folder that appeared, went or was
    /// replaced, and returns the code files that came or went with it. Plain saves walk
    /// nothing.
    pub(crate) fn refresh_code_folders(&mut self, paths: &[PathBuf]) -> Vec<PathBuf> {
        let root = self.files.root().to_path_buf();
        let real = root.canonicalize().unwrap_or_else(|_| root.clone());
        let folder_changed = paths.iter().any(|path| {
            let resolved = path
                .strip_prefix(&root)
                .map_or_else(|_| path.clone(), |rest| real.join(rest));
            path.is_dir() || (resolved != real && self.code_tree.folders.contains(&resolved))
        });
        for path in paths {
            if let Some(file) = code::code_path(&root, path) {
                if path.is_file() {
                    self.code_tree.files.insert(file);
                } else {
                    self.code_tree.files.remove(&file);
                }
            }
        }
        if !folder_changed {
            return Vec::new();
        }
        self.code_tree.generation += 1;
        self.walk_code()
    }

    fn walk_code(&mut self) -> Vec<PathBuf> {
        let root = self.files.root().to_path_buf();
        let found = CodeTree::scan(&root);
        let moved = found
            .files
            .symmetric_difference(&self.code_tree.files)
            .map(|file| root.join(file))
            .collect();
        if found.capped && !self.code_tree.capped {
            self.notice(NoticeLevel::Warning, &cap_text(), None);
        }
        if found.folders != self.code_tree.folders {
            self.code_tree.generation += 1;
        }
        self.code_tree.folders = found.folders;
        self.code_tree.files = found.files;
        self.code_tree.capped = found.capped;
        moved
    }

    /// Separates the project's code files from the other changed paths.
    pub(crate) fn split_code_paths(&self, paths: Vec<PathBuf>) -> (BTreeSet<String>, Vec<PathBuf>) {
        let root = self.files.root();
        let mut found = BTreeSet::new();
        let mut other = Vec::new();
        for path in paths {
            match code::code_path(root, &path) {
                Some(file) => {
                    found.insert(file);
                }
                None => other.push(path),
            }
        }
        (found, other)
    }

    // ---- the state --------------------------------------------------------

    fn code_status(&self) -> ServerMessage {
        let (state, error, location) = match &self.console.code {
            CodeState::Unknown | CodeState::Checking | CodeState::Loading => {
                (CodeStateName::Loading, None, None)
            }
            CodeState::NoCode => (CodeStateName::None, None, None),
            CodeState::AwaitingTrust { .. } | CodeState::Untrusted => {
                (CodeStateName::Untrusted, None, None)
            }
            CodeState::Loaded => (CodeStateName::Loaded, None, None),
            CodeState::Failed { error, location } => {
                (CodeStateName::Failed, Some(error.clone()), location.clone())
            }
        };
        ServerMessage::CodeStatus {
            state,
            error,
            location,
        }
    }

    fn set_code_state(&mut self, state: CodeState) {
        let before = self.code_status();
        self.console.code = state;
        let after = self.code_status();
        if after != before {
            self.send(after);
        }
    }

    fn ask_for_trust(&mut self) {
        let CodeState::AwaitingTrust { files, changes } = &self.console.code else {
            return;
        };
        let root = self.files.root();
        let folder = root
            .canonicalize()
            .unwrap_or_else(|_| root.to_path_buf())
            .display()
            .to_string();
        let question = ServerMessage::TrustQuestion {
            folder,
            files: files.clone(),
            changes: changes.clone(),
        };
        self.send(question);
    }

    /// A window connected: the first one starts the check, and each hears where the code
    /// stands.
    pub(crate) fn code_client_connected(&mut self) {
        if self.console.code == CodeState::Unknown {
            self.console.code = CodeState::Checking;
            self.queue_console_job(ConsoleJob::CheckTrust);
        }
        let status = self.code_status();
        self.send(status);
        self.ask_for_trust();
        if self.code_tree.capped {
            self.notice(NoticeLevel::Warning, &cap_text(), None);
        }
    }

    pub(crate) fn trust_checked(&mut self, status: TrustStatus) {
        // A command may have loaded the code while the check ran.
        if !matches!(
            self.console.code,
            CodeState::Checking | CodeState::AwaitingTrust { .. }
        ) {
            return;
        }
        // Changes seen while the check ran were made with the editor open.
        let seen = std::mem::take(&mut self.console.reload.changed);
        match status {
            TrustStatus::NoCode { known } => {
                self.console.trusted = known;
                if known && !seen.is_empty() {
                    self.queue_console_job(ConsoleJob::RecordFingerprints);
                }
                self.set_code_state(CodeState::NoCode);
            }
            TrustStatus::Trusted => {
                if !seen.is_empty() {
                    self.queue_console_job(ConsoleJob::RecordFingerprints);
                }
                self.request_code_load(false);
            }
            TrustStatus::Ask { files, changes } => {
                self.console.trusted = false;
                self.set_code_state(CodeState::AwaitingTrust { files, changes });
                self.ask_for_trust();
            }
        }
    }

    /// Loads the code as soon as nothing stands in the way; the folder is trusted from here on.
    fn request_code_load(&mut self, record_trust: bool) {
        self.console.trusted = true;
        let earlier = self.console.reload.requested.unwrap_or(false);
        self.console.reload.requested = Some(record_trust || earlier);
        self.set_code_state(CodeState::Loading);
        self.try_start_code_reload();
    }

    pub(crate) fn trust_answer(&mut self, trust: bool) {
        if !matches!(self.console.code, CodeState::AwaitingTrust { .. }) {
            return;
        }
        if trust {
            return self.request_code_load(true);
        }
        self.set_code_state(CodeState::Untrusted);
        self.notice(
            NoticeLevel::Info,
            DECLINED,
            Some(NoticeAction::TrustProject),
        );
    }

    /// "Trust project code", from the notice or the palette.
    pub(crate) fn trust_project(&mut self) {
        if matches!(
            self.console.code,
            CodeState::AwaitingTrust { .. } | CodeState::Untrusted | CodeState::NoCode
        ) {
            self.request_code_load(true);
        }
    }

    /// Stops trusting the project (FR-016): what is registered stays, and nothing reloads.
    pub(crate) fn withdraw_trust(&mut self) {
        let without_code = self.console.code == CodeState::NoCode;
        let running = matches!(
            self.console.code,
            CodeState::Loading | CodeState::Loaded | CodeState::Failed { .. }
        );
        if !(running || without_code && self.console.trusted) {
            return;
        }
        self.queue_console_job(ConsoleJob::WithdrawTrust);
        self.console.trusted = false;
        self.console.reload.requested = None;
        self.console.reload.changed.clear();
        if running {
            self.set_code_state(CodeState::Untrusted);
        }
    }

    /// The in-app editor wrote prologue.py. It is a save like any other (FR-017).
    pub(crate) fn prologue_saved(&mut self, path: PathBuf) {
        if matches!(
            self.console.code,
            CodeState::AwaitingTrust { .. } | CodeState::Untrusted
        ) {
            self.notice(
                NoticeLevel::Warning,
                SAVED_UNTRUSTED,
                Some(NoticeAction::TrustProject),
            );
        }
        // The watcher reports the save. Without one, this does.
        if self.cannot_watch() {
            self.files_changed(&[path]);
        }
    }

    // ---- loading ----------------------------------------------------------

    /// Code files changed (R-05). In a trusted project they are accepted and loaded.
    pub(crate) fn code_changed(&mut self, files: BTreeSet<String>) {
        match self.console.code {
            CodeState::Loading | CodeState::Loaded | CodeState::Failed { .. } => {
                self.queue_console_job(ConsoleJob::RecordFingerprints);
                self.console.reload.changed.extend(files);
                self.try_start_code_reload();
            }
            CodeState::Checking => self.console.reload.changed.extend(files),
            CodeState::NoCode => {
                if self.console.trusted {
                    self.queue_console_job(ConsoleJob::RecordFingerprints);
                }
                if self.files.root().join(ENTRY_FILE).is_file() {
                    self.set_code_state(CodeState::Checking);
                    self.queue_console_job(ConsoleJob::CheckTrust);
                }
            }
            // The question lists what is there now.
            CodeState::AwaitingTrust { .. } => self.queue_console_job(ConsoleJob::CheckTrust),
            CodeState::Unknown | CodeState::Untrusted => {}
        }
    }

    fn reload_blocker(&self) -> Option<Waiting> {
        if self.console_stuck() {
            Some(Waiting::Console)
        } else if self.is_playing() {
            Some(Waiting::Playing)
        } else if self.present.is_playing() {
            Some(Waiting::Presenting)
        } else if !self.baking.nothing_waiting() {
            Some(Waiting::Bake)
        } else if self.stale_check_running() {
            Some(Waiting::StaleCheck)
        } else if self.gesture.is_some()
            || self.panel_gesture.is_some()
            || self.key_gesture.is_some()
        {
            Some(Waiting::Gesture)
        } else {
            None
        }
    }

    /// Starts the load that is due, if nothing stands in its way. Cheap when none is.
    pub fn try_start_code_reload(&mut self) {
        let due = match self.console.code {
            CodeState::Loading => self.console.reload.requested.is_some(),
            CodeState::Loaded | CodeState::Failed { .. } => !self.console.reload.changed.is_empty(),
            _ => false,
        };
        let blocker = due.then(|| self.reload_blocker()).flatten();
        if blocker != self.console.reload.waiting {
            self.console.reload.waiting = blocker;
            if let Some(waiting) = blocker {
                tracing::debug!("a load of the project's code waits for {waiting:?}");
            }
        }
        if !due || blocker.is_some() {
            return;
        }
        let requested = self.console.reload.requested.take();
        let changed = std::mem::take(&mut self.console.reload.changed);
        // A load the author asked for needs no line saying that files were reloaded.
        self.console.reload.loading = match requested {
            Some(_) => BTreeSet::new(),
            None => changed.clone(),
        };
        self.set_code_state(CodeState::Loading);
        self.start_code_load(requested.unwrap_or(false), changed.into_iter().collect());
    }

    /// What a load waits for, for tests.
    #[doc(hidden)]
    pub fn code_reload_waiting_for_tests(&self) -> Option<Waiting> {
        self.console.reload.waiting
    }

    pub(crate) fn code_loaded(&mut self, loaded: CodeLoaded) {
        if self.console.state == ConsoleState::Abandoned {
            self.code_load_abandoned();
            return self.finish_console_activity();
        }
        if !loaded.output.is_empty() {
            self.console_line(ConsoleLineKind::Output, loaded.output.trim_end());
        }
        for warning in &loaded.warnings {
            self.console_line(ConsoleLineKind::Warning, warning.clone());
        }
        let reloaded = std::mem::take(&mut self.console.reload.loading);
        // A withdrawn or newly requested load leaves the state to what came after it.
        let current =
            self.console.code == CodeState::Loading && self.console.reload.requested.is_none();
        match loaded.error {
            Some(error) => {
                let location = loaded.locations.last().cloned();
                let summary = summary_line(&error);
                self.problem(&match &location {
                    Some(at) => format!("{} line {}: {summary}", at.file, at.line),
                    None => summary.clone(),
                });
                self.console_line_at(ConsoleLineKind::Error, error, loaded.locations);
                if current {
                    self.set_code_state(CodeState::Failed {
                        error: summary,
                        location,
                    });
                }
            }
            None => {
                if !reloaded.is_empty() {
                    let files: Vec<String> = reloaded.into_iter().collect();
                    let text = format!("Reloaded {}", files.join(", "));
                    self.console_line(ConsoleLineKind::Result, text);
                }
                if current {
                    self.set_code_state(if loaded.no_code {
                        CodeState::NoCode
                    } else {
                        CodeState::Loaded
                    });
                }
            }
        }
        self.finish_console_activity();
    }

    pub(crate) fn code_load_abandoned(&mut self) {
        if self.console.code == CodeState::Loading {
            self.set_code_state(CodeState::Failed {
                error: ABANDONED.to_string(),
                location: None,
            });
        }
    }

    /// A command ran `reload_prologue()`, which loaded everything and trusted the folder.
    pub(crate) fn command_loaded_code(&mut self, load: &CodeLoad) {
        self.console.trusted = load.trusted;
        self.console.reload.requested = None;
        self.console.reload.changed.clear();
        self.set_code_state(match &load.error {
            Some(error) => CodeState::Failed {
                error: summary_line(error),
                location: load.locations.last().cloned(),
            },
            None => CodeState::Loaded,
        });
    }
}

/// A place as errors write one, from the file's name and the text that starts with the line.
/// Project files are written from the project folder, and files outside it in full, so only a
/// relative path is one of the project's.
fn place(file: &str, rest: &str) -> Option<CodeLocation> {
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let relative = file.ends_with(".py") && !file.starts_with(['/', '<']);
    let line = digits.parse().ok()?;
    relative.then(|| CodeLocation {
        file: file.to_string(),
        line,
    })
}

/// The `(file.py:3)` summaries in `text`, each with where it is.
fn bracketed(text: &str) -> impl DoubleEndedIterator<Item = (usize, CodeLocation)> {
    let found: Vec<_> = text
        .match_indices(".py:")
        .filter_map(|(at, _)| {
            let start = text[..at].rfind('(')? + 1;
            let end = at + ".py".len();
            let rest = &text[end + 1..];
            let after = rest.find(|c: char| !c.is_ascii_digit())?;
            if !rest[after..].starts_with(')') {
                return None;
            }
            Some((start, place(&text[start..end], rest)?))
        })
        .collect();
    found.into_iter()
}

/// The traceback frames in `text`, `File "file.py", line 3`, each with where it is.
fn frames(text: &str) -> impl DoubleEndedIterator<Item = (usize, CodeLocation)> {
    let found: Vec<_> = text
        .match_indices("File \"")
        .filter_map(|(at, mark)| {
            let (file, rest) = text[at + mark.len()..].split_once("\", line ")?;
            Some((at, place(file, rest)?))
        })
        .collect();
    found.into_iter()
}

/// Every place in project code that `text` names, in the order written.
pub(crate) fn locations_in(text: &str) -> Vec<CodeLocation> {
    let mut found: Vec<_> = frames(text).chain(bracketed(text)).collect();
    found.sort_by_key(|(at, _)| *at);
    found.into_iter().map(|(_, location)| location).collect()
}

/// The one place to link for `text`: a summary in parentheses ends the message it belongs to,
/// so it wins over frames; otherwise the innermost frame.
pub(crate) fn location_in(text: &str) -> Option<CodeLocation> {
    bracketed(text)
        .next_back()
        .or_else(|| frames(text).next_back())
        .map(|(_, location)| location)
}

/// The line of a traceback that says what went wrong.
fn summary_line(error: &str) -> String {
    error
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or(error)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Option<(String, u32)> {
        location_in(text).map(|l| (l.file, l.line))
    }

    #[test]
    fn a_place_in_project_code_is_read_from_an_error() {
        let traceback = "generator 'a': Traceback (most recent call last):\n  File \"parts/a.py\", line 4, in a\n  File \"/usr/lib/json.py\", line 9, in loads\nValueError: no";
        assert_eq!(found(traceback), Some(("parts/a.py".to_string(), 4)));
        assert_eq!(
            found(&format!("{traceback} (parts/b.py:7)")),
            Some(("parts/b.py".to_string(), 7))
        );
        assert_eq!(
            found("rect1.y: ValueError: no (prologue.py:12)"),
            Some(("prologue.py".to_string(), 12))
        );
        assert_eq!(found("see (/usr/lib/x.py:3)"), None);
        assert_eq!(found("File \"<console>\", line 1"), None);
        assert_eq!(found("copy a.py: it is (new)"), None);
        assert_eq!(found("(é.py:2)"), Some(("é.py".to_string(), 2)));
        let all: Vec<_> = locations_in(&format!("{traceback} (parts/b.py:7)"))
            .into_iter()
            .map(|l| (l.file, l.line))
            .collect();
        assert_eq!(
            all,
            [("parts/a.py".to_string(), 4), ("parts/b.py".to_string(), 7)]
        );
    }
}
