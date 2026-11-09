//! The session: owns the document and handles every command in order. It does
//! no I/O of its own, so it can be driven directly by tests.

use crate::autosave::Autosave;
use crate::console::ConsoleControl;
use crate::echo;
use crate::protocol::{
    ClientMessage, ConsoleLineKind, ElementBounds, NoticeAction, NoticeLevel, SceneRow,
    ServerMessage, TreeRow,
};
use crate::render_worker::RenderJob;
use ff2_core::{
    Document, ElementId, History, IdAllocator, Op, OpError, ResolvedScene, Scene, SceneId,
    Transaction, evaluate,
};
use ff2_project::{LoadedProject, ProjectFiles};
use ff2_raster::{Region, frame_size};
use std::io;
use std::time::Instant;

pub(crate) use crate::gesture::Gesture;

/// Pixels of anti-aliasing margin around a changed area.
const REGION_MARGIN: f64 = 2.0;

pub(crate) struct Viewport {
    pub css_width: f64,
    pub device_width: u32,
}

struct LastFrame {
    scene: SceneId,
    device_width: u32,
    resolved: ResolvedScene,
}

pub struct Session {
    pub(crate) document: Document,
    pub(crate) files: ProjectFiles,
    pub(crate) history: History,
    pub(crate) current_scene: SceneId,
    current_index: usize,
    pub(crate) selection: Vec<ElementId>,
    pub(crate) gesture: Option<Gesture>,
    pub(crate) id_allocator: IdAllocator,
    pub(crate) viewport: Option<Viewport>,
    outbound: Vec<ServerMessage>,
    next_seq: u32,
    in_flight: Option<u32>,
    needs_frame: bool,
    last_frame: Option<LastFrame>,
    pub(crate) autosave: Autosave,
    pub(crate) console: ConsoleControl,
}

impl Session {
    pub fn new(project: LoadedProject) -> Session {
        let current_scene = project.document.scenes()[0].id().clone();
        Session {
            document: project.document,
            files: project.files,
            history: History::new(),
            current_scene,
            current_index: 0,
            selection: Vec::new(),
            gesture: None,
            id_allocator: IdAllocator::default(),
            viewport: None,
            outbound: Vec::new(),
            next_seq: 0,
            in_flight: None,
            needs_frame: true,
            last_frame: None,
            autosave: Autosave::default(),
            console: ConsoleControl::default(),
        }
    }

    pub fn document(&self) -> &Document {
        &self.document
    }
    pub fn current_scene(&self) -> &SceneId {
        &self.current_scene
    }
    pub fn selection(&self) -> &[ElementId] {
        &self.selection
    }
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    /// Prepares for a new window: it needs the state and a full frame.
    pub fn client_connected(&mut self) {
        self.in_flight = None;
        self.last_frame = None;
        self.needs_frame = true;
        self.outbound.clear();
        self.publish_state();
        self.console_client_connected();
    }

    pub fn handle(&mut self, message: ClientMessage) {
        if self.console_busy()
            && let Some(request) = editing_request(&message)
        {
            return self.refuse(request, crate::console::BUSY);
        }
        match message {
            ClientMessage::Viewport { width, height, dpr } => self.set_viewport(width, height, dpr),
            ClientMessage::PointerDown { x, y, tool, extend } => {
                self.pointer_down(x, y, tool, extend)
            }
            ClientMessage::PointerMove { x, y } => self.pointer_move(x, y),
            ClientMessage::PointerUp { x, y } => self.pointer_up(x, y),
            ClientMessage::CancelGesture => self.cancel_gesture(),
            ClientMessage::Select { ids } => self.select(&ids),
            ClientMessage::DeleteSelection => self.delete_selection(),
            ClientMessage::RenameElement { id, name } => self.rename_element(&id, name),
            ClientMessage::OpenScene { id } => self.open_scene(&id),
            ClientMessage::AddScene => self.add_scene(),
            ClientMessage::DuplicateScene { id, with_history } => {
                self.duplicate_scene(&id, with_history)
            }
            ClientMessage::RenameScene { id, name } => self.rename_scene(&id, name),
            ClientMessage::MoveScene { id, index } => self.move_scene(&id, index as usize),
            ClientMessage::DeleteScene { id } => self.delete_scene(&id),
            ClientMessage::Undo => {
                if self.history.can_undo() {
                    self.echo("undo()".to_string());
                }
                self.undo();
            }
            ClientMessage::Redo => {
                if self.history.can_redo() {
                    self.echo("redo()".to_string());
                }
                self.redo();
            }
            ClientMessage::ConsoleRun { text } => self.console_run(text),
            ClientMessage::ConsoleInterrupt => self.console_interrupt(),
            ClientMessage::ConsolePreview { text } => self.console_preview(text),
            ClientMessage::ConsoleComplete { text, cursor } => {
                self.console_complete(text, cursor as usize)
            }
            ClientMessage::ConsoleHistory => self.console_send_history(),
            ClientMessage::PrologueAnswer { approve } => self.prologue_answer(approve),
            ClientMessage::HitTest { x, y } => {
                let id = self.resolved().hit_test(x, y).map(ToString::to_string);
                self.send(ServerMessage::HitResult { id });
            }
            ClientMessage::FrameAck { seq } => {
                if self.in_flight == Some(seq) {
                    self.in_flight = None;
                }
            }
        }
    }

    fn set_viewport(&mut self, width: f64, _height: f64, dpr: f64) {
        if !(width.is_finite() && dpr.is_finite()) || width < 1.0 || dpr <= 0.0 {
            return;
        }
        let device_width = (width * dpr).round().clamp(1.0, 16_384.0) as u32;
        self.viewport = Some(Viewport {
            css_width: width,
            device_width,
        });
        self.needs_frame = true;
    }

    // ---- publishing -----------------------------------------------------

    pub fn take_outbound(&mut self) -> Vec<ServerMessage> {
        std::mem::take(&mut self.outbound)
    }

    pub(crate) fn send(&mut self, message: ServerMessage) {
        self.outbound.push(message);
    }

    pub(crate) fn echo(&mut self, text: String) {
        self.send(ServerMessage::ConsoleLine {
            kind: ConsoleLineKind::Echo,
            text,
        });
    }

    pub(crate) fn notice(&mut self, level: NoticeLevel, text: &str, action: Option<NoticeAction>) {
        self.send(ServerMessage::Notice {
            level,
            text: text.to_string(),
            action,
        });
    }

    pub(crate) fn refuse(&mut self, request: &str, reason: impl ToString) {
        self.send(ServerMessage::Refused {
            request: request.to_string(),
            reason: reason.to_string(),
        });
    }

    pub(crate) fn publish_state(&mut self) {
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let tree = scene
            .elements()
            .iter()
            .map(|e| TreeRow {
                id: e.id().to_string(),
                name: e.name().map(str::to_string),
                kind: e.kind().name().to_string(),
            })
            .collect();
        let (width, height) = self.document.settings().resolution;
        let project_name = self
            .files
            .root()
            .canonicalize()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let message = ServerMessage::State {
            project_name,
            scenes: self
                .document
                .scenes()
                .iter()
                .map(|s| SceneRow {
                    id: s.id().to_string(),
                    name: s.name().to_string(),
                })
                .collect(),
            current_scene: self.current_scene.to_string(),
            tree,
            selection: self.selection.iter().map(ToString::to_string).collect(),
            resolution: [width, height],
            can_undo: self.history.can_undo(),
            can_redo: self.history.can_redo(),
        };
        self.send(message);
    }

    pub(crate) fn request_frame(&mut self) {
        self.needs_frame = true;
    }

    // ---- rendering ------------------------------------------------------

    fn displayed_scene(&self) -> &Scene {
        self.gesture
            .as_ref()
            .and_then(|g| g.preview.as_ref())
            .or_else(|| self.document.scene(&self.current_scene))
            .expect("the current scene exists")
    }

    pub(crate) fn resolved(&self) -> ResolvedScene {
        evaluate(self.displayed_scene(), 0, 0.0)
    }

    /// The next frame to render, if one is wanted and none is in flight. Only
    /// the region that changed since the previous frame is rendered.
    pub fn next_render(&mut self) -> Option<RenderJob> {
        if self.in_flight.is_some() || !self.needs_frame {
            return None;
        }
        let target_width = self.viewport.as_ref()?.device_width;
        self.needs_frame = false;
        self.next_seq = self.next_seq.wrapping_add(1);
        let seq = self.next_seq;
        self.in_flight = Some(seq);

        let settings = self.document.settings().clone();
        let resolved = self.resolved();
        let (frame_width, frame_height) = frame_size(&settings, target_width);
        let scale = f64::from(target_width) / f64::from(settings.resolution.0);
        let region = match &self.last_frame {
            Some(last) if last.scene == self.current_scene && last.device_width == target_width => {
                Some(changed_region(
                    &resolved,
                    &last.resolved,
                    scale,
                    frame_width,
                    frame_height,
                ))
            }
            _ => None,
        };

        let bounds = self
            .selection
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
        self.send(ServerMessage::Geometry {
            seq,
            frame_width,
            frame_height,
            bounds,
        });
        self.last_frame = Some(LastFrame {
            scene: self.current_scene.clone(),
            device_width: target_width,
            resolved: resolved.clone(),
        });
        Some(RenderJob {
            seq,
            resolved,
            settings,
            target_width,
            region,
        })
    }

    /// Forgets the last frame after a change that can alter every pixel.
    pub(crate) fn force_full_frame(&mut self) {
        self.last_frame = None;
        self.needs_frame = true;
    }

    // ---- editing --------------------------------------------------------

    /// Applies an edit as one undo step and publishes the result.
    pub(crate) fn commit(&mut self, ops: Vec<Op>) -> Result<(), OpError> {
        let transaction = Transaction::new(ops);
        self.history
            .commit(&mut self.document, transaction.clone())?;
        self.after_change(&transaction);
        Ok(())
    }

    pub(crate) fn after_change(&mut self, transaction: &Transaction) {
        self.autosave.mark(transaction);
        self.settle_current_scene();
        self.publish_state();
        self.request_frame();
        if transaction
            .ops
            .iter()
            .any(|op| matches!(op, Op::SetProjectSettings { .. }))
        {
            self.force_full_frame();
        }
    }

    /// Keeps the current scene valid and the selection free of missing elements.
    fn settle_current_scene(&mut self) {
        match self
            .document
            .scenes()
            .iter()
            .position(|s| s.id() == &self.current_scene)
        {
            Some(index) => self.current_index = index,
            None => {
                let index = self.current_index.min(self.document.scenes().len() - 1);
                self.current_scene = self.document.scenes()[index].id().clone();
                self.current_index = index;
                self.selection.clear();
            }
        }
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        self.selection.retain(|id| scene.element(id).is_some());
    }

    pub(crate) fn switch_scene(&mut self, id: SceneId) {
        if id != self.current_scene {
            self.current_scene = id;
            self.selection.clear();
            self.settle_current_scene();
        }
    }

    /// Switches to a scene the transaction affected, unless the current one was.
    fn follow(&mut self, transaction: &Transaction) {
        let scenes = transaction.scenes();
        if scenes.is_empty() || scenes.contains(&self.current_scene) {
            return;
        }
        if let Some(id) = scenes.iter().find(|id| self.document.scene(id).is_some()) {
            self.switch_scene(id.clone());
        }
    }

    pub(crate) fn undo(&mut self) {
        self.cancel_gesture();
        match self.history.undo(&mut self.document) {
            Ok(Some(transaction)) => {
                self.follow(&transaction);
                self.after_change(&transaction);
            }
            Ok(None) => {}
            Err(error) => self.refuse("undo", error),
        }
    }

    pub(crate) fn redo(&mut self) {
        self.cancel_gesture();
        match self.history.redo(&mut self.document) {
            Ok(Some(transaction)) => {
                self.follow(&transaction);
                self.after_change(&transaction);
            }
            Ok(None) => {}
            Err(error) => self.refuse("redo", error),
        }
    }

    pub(crate) fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let text = format!("{}.delete()", echo::target(&self.selection));
        let ops = self
            .selection
            .iter()
            .map(|id| Op::RemoveElement {
                scene: self.current_scene.clone(),
                id: id.clone(),
            })
            .collect();
        match self.commit(ops) {
            Ok(()) => self.echo(text),
            Err(error) => self.refuse("delete_selection", error),
        }
    }

    pub(crate) fn select(&mut self, ids: &[String]) {
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        self.selection = ids
            .iter()
            .filter_map(|text| ElementId::parse(text).ok())
            .filter(|id| scene.element(id).is_some())
            .collect();
        self.publish_state();
        self.request_frame();
    }

    pub(crate) fn rename_element(&mut self, id: &str, name: Option<String>) {
        let Ok(id) = ElementId::parse(id) else {
            return self.refuse("rename_element", "unknown element");
        };
        let name = name.filter(|n| !n.is_empty());
        let text = echo::rename_element(&id, name.as_deref());
        let op = Op::RenameElement {
            scene: self.current_scene.clone(),
            id,
            name,
        };
        match self.commit(vec![op]) {
            Ok(()) => self.echo(text),
            Err(error) => self.refuse("rename_element", error),
        }
    }

    /// The ID the next element of this kind would get in the current scene.
    pub(crate) fn peek_element_id(&self, prefix: &str) -> ElementId {
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        self.id_allocator.peek(scene, prefix)
    }

    pub(crate) fn remember_element_id(&mut self, id: &ElementId) {
        self.id_allocator.remember(&self.current_scene, id);
    }

    // ---- saving ---------------------------------------------------------

    pub fn save_deadline(&self) -> Option<Instant> {
        self.autosave.deadline()
    }

    /// Writes pending edits. A failure is reported and retried later.
    pub fn flush(&mut self) -> io::Result<()> {
        let result = self.autosave.flush(&mut self.files, &self.document);
        if let Err(error) = &result {
            let text = format!("Could not save: {error}");
            self.notice(NoticeLevel::Warning, &text, None);
        }
        result
    }

    pub fn files(&self) -> &ProjectFiles {
        &self.files
    }
}

/// The request name of a message that edits the document, if it does.
fn editing_request(message: &ClientMessage) -> Option<&'static str> {
    Some(match message {
        ClientMessage::DeleteSelection => "delete_selection",
        ClientMessage::RenameElement { .. } => "rename_element",
        ClientMessage::AddScene => "add_scene",
        ClientMessage::DuplicateScene { .. } => "duplicate_scene",
        ClientMessage::RenameScene { .. } => "rename_scene",
        ClientMessage::MoveScene { .. } => "move_scene",
        ClientMessage::DeleteScene { .. } => "delete_scene",
        ClientMessage::Undo => "undo",
        ClientMessage::Redo => "redo",
        _ => return None,
    })
}

fn changed_region(
    resolved: &ResolvedScene,
    previous: &ResolvedScene,
    scale: f64,
    frame_width: u32,
    frame_height: u32,
) -> Region {
    const NOTHING: Region = Region {
        x: 0,
        y: 0,
        width: 1,
        height: 1,
    };
    let Some(area) = resolved.changed_area(previous) else {
        return NOTHING;
    };
    let left = ((area.x * scale).floor() - REGION_MARGIN).max(0.0);
    let top = ((area.y * scale).floor() - REGION_MARGIN).max(0.0);
    let right = (((area.x + area.w) * scale).ceil() + REGION_MARGIN).min(f64::from(frame_width));
    let bottom = (((area.y + area.h) * scale).ceil() + REGION_MARGIN).min(f64::from(frame_height));
    if right <= left || bottom <= top {
        return NOTHING;
    }
    Region {
        x: left as u32,
        y: top as u32,
        width: (right - left) as u32,
        height: (bottom - top) as u32,
    }
}

impl Session {
    /// Loads changes made to project files outside the editor as one undo
    /// step. The files already hold this content, so nothing is written back.
    pub fn files_changed(&mut self, paths: &[std::path::PathBuf]) {
        if self.console_busy() {
            self.console.deferred_files.extend_from_slice(paths);
            return;
        }
        let reload = self.files.read_external(&self.document, paths);
        for (file, reason) in &reload.invalid {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            let text = format!("{name} was not loaded: {reason}");
            self.notice(NoticeLevel::Warning, &text, None);
        }
        if reload.transaction.is_empty() {
            return;
        }
        self.cancel_gesture();
        match self
            .history
            .commit(&mut self.document, reload.transaction.clone())
        {
            Ok(()) => {
                self.settle_current_scene();
                self.publish_state();
                self.force_full_frame();
            }
            Err(error) => {
                let text = format!("Could not load the changed files: {error}");
                self.notice(NoticeLevel::Warning, &text, None);
            }
        }
    }
}
