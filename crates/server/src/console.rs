//! Running console commands. The session stays free of Python: it issues jobs
//! to a backend on another thread and applies the replies, in order.

use crate::protocol::{
    CodeLocation, ConsoleLineKind, ConsoleStateName, ElementBounds, FileChange, ServerMessage,
};
use crate::session::Session;
use fairyflow_core::{Document, ElementId, IdAllocator, Op, SceneId, Transaction};
use fairyflow_project::history;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const BUSY: &str = "A console command is running";
const ABANDON_AFTER: Duration = Duration::from_secs(2);
const ABANDONED_TEXT: &str = "Command abandoned. It cannot be stopped, and its changes were \
discarded. The console is unavailable until it ends.";

/// What a command works from. Everything is a copy.
#[derive(Clone)]
pub struct ConsoleInput {
    pub document: std::sync::Arc<Document>,
    pub context: std::sync::Arc<fairyflow_raster::RenderContext>,
    pub allocator: IdAllocator,
    pub current_scene: SceneId,
    pub selection: Vec<ElementId>,
    /// The playhead's segment position and milliseconds.
    pub playhead: (usize, f64),
    pub record: bool,
    /// The editor clipboard as a serialized `fairyflow_core::copy::Clip`, when something was copied.
    pub clipboard: Option<String>,
    /// The components marked stale in every scene, with the reason as `s.stale` prints it
    /// (feature 023).
    pub stale: Vec<(SceneId, ElementId, String)>,
}

pub enum ConsoleJob {
    Run {
        text: String,
        input: Box<ConsoleInput>,
    },
    Preview {
        seq: u64,
        text: String,
        input: Box<ConsoleInput>,
    },
    Complete {
        seq: u64,
        text: String,
        cursor: usize,
        input: Box<ConsoleInput>,
    },
    /// Runs a GUI-built command on a copy of the document and returns its ops without
    /// committing, echoing or writing history (research R-12).
    DryRun {
        seq: u64,
        text: String,
        input: Box<ConsoleInput>,
    },
    /// Whether the project's code may run now, replied with `Trust` (feature 029).
    CheckTrust,
    /// Loads the project's code, replied with `CodeLoaded`. `trust` records the author's
    /// answer first; `changed` names the files whose saving asked for the load.
    LoadCode {
        trust: bool,
        changed: Vec<String>,
        input: Box<ConsoleInput>,
    },
    /// Forgets the trust in the project, replied with `Done`.
    WithdrawTrust,
    /// Notes the code of a trusted project as it is now, replied with `Done`.
    RecordFingerprints,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandStatus {
    Ok,
    Error,
    Interrupted,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum CommandRequest {
    #[default]
    None,
    Undo,
    Redo,
    Open(SceneId),
    /// Open project.toml in its program, after the command's edits.
    EditSettings,
    /// `project.edit_prologue()`: opens prologue.py in the editor (feature 012).
    EditPrologue,
}

#[derive(Debug, Clone)]
pub struct CommandResult {
    pub status: CommandStatus,
    pub output: String,
    pub error: Option<String>,
    pub ops: Vec<Op>,
    pub allocator: IdAllocator,
    pub request: CommandRequest,
    pub summary: Option<String>,
    /// What the command removed without being asked to; the editor offers Undo when it is not
    /// empty (feature 024, FR-017a).
    pub side_effects: Vec<fairyflow_core::SideEffect>,
    /// Scenes whose history should be copied, as (from, to).
    pub copy_history: Vec<(SceneId, SceneId)>,
    /// What the command selected, if it selected anything.
    pub selection: Option<Vec<String>>,
    /// Where the command left the playhead, if it moved it.
    pub playhead: Option<(usize, f64)>,
    /// Image elements to open in their programs once the command has succeeded.
    pub open_files: Vec<(SceneId, ElementId)>,
    /// Files the command created, deleted again if it fails.
    pub created_files: Vec<PathBuf>,
    /// A new clipboard (a serialized `Clip`) when the command copied or cut, stored only if the
    /// command succeeds.
    pub clipboard: Option<String>,
    /// The command was told to go ahead where regenerating a component removes children that
    /// expressions refer to (`force=True`).
    pub force: bool,
    /// Components to generate again with the current code (`s.regenerate()`,
    /// `ff.update_stale()`), in the same step as the command's other changes.
    pub regenerate: Vec<(SceneId, ElementId)>,
    /// The places in project code `error` names, the innermost last.
    pub locations: Vec<CodeLocation>,
    /// How the code loaded, when the command ran `reload_prologue()`.
    pub code_load: Option<CodeLoad>,
}

/// A load of the project's code that a console command made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeLoad {
    /// The command trusted the project folder.
    pub trusted: bool,
    pub error: Option<String>,
    pub locations: Vec<CodeLocation>,
}

/// The answer to `CheckTrust`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrustStatus {
    /// No prologue.py. `known` means the folder is trusted and its code is as it was.
    NoCode {
        known: bool,
    },
    Trusted,
    /// `changes` is empty for a folder that was never trusted.
    Ask {
        files: Vec<String>,
        changes: Vec<FileChange>,
    },
}

/// The reply to `LoadCode`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CodeLoaded {
    pub output: String,
    pub error: Option<String>,
    pub locations: Vec<CodeLocation>,
    pub warnings: Vec<String>,
    /// There was no prologue.py to load.
    pub no_code: bool,
}

pub enum ConsoleReply {
    Result(Box<CommandResult>),
    Preview {
        seq: u64,
        ids: Vec<ElementId>,
    },
    Completions {
        seq: u64,
        from: usize,
        items: Vec<String>,
    },
    DryRun {
        seq: u64,
        result: Result<Vec<Op>, String>,
    },
    Trust(TrustStatus),
    CodeLoaded(CodeLoaded),
    Done,
}

/// Stops the running command. Safe to call from any thread.
pub trait Interrupter: Send {
    fn interrupt(&self);
}

impl<T: Interrupter + Sync> Interrupter for Arc<T> {
    fn interrupt(&self) {
        (**self).interrupt();
    }
}

/// The Python side of the console, driven from one dedicated thread.
pub trait ConsoleBackend: Send + 'static {
    fn start(&mut self);
    fn handle(&mut self, job: ConsoleJob) -> ConsoleReply;
    fn interrupter(&self) -> Box<dyn Interrupter>;
    /// The functions expressions may call (feature 021). Taken before `start`, so a backend
    /// that sets itself up in `start` answers "missing function" until it has.
    fn calls(&self) -> Arc<dyn fairyflow_core::Calls + Send + Sync> {
        Arc::new(fairyflow_core::NoCalls)
    }
    /// The generators of programmable components (feature 023). Like `calls`, taken before
    /// `start`.
    fn generators(&self) -> Arc<dyn fairyflow_core::component::Generators + Send + Sync> {
        Arc::new(fairyflow_core::component::NoGenerators)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ConsoleState {
    #[default]
    Idle,
    Running,
    Interrupted {
        at: Instant,
    },
    Abandoned,
}

/// Where the project's code stands (feature 029, data-model "Code state").
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) enum CodeState {
    /// No window has connected yet.
    #[default]
    Unknown,
    Checking,
    NoCode,
    AwaitingTrust {
        files: Vec<String>,
        changes: Vec<FileChange>,
    },
    Untrusted,
    /// A load is running, or waits for what it must not interrupt.
    Loading,
    Loaded,
    Failed {
        error: String,
        location: Option<CodeLocation>,
    },
}

/// What to do after a GUI-built command (research R-01, R-11).
#[derive(Debug, Clone, Default)]
pub(crate) struct GuiAfter {
    /// A notice with Undo to show when it succeeds, such as "relation removed".
    pub notice: Option<String>,
    /// Where to show a failure, instead of a panel field: next to this element.
    pub error_at: Option<ElementId>,
    /// Sends `tool_finished` for the element the command selected.
    pub tool: Option<crate::protocol::Tool>,
    /// Shows what the command printed (a copy's report) as a notice.
    pub notice_output: bool,
    /// Echoes nothing when the command changed nothing, such as a reorder at the edge.
    pub quiet_if_unchanged: bool,
    /// Selects the top-level element the command inserted (an empty row or column).
    pub select_created: bool,
}

#[derive(Default)]
pub(crate) struct ConsoleControl {
    pub state: ConsoleState,
    jobs: Vec<ConsoleJob>,
    interrupt: bool,
    pub deferred_files: Vec<PathBuf>,
    pub(crate) code: CodeState,
    /// The project folder is trusted, so changes to its code made now are accepted.
    pub(crate) trusted: bool,
    pub(crate) reload: crate::code_reload::CodeReload,
    /// The command being run and the scene current when it started.
    active: Option<(String, SceneId)>,
    /// Set while the running command came from the properties panel: the request to answer.
    panel_request: Option<u32>,
    /// Why the last command's changes were refused because they would break references.
    last_break: Option<String>,
    /// What to do once a GUI-built command finishes, set by its caller.
    pub(crate) gui_after: Option<GuiAfter>,
    /// The dry run in flight, if any, and the latest one waiting behind it.
    dry_in_flight: bool,
    pending_dry: Option<(u64, String)>,
    preview_seq: u64,
    preview_in_flight: bool,
    pending_preview: Option<String>,
    complete_seq: u64,
}

fn seconds_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Session {
    /// True while GUI edits must wait for a command.
    pub fn console_busy(&self) -> bool {
        matches!(
            self.console.state,
            ConsoleState::Running | ConsoleState::Interrupted { .. }
        )
    }

    /// True if the Python thread is still occupied.
    pub fn console_stuck(&self) -> bool {
        self.console.state != ConsoleState::Idle
    }

    fn console_input(&self) -> Box<ConsoleInput> {
        Box::new(ConsoleInput {
            document: self.document.clone(),
            context: self.context.clone(),
            allocator: self.id_allocator.clone(),
            current_scene: self.current_scene.clone(),
            selection: self.selection.clone(),
            playhead: (self.timeline.index(), self.timeline.ms()),
            record: self.timeline.record,
            clipboard: self
                .clipboard
                .as_ref()
                .and_then(|clip| serde_json::to_string(clip).ok()),
            stale: self
                .stale_marks()
                .iter()
                .map(|((scene, id), reason)| (scene.clone(), *id, reason.text().to_string()))
                .collect(),
        })
    }

    pub(crate) fn console_line(&mut self, kind: ConsoleLineKind, text: impl Into<String>) {
        self.console_line_at(kind, text, Vec::new());
    }

    /// A console line that names places in project code.
    pub(crate) fn console_line_at(
        &mut self,
        kind: ConsoleLineKind,
        text: impl Into<String>,
        mut locations: Vec<CodeLocation>,
    ) {
        let text = text.into();
        // An error the editor words itself names its places only in the text.
        if locations.is_empty() && kind == ConsoleLineKind::Error {
            locations = crate::code_reload::locations_in(&text);
        }
        self.send(ServerMessage::ConsoleLine {
            kind,
            text,
            locations,
        });
    }

    pub(crate) fn queue_console_job(&mut self, job: ConsoleJob) {
        self.console.jobs.push(job);
    }

    /// Makes the console busy with a load of the project's code.
    pub(crate) fn start_code_load(&mut self, trust: bool, changed: Vec<String>) {
        self.console.state = ConsoleState::Running;
        self.publish_console_state();
        let job = ConsoleJob::LoadCode {
            trust,
            changed,
            input: self.console_input(),
        };
        self.console.jobs.push(job);
    }

    fn publish_console_state(&mut self) {
        let state = match self.console.state {
            ConsoleState::Idle => ConsoleStateName::Idle,
            ConsoleState::Running => ConsoleStateName::Running,
            ConsoleState::Interrupted { .. } => ConsoleStateName::Interrupted,
            ConsoleState::Abandoned => ConsoleStateName::Abandoned,
        };
        self.send(ServerMessage::ConsoleState { state });
        // The next frame publishes the panel's view anyway; evaluating for it now would only
        // delay that frame.
        if !self.frame_requested() {
            self.publish_properties();
        }
    }

    pub(crate) fn console_client_connected(&mut self) {
        self.publish_console_state();
        self.code_client_connected();
    }

    pub fn take_console_jobs(&mut self) -> Vec<ConsoleJob> {
        std::mem::take(&mut self.console.jobs)
    }

    pub fn take_console_interrupt(&mut self) -> bool {
        std::mem::take(&mut self.console.interrupt)
    }

    /// When an interrupted command will be abandoned.
    pub fn console_deadline(&self) -> Option<Instant> {
        match self.console.state {
            ConsoleState::Interrupted { at } => Some(at + ABANDON_AFTER),
            _ => None,
        }
    }

    pub fn console_tick(&mut self, now: Instant) {
        if let ConsoleState::Interrupted { at } = self.console.state
            && now >= at + ABANDON_AFTER
        {
            self.console.state = ConsoleState::Abandoned;
            self.console_line(ConsoleLineKind::Warning, ABANDONED_TEXT);
            self.code_load_abandoned();
            self.publish_console_state();
            self.load_deferred_files();
        }
    }

    fn load_deferred_files(&mut self) {
        let paths = std::mem::take(&mut self.console.deferred_files);
        if !paths.is_empty() {
            self.files_changed(&paths);
        }
    }

    pub(crate) fn finish_console_activity(&mut self) {
        self.console.state = ConsoleState::Idle;
        self.console.active = None;
        self.console.panel_request = None;
        self.console.gui_after = None;
        if self.panel_pending.take().is_some() {
            self.request_frame();
        }
        self.publish_console_state();
        // What the activity registered shows now, before another load can make the console
        // busy again.
        self.poll_function_changes();
        self.poll_generator_changes();
        self.load_deferred_files();
        self.apply_pending_images();
        self.try_start_code_reload();
    }

    pub(crate) fn console_run(&mut self, text: String) {
        if self.console.state != ConsoleState::Idle {
            return self.refuse("console_run", BUSY);
        }
        if text.trim().is_empty() {
            return;
        }
        self.clear_preview();
        self.cancel_gesture();
        self.commit_editor();
        self.console.state = ConsoleState::Running;
        self.console.active = Some((text.clone(), self.current_scene.clone()));
        self.console_line(ConsoleLineKind::Command, text.clone());
        self.publish_console_state();
        let job = ConsoleJob::Run {
            text,
            input: self.console_input(),
        };
        self.console.jobs.push(job);
    }

    /// Runs a command made from a properties-panel change (research R-01). It is echoed as a
    /// GUI action when it succeeds; when it fails, its error goes back to the panel field.
    pub(crate) fn console_run_panel(&mut self, text: String, request: u32) {
        if self.console.state != ConsoleState::Idle {
            return self.send(ServerMessage::PropertyError {
                request,
                text: BUSY.to_string(),
            });
        }
        self.clear_preview();
        self.cancel_gesture();
        self.commit_editor();
        self.console.state = ConsoleState::Running;
        self.console.active = Some((text.clone(), self.current_scene.clone()));
        self.console.panel_request = Some(request);
        let job = ConsoleJob::Run {
            text,
            input: self.console_input(),
        };
        self.console.jobs.push(job);
    }

    /// Announces a panel command's running state, once its preview frame is requested.
    pub(crate) fn publish_console_state_for_panel(&mut self) {
        self.publish_console_state();
    }

    pub(crate) fn console_interrupt(&mut self) {
        if self.console.state == ConsoleState::Running {
            self.console.state = ConsoleState::Interrupted { at: Instant::now() };
            self.console.interrupt = true;
            self.publish_console_state();
        }
    }

    fn clear_preview(&mut self) {
        self.console.pending_preview = None;
        self.console.preview_seq += 1;
        self.send(ServerMessage::ConsolePreview { bounds: Vec::new() });
    }

    pub(crate) fn console_preview(&mut self, text: String) {
        if text.trim().is_empty() {
            return self.clear_preview();
        }
        if self.console.state != ConsoleState::Idle {
            return;
        }
        if self.console.preview_in_flight {
            self.console.pending_preview = Some(text);
        } else {
            self.dispatch_preview(text);
        }
    }

    fn dispatch_preview(&mut self, text: String) {
        self.console.preview_seq += 1;
        self.console.preview_in_flight = true;
        let job = ConsoleJob::Preview {
            seq: self.console.preview_seq,
            text,
            input: self.console_input(),
        };
        self.console.jobs.push(job);
    }

    pub(crate) fn console_complete(&mut self, text: String, cursor: usize) {
        if self.console.state != ConsoleState::Idle {
            return self.send(ServerMessage::ConsoleCompletions {
                from: cursor as u32,
                items: Vec::new(),
            });
        }
        self.console.complete_seq += 1;
        let job = ConsoleJob::Complete {
            seq: self.console.complete_seq,
            text,
            cursor,
            input: self.console_input(),
        };
        self.console.jobs.push(job);
    }

    pub(crate) fn console_send_history(&mut self) {
        let scene = self.current_scene.clone();
        match history::read(self.files.root(), &scene) {
            Ok(read) => {
                if read.skipped > 0 {
                    let text = format!("Skipped {} damaged history entries", read.skipped);
                    self.console_line(ConsoleLineKind::Warning, text);
                }
                self.send(ServerMessage::ConsoleHistory {
                    scene: scene.to_string(),
                    entries: read.entries.into_iter().map(|e| e.text).collect(),
                });
            }
            Err(error) => {
                let text = format!("Could not read the history: {error}");
                self.console_line(ConsoleLineKind::Warning, text);
            }
        }
    }

    /// Runs a dry run of `text` while the console is idle; only the latest one counts.
    pub(crate) fn console_dry_run(&mut self, seq: u64, text: String) {
        if self.console.state != ConsoleState::Idle {
            return;
        }
        if self.console.dry_in_flight {
            self.console.pending_dry = Some((seq, text));
            return;
        }
        self.console.dry_in_flight = true;
        let job = ConsoleJob::DryRun {
            seq,
            text,
            input: self.console_input(),
        };
        self.console.jobs.push(job);
    }

    fn dry_run_reply(&mut self, seq: u64, result: Result<Vec<Op>, String>) {
        self.console.dry_in_flight = false;
        if let Some((next, text)) = self.console.pending_dry.take() {
            // A newer request is waiting: this answer is already out of date.
            return self.console_dry_run(next, text);
        }
        self.dry_run_finished(seq, result);
    }

    pub fn console_reply(&mut self, reply: ConsoleReply) {
        match reply {
            ConsoleReply::DryRun { seq, result } => self.dry_run_reply(seq, result),
            ConsoleReply::Result(result) => self.command_finished(*result),
            ConsoleReply::Preview { seq, ids } => self.preview_finished(seq, ids),
            ConsoleReply::Completions { seq, from, items } => {
                if seq == self.console.complete_seq {
                    self.send(ServerMessage::ConsoleCompletions {
                        from: from as u32,
                        items,
                    });
                }
            }
            ConsoleReply::Trust(status) => self.trust_checked(status),
            ConsoleReply::CodeLoaded(loaded) => self.code_loaded(loaded),
            ConsoleReply::Done => {}
        }
    }

    fn command_finished(&mut self, result: CommandResult) {
        if self.console.state == ConsoleState::Abandoned {
            return self.finish_console_activity();
        }
        let active = self.console.active.clone();
        let created = result.created_files.clone();
        if let Some(load) = &result.code_load {
            self.command_loaded_code(load);
        }
        if let Some(request) = self.console.panel_request {
            return self.panel_command_finished(result, active, request);
        }
        if !result.output.is_empty() {
            let text = result.output.trim_end().to_string();
            self.console_line(ConsoleLineKind::Output, text);
        }
        let ok = match result.status {
            CommandStatus::Ok => self.command_succeeded(result, active),
            CommandStatus::Interrupted => {
                self.console_line(ConsoleLineKind::Error, "Interrupted");
                false
            }
            CommandStatus::Error => {
                let text = result.error.unwrap_or_else(|| "Error".to_string());
                self.console_line_at(ConsoleLineKind::Error, text, result.locations);
                false
            }
        };
        if !ok {
            // Nothing uses a file made by a command that changed nothing.
            for file in created {
                let _ = std::fs::remove_file(file);
            }
        }
        self.send(ServerMessage::ConsoleFinished { ok });
        self.finish_console_activity();
    }

    fn panel_command_finished(
        &mut self,
        result: CommandResult,
        active: Option<(String, SceneId)>,
        request: u32,
    ) {
        let created = result.created_files.clone();
        let text = active.map(|(text, _)| text).unwrap_or_default();
        let after = self.console.gui_after.take().unwrap_or_default();
        let pending = self.panel_pending.take();
        if pending.is_some() {
            self.request_frame();
        }
        let ok = match result.status {
            CommandStatus::Ok => {
                let output = result.output.clone();
                let ops = result.ops.clone();
                let mut plain = result;
                plain.summary = None;
                self.console.last_break = None;
                let ok = self.command_succeeded(plain, None);
                if let Some(refusal) = self.console.last_break.take() {
                    self.offer_break(&refusal, &text);
                }
                // The preview already shows exactly this, so no new frame is needed.
                if ok
                    && pending
                        .as_ref()
                        .is_some_and(|scene| scene == self.current())
                {
                    self.skip_frame();
                }
                if ok {
                    if !(after.quiet_if_unchanged && ops.is_empty()) {
                        self.echo(text);
                    }
                    if after.select_created
                        && let Some(id) = ops.iter().rev().find_map(|op| match op {
                            Op::InsertElement {
                                parent: None,
                                element,
                                ..
                            } => Some(*element.id()),
                            _ => None,
                        })
                    {
                        self.select(&[id]);
                    }
                    self.send(ServerMessage::PropertyApplied { request });
                    if after.notice_output && !output.trim().is_empty() {
                        self.notice(crate::protocol::NoticeLevel::Info, output.trim(), None);
                    }
                    if let Some(notice) = &after.notice {
                        self.notice(
                            crate::protocol::NoticeLevel::Info,
                            notice,
                            Some(crate::protocol::NoticeAction::Undo),
                        );
                    }
                    if let (Some(tool), Some(id)) = (after.tool, self.selection.first().cloned()) {
                        self.tool_finished(&id, tool);
                    }
                } else {
                    self.send(ServerMessage::PropertyError {
                        request,
                        text: "The change could not be applied".to_string(),
                    });
                }
                ok
            }
            CommandStatus::Interrupted => {
                self.send(ServerMessage::PropertyError {
                    request,
                    text: "Interrupted".to_string(),
                });
                false
            }
            CommandStatus::Error => {
                let text = result.error.unwrap_or_else(|| "Error".to_string());
                let line = text.lines().last().unwrap_or("Error").to_string();
                if let Some(id) = &after.error_at {
                    let bounds = self.element_bounds(id);
                    self.send(ServerMessage::ElementMessage {
                        id: id.to_string(),
                        text: line.clone(),
                        bounds,
                    });
                }
                self.send(ServerMessage::PropertyError {
                    request,
                    text: line,
                });
                false
            }
        };
        if !ok {
            for file in created {
                let _ = std::fs::remove_file(file);
            }
        }
        self.finish_console_activity();
        self.publish_properties();
    }

    /// Applies a successful run. Returns false if its changes could not be committed.
    fn command_succeeded(
        &mut self,
        result: CommandResult,
        active: Option<(String, SceneId)>,
    ) -> bool {
        if !result.ops.is_empty() || !result.regenerate.is_empty() {
            if let Err(error) = self.check_function_bindings(&result.ops) {
                self.console_line(ConsoleLineKind::Error, error.to_string());
                return false;
            }
            let mut ops = result.ops;
            let mut allocator = result.allocator;
            if let Err(error) = self.refresh_components_with(
                &mut ops,
                &mut allocator,
                result.force,
                &result.regenerate,
            ) {
                if matches!(error, crate::components::Refusal::WouldBreak { .. }) {
                    self.console.last_break = Some(error.to_string());
                }
                self.console_line(ConsoleLineKind::Error, error.to_string());
                return false;
            }
            // The console checks its own ops as it makes them; regenerated output is new here.
            if let Err(error) = self.check_math(&ops) {
                self.console_line(ConsoleLineKind::Error, error.to_string());
                return false;
            }
            // Generated again with output equal to what is stored: up to date, with no step.
            self.regenerated_unchanged(&result.regenerate);
            if !ops.is_empty() {
                let transaction = Transaction::new(ops);
                match self
                    .history
                    .commit(Arc::make_mut(&mut self.document), transaction.clone())
                {
                    Ok(()) => {
                        self.id_allocator = allocator;
                        self.after_change(&transaction);
                    }
                    Err(error) => {
                        self.console_line(ConsoleLineKind::Error, error.to_string());
                        return false;
                    }
                }
            }
        }
        for (from, to) in &result.copy_history {
            self.copy_history(from, to);
        }
        for (scene, id) in &result.open_files {
            self.open_file_in(scene, id, crate::external_editor::Origin::Console);
        }
        match result.request {
            CommandRequest::None => {}
            CommandRequest::Undo => self.undo(),
            CommandRequest::Redo => self.redo(),
            CommandRequest::EditSettings => {
                self.open_project_file(crate::protocol::ProjectFile::Settings);
            }
            CommandRequest::EditPrologue => {
                self.open_project_file(crate::protocol::ProjectFile::Prologue);
            }
            CommandRequest::Open(scene) => {
                if self.document.scene(&scene).is_some() {
                    self.switch_scene(scene);
                    self.publish_state();
                    self.force_full_frame();
                }
            }
        }
        if let Some((index, ms)) = result.playhead {
            let scene = self
                .document
                .scene(&self.current_scene)
                .expect("the current scene exists")
                .clone();
            self.timeline.seek(&scene, index, ms);
            self.publish_state();
            self.request_frame();
        }
        if let Some(text) = &result.clipboard
            && let Ok(clip) = serde_json::from_str(text)
        {
            self.clipboard = Some(clip);
        }
        // The console names elements as Python strings.
        if let Some(ids) = &result.selection {
            let ids: Vec<ElementId> = ids
                .iter()
                .filter_map(|text| ElementId::parse(text).ok())
                .collect();
            self.select(&ids);
        }
        if let Some(summary) = result.summary {
            self.console_line(ConsoleLineKind::Result, format!("✓ {summary}"));
        }
        // Undo is offered exactly when the command removed something it did not name.
        if !result.side_effects.is_empty() {
            let text = side_effects_text(&result.side_effects);
            self.notice(
                crate::protocol::NoticeLevel::Info,
                &text,
                Some(crate::protocol::NoticeAction::Undo),
            );
        }
        if let Some((text, scene)) = active
            && let Err(error) = history::append(self.files.root(), &scene, &text, seconds_now())
        {
            let warning = format!("Could not save the command history: {error}");
            self.console_line(ConsoleLineKind::Warning, warning);
        }
        true
    }

    fn preview_finished(&mut self, seq: u64, ids: Vec<ElementId>) {
        self.console.preview_in_flight = false;
        if seq == self.console.preview_seq && self.console.state == ConsoleState::Idle {
            let resolved = self.resolved();
            let bounds = ids
                .iter()
                .filter_map(|id| {
                    resolved.bounds_of(id).map(|b| ElementBounds {
                        id: id.to_string(),
                        x: b.x,
                        y: b.y,
                        w: b.w,
                        h: b.h,
                    })
                })
                .collect();
            self.send(ServerMessage::ConsolePreview { bounds });
        }
        if let Some(text) = self.console.pending_preview.take()
            && self.console.state == ConsoleState::Idle
        {
            self.dispatch_preview(text);
        }
    }
}

/// What a command dropped without being asked, for the notice that offers Undo.
fn side_effects_text(effects: &[fairyflow_core::SideEffect]) -> String {
    let elements: std::collections::BTreeSet<String> = effects
        .iter()
        .map(|fairyflow_core::SideEffect::BindingDropped { element, .. }| element.to_string())
        .collect();
    let count = elements.len();
    format!(
        "Removed the binding of {count} element{}",
        if count == 1 { "" } else { "s" }
    )
}
