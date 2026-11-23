//! The session: owns the document and handles every command in order. It does
//! no I/O of its own, so it can be driven directly by tests.

use crate::autosave::Autosave;
use crate::console::ConsoleControl;
use crate::echo;
use crate::playback::{Tick, Timeline};
use crate::protocol::{
    ClientMessage, ConsoleLineKind, ElementBounds, KeyInfo, NoticeAction, NoticeLevel, SceneRow,
    SegmentRow, ServerMessage, TrackRow, TreeRow,
};
use crate::render_worker::RenderJob;
use ff2_core::eval::Diagnostic;
use ff2_core::ids::is_available_for_new_name;
use ff2_core::timeline::{add_cue, born_here, delete_cue, key_times};
use ff2_core::{
    Document, Element, ElementId, History, IdAllocator, Lifetime, Op, OpError, ResolvedScene,
    Scene, SceneId, SegmentId, Transaction,
};
use ff2_project::{LoadedProject, ProjectFiles};
use ff2_raster::{Region, RenderContext, frame_size};
use std::collections::HashSet;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub(crate) use crate::gesture::Gesture;

/// How long the default fade-in lasts, per the accepted design.
const DEFAULT_FADE_MS: u32 = 300;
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
    /// Node editing and the pen's path in progress.
    pub(crate) shape_editing: crate::node_edit::ShapeEditing,
    pub(crate) id_allocator: IdAllocator,
    pub(crate) viewport: Option<Viewport>,
    outbound: Vec<ServerMessage>,
    next_seq: u32,
    in_flight: Option<u32>,
    needs_frame: bool,
    last_frame: Option<LastFrame>,
    pub(crate) autosave: Autosave,
    pub(crate) console: ConsoleControl,
    /// The functions expressions may call: the console backend's, or none (feature 021).
    pub(crate) calls: Arc<dyn ff2_core::Calls + Send + Sync>,
    /// The generators of programmable components: the console backend's, or none (feature 023).
    pub(crate) generators: Arc<dyn ff2_core::component::Generators + Send + Sync>,
    /// The generator changes the session has seen, and the scenes still to be brought up to date
    /// with them when they are opened (feature 023).
    pub(crate) generator_changes: u64,
    pub(crate) outdated_scenes: std::collections::BTreeSet<SceneId>,
    /// Bakes of scenes that call functions, for Play and Present (feature 021).
    pub(crate) baking: crate::baking::Baking,
    /// The generation of `calls` the session last drew with.
    pub(crate) calls_generation: u64,
    pub(crate) editor: Option<crate::editor::EditorSession>,
    pub(crate) timeline: Timeline,
    pub(crate) thumbnails: crate::thumbnails::Thumbnails,
    next_tick: Option<Instant>,
    pub(crate) diagnostics_dirty: bool,
    pub(crate) context: Arc<RenderContext>,
    context_fonts: ff2_core::FontSettings,
    reported: HashSet<(SceneId, Diagnostic)>,
    /// Fonts typed into the properties panel, per element: a missing one is shown at the
    /// field, not as a notice next to the console (feature 015, R-13).
    pub(crate) panel_font_edits: HashSet<(ElementId, String)>,
    pub(crate) watched: crate::files::WatchedFiles,
    /// The current scene's diagnostics at the last frame, for the problem list.
    scene_diagnostics: Vec<Diagnostic>,
    sent_problems: Option<Vec<crate::protocol::Problem>>,
    pub(crate) launcher: crate::external_editor::Launcher,
    /// Where each running program's open attempt came from.
    pub(crate) running_origins: std::collections::HashMap<PathBuf, crate::external_editor::Origin>,
    pub(crate) pending_confirmation: Option<crate::external_editor::PendingConfirmation>,
    /// Why files cannot be watched, if they cannot.
    watch_problem: Option<String>,
    pub(crate) next_confirmation: u32,
    /// The panel view last sent, so an unchanged one is not sent again.
    sent_properties: Option<crate::protocol::PanelView>,
    /// While on, canvas clicks pick a relation's reference instead of selecting.
    pub(crate) pick_mode: bool,
    /// The first drag of a related element said that it keeps its relation.
    /// A live preview from the properties panel (research R-02).
    pub(crate) panel_gesture: Option<crate::panel_gesture::PanelGesture>,
    pub(crate) key_gesture: Option<crate::key_gesture::KeyGesture>,
    /// The present window's place in the talk (feature 013).
    pub(crate) present: crate::present::PresentSession,
    /// A committed panel change shown at once while its console command runs (research R-14).
    pub(crate) panel_pending: Option<Scene>,
    /// The open popover's dry run (research R-12).
    pub(crate) dry: crate::layout::DryRunView,
    pub(crate) next_server_request: u32,
    /// The window's tool session of the latest press (research R-02).
    pub(crate) tool_session: u32,
    /// Work waiting to run off the session's thread (previews, image checks, imports).
    pub(crate) background: Vec<crate::assets::BackgroundJob>,
    /// The last copy or cut: lives as long as the editor and is never saved (feature 016).
    pub(crate) clipboard: Option<ff2_core::copy::Clip>,
    /// A duplicate, paste or Ctrl+drag waiting for the answer about drawing files.
    pub(crate) pending_copy: Option<(u32, crate::clipboard::PendingCopy)>,
}

/// Whether the canvas may use the system's fonts. `FF2_SYSTEM_FONTS=0` limits
/// it to the project's fonts, so documentation screenshots match on any machine.
fn system_fonts() -> bool {
    std::env::var("FF2_SYSTEM_FONTS").map_or(true, |value| value != "0")
}

/// A render context for the project's font folders and aliases, and the aliases that could not
/// be set.
fn new_context(
    root: &std::path::Path,
    fonts: &ff2_core::FontSettings,
) -> (Arc<RenderContext>, Vec<(String, String)>) {
    let (context, unresolved) = RenderContext::for_project(root, fonts, system_fonts());
    (Arc::new(context), unresolved)
}

fn alias_warning((generic, font): &(String, String)) -> String {
    format!("project.toml: the font \"{font}\" for {generic} was not found.")
}

type Editors = std::collections::BTreeMap<String, Vec<String>>;

/// What the tree calls an element: a group with a direction is a row or a column.
fn shown_kind(kind: &ff2_core::model::ElementKind) -> &'static str {
    match kind {
        ff2_core::model::ElementKind::Group(group) => match group.direction() {
            Some(ff2_core::Direction::Row) => "row",
            Some(ff2_core::Direction::Column) => "column",
            None => "group",
        },
        other => other.name(),
    }
}

/// A key's value, short enough for a tooltip.
pub(crate) fn key_value_label(value: &ff2_core::Value) -> String {
    match value {
        ff2_core::Value::Number(n) => crate::panel::number(n.to_f64()),
        ff2_core::Value::Color(c) => c.to_string(),
        ff2_core::Value::Shape(shape) => format!("{} nodes", shape.nodes().len()),
        ff2_core::Value::Point(x, y) => {
            format!(
                "({}, {})",
                crate::panel::number(x.to_f64()),
                crate::panel::number(y.to_f64())
            )
        }
        ff2_core::Value::Bool(b) => b.to_string(),
        ff2_core::Value::Str(s) => s.clone(),
    }
}

fn tree_row(
    scene: &Scene,
    element: &Element,
    segment: usize,
    parent_alive: bool,
    locked: bool,
    editors: &Editors,
) -> TreeRow {
    let lifetime = element.lifetime();
    let index = |id: &Option<ff2_core::SegmentId>| {
        id.as_ref()
            .and_then(|id| scene.segment_index(id))
            .map(|i| i as u32)
    };
    let (first, last) = scene.lifetime_range(lifetime);
    let alive = parent_alive && (first..=last).contains(&segment);
    TreeRow {
        id: element.id().to_string(),
        name: Some(element.name().to_string()),
        kind: shown_kind(element.kind()).to_string(),
        children: element
            .children()
            .iter()
            .map(|child| {
                let inside = matches!(element.kind(), ff2_core::model::ElementKind::Component(_));
                tree_row(scene, child, segment, alive, locked || inside, editors)
            })
            .collect(),
        born: index(&lifetime.from),
        dies: index(&lifetime.to),
        alive,
        locked,
        file: match element.kind() {
            ff2_core::model::ElementKind::Image(image) => Some(image.path().to_string()),
            _ => None,
        },
        program: match element.kind() {
            ff2_core::model::ElementKind::Image(image) => {
                use crate::external_editor::{extension_of, program_for, program_name};
                let extension = extension_of(std::path::Path::new(image.path()));
                program_for(editors, &extension).map(|p| program_name(&p))
            }
            _ => None,
        },
    }
}

impl Session {
    pub fn new(project: LoadedProject) -> Session {
        let problems = project.problems.clone();
        let (mut session, unresolved) = Session::opened(project);
        for problem in problems {
            session.notice(
                NoticeLevel::Warning,
                &format!("project.toml: {problem}"),
                None,
            );
        }
        for alias in &unresolved {
            session.notice(NoticeLevel::Warning, &alias_warning(alias), None);
        }
        session
    }

    fn opened(project: LoadedProject) -> (Session, Vec<(String, String)>) {
        let current_scene = project.document.scenes()[0].id().clone();
        let context_fonts = project.document.settings().fonts.clone();
        let (context, unresolved) = new_context(project.files.root(), &context_fonts);
        let timeline = Timeline::at_start(&project.document.scenes()[0]);
        let session = Session {
            document: project.document,
            files: project.files,
            history: History::new(),
            current_scene,
            current_index: 0,
            selection: Vec::new(),
            gesture: None,
            shape_editing: crate::node_edit::ShapeEditing::default(),
            id_allocator: IdAllocator::default(),
            viewport: None,
            outbound: Vec::new(),
            next_seq: 0,
            in_flight: None,
            needs_frame: true,
            last_frame: None,
            autosave: Autosave::default(),
            console: ConsoleControl::default(),
            calls: Arc::new(ff2_core::NoCalls),
            generators: Arc::new(ff2_core::component::NoGenerators),
            generator_changes: 0,
            outdated_scenes: Default::default(),
            baking: Default::default(),
            calls_generation: 0,
            editor: None,
            timeline,
            thumbnails: Default::default(),
            next_tick: None,
            diagnostics_dirty: true,
            context,
            context_fonts,
            watched: Default::default(),
            scene_diagnostics: Vec::new(),
            sent_problems: None,
            launcher: Default::default(),
            running_origins: Default::default(),
            pending_confirmation: None,
            watch_problem: None,
            next_confirmation: 0,
            reported: HashSet::new(),
            panel_font_edits: HashSet::new(),
            sent_properties: None,
            pick_mode: false,
            panel_gesture: None,
            key_gesture: None,
            present: crate::present::PresentSession::default(),
            panel_pending: None,
            dry: Default::default(),
            next_server_request: 0,
            tool_session: 0,
            background: Vec::new(),
            clipboard: None,
            pending_copy: None,
        };
        (session, unresolved)
    }

    /// Fonts come with the context, so new font paths need a new one.
    fn refresh_context(&mut self) {
        let fonts = self.document.settings().fonts.clone();
        if fonts != self.context_fonts {
            let (context, unresolved) = new_context(self.files.root(), &fonts);
            // The last good version of each image survives new fonts (FR-006).
            ff2_raster::image_cache::carry_images(&self.context, &context);
            self.context = context;
            self.context_fonts = fonts;
            // Text sizes can change what functions read from elements.
            self.forget_bakes();
            self.reported.clear();
            for alias in &unresolved {
                self.notice(NoticeLevel::Warning, &alias_warning(alias), None);
            }
        }
    }

    /// Warns about each problem once per scene, for as long as it lasts.
    fn report_diagnostics(&mut self, resolved: &ResolvedScene) {
        if self.gesture.is_some() || self.editor.is_some() || self.timeline.is_playing() {
            return;
        }
        if self.scene_diagnostics != resolved.diagnostics {
            self.scene_diagnostics = resolved.diagnostics.clone();
            self.publish_problems();
        }
        let scene = self.current_scene.clone();
        // Time moving is not a reason to warn again, only a changed document is.
        if std::mem::take(&mut self.diagnostics_dirty) {
            self.reported
                .retain(|(s, d)| s != &scene || resolved.diagnostics.contains(d));
        }
        // A font typed into the panel stays a panel matter until the element has another font
        // (or is gone); while its command runs, the element still has the old one.
        if !self.console_busy() {
            let current = self.document.scene(&scene);
            self.panel_font_edits.retain(|(id, font)| {
                current
                    .and_then(|s| s.element(id))
                    .is_some_and(|e| match e.kind() {
                        ff2_core::ElementKind::Text(t) => t.font() == font,
                        ff2_core::ElementKind::Code(c) => c.font() == font,
                        _ => false,
                    })
            });
        }
        for diagnostic in &resolved.diagnostics {
            if let Diagnostic::MissingFont {
                element: Some(id),
                font,
            } = diagnostic
                && self.panel_font_edits.contains(&(id.clone(), font.clone()))
            {
                self.reported.insert((scene.clone(), diagnostic.clone()));
                continue;
            }
            if self.reported.insert((scene.clone(), diagnostic.clone())) {
                self.notice(NoticeLevel::Warning, &diagnostic.to_string(), None);
            }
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
    pub fn is_playing(&self) -> bool {
        self.timeline.is_playing()
    }
    pub fn playhead_ms(&self) -> f64 {
        self.timeline.ms()
    }
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    /// Prepares for a new window: it needs the state and a full frame.
    pub fn client_connected(&mut self) {
        self.watched.resend();
        self.sent_problems = None;
        self.in_flight = None;
        self.last_frame = None;
        self.needs_frame = true;
        self.outbound.clear();
        self.sent_properties = None;
        self.pick_mode = false;
        self.panel_gesture = None;
        self.key_gesture = None;
        self.editor = None;
        self.thumbnails_reset();
        self.publish_state();
        self.console_client_connected();
        self.resend_confirmation();
    }

    pub fn handle(&mut self, message: ClientMessage) {
        if self.console_busy()
            && let Some(request) = editing_request(&message)
        {
            return self.refuse(request, crate::console::BUSY);
        }
        if self.timeline.is_playing() && stops_playback(&message) {
            self.stop_playback();
        }
        match message {
            ClientMessage::Viewport { width, height, dpr } => self.set_viewport(width, height, dpr),
            ClientMessage::PointerDown {
                x,
                y,
                tool,
                extend,
                snap,
                image,
                tool_session,
            } => {
                self.tool_session = tool_session;
                self.pointer_down(x, y, tool, extend, snap, image)
            }
            ClientMessage::PointerMove {
                x,
                y,
                snap,
                constrain,
                alt,
            } => self.pointer_move(x, y, snap, constrain, alt),
            ClientMessage::NodeEdit { id } => {
                let id = id.and_then(|text| ElementId::parse(&text).ok());
                self.set_node_edit(id);
            }
            ClientMessage::NodeCommand { command } => self.node_command(&command),
            ClientMessage::PenFinish { close } => self.pen_finish(close),
            ClientMessage::ArrowToToken { tag } => self.arrow_to_token(&tag),
            ClientMessage::PointerUp {
                x,
                y,
                snap,
                constrain,
                alt,
            } => self.pointer_up(x, y, snap, constrain, alt),
            ClientMessage::CancelGesture => self.cancel_gesture(),
            ClientMessage::Select { ids } => self.select(&ids),
            ClientMessage::CopySelection => self.copy_selection(),
            ClientMessage::CutSelection => self.cut_selection(),
            ClientMessage::Paste => self.paste(),
            ClientMessage::DuplicateSelection => self.duplicate_selection(),
            ClientMessage::ReorderSelection { step } => self.reorder_selection(step),
            ClientMessage::MoveElements { ids, parent, index } => {
                self.move_elements(ids, parent, index as usize)
            }
            ClientMessage::CopyDrawingsAnswer { request, choice } => {
                self.copy_drawings_answer(request, choice)
            }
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
            ClientMessage::PanelEdit {
                request,
                targets,
                change,
            } => self.panel_edit(request, &targets, &change),
            ClientMessage::Ping => self.send(ServerMessage::Pong),
            ClientMessage::CheckExpression {
                request,
                id,
                key,
                text,
                others,
            } => self.check_expression(request, &id, &key, &text, &others),
            ClientMessage::PanelGestureBegin { targets, member } => {
                self.panel_gesture_begin(&targets, member)
            }
            ClientMessage::PanelGestureUpdate { value } => self.panel_gesture_update(value),
            ClientMessage::PanelGestureEnd { request } => self.panel_gesture_end(request),
            ClientMessage::PanelGestureCancel => self.panel_gesture_cancel(),
            ClientMessage::PropertyPreview {
                targets,
                member,
                value,
            } => self.property_preview(&targets, &member, &value),
            ClientMessage::PickMode { on } => self.pick_mode = on,
            ClientMessage::GoPropertyKey {
                id,
                member,
                forward,
            } => self.go_property_key(&id, &member, forward),
            ClientMessage::HitTest { x, y } => {
                let resolved = self.resolved();
                if self.pick_mode {
                    // Picking a relation's reference: the element under the pointer, and the tag
                    // or code line clicked inside it (FR-015).
                    let id = crate::layout_overlay::hit_with_placeholders(
                        self.displayed_scene(),
                        &resolved,
                        x,
                        y,
                        true,
                        &*self.context,
                    );
                    let part = id.as_ref().and_then(|id| self.part_at(&resolved, id, x, y));
                    let id = id.map(|id| id.to_string());
                    self.send(ServerMessage::HitResult { id, part });
                } else {
                    let id = crate::layout_overlay::hit_with_placeholders(
                        self.displayed_scene(),
                        &resolved,
                        x,
                        y,
                        false,
                        &*self.context,
                    )
                    .map(|id| id.to_string());
                    self.send(ServerMessage::HitResult { id, part: None });
                }
            }
            ClientMessage::OpenEditorAt { x, y } => self.open_editor_at(x, y),
            ClientMessage::OpenEditor { id } => {
                if let Ok(id) = ElementId::parse(&id) {
                    self.open_editor(id);
                }
            }
            ClientMessage::EditorUpdate { source } => self.editor_update(source),
            ClientMessage::EditorSetLanguage { language } => self.editor_set_language(language),
            ClientMessage::EditorCommit => self.commit_editor(),
            ClientMessage::EditorCancel => self.cancel_editor(),
            ClientMessage::Seek { segment, ms } => self.seek(&segment, ms),
            ClientMessage::GoSegment { index } => self.go_segment(index as usize),
            ClientMessage::StepFrames { count } => self.step_frames(count),
            ClientMessage::GoKey { forward } => self.go_key(forward),
            ClientMessage::GoEdge { end } => self.go_edge(end),
            ClientMessage::Play => self.playback_command(Timeline::play),
            ClientMessage::Next => self.playback_command(Timeline::next),
            ClientMessage::Back => self.playback_command(Timeline::back),
            ClientMessage::SetRecord { on } => self.set_record(on),
            ClientMessage::AddCue => self.add_cue(),
            ClientMessage::RenameCue { segment, name } => self.rename_cue(&segment, name),
            ClientMessage::DeleteCue { segment } => self.delete_cue(&segment),
            ClientMessage::SetLifetime { id, from, to } => self.set_lifetime(&id, from, to),
            ClientMessage::KeyEase { picks, ease } => self.key_ease(&picks, &ease),
            ClientMessage::KeyDelete { picks } => self.key_delete(&picks),
            ClientMessage::KeyAddHere {
                element,
                property,
                segment,
                ms,
            } => self.key_add_here(&element, &property, &segment, ms),
            ClientMessage::TrackClear { element, property } => {
                self.track_clear(&element, &property)
            }
            ClientMessage::KeyHoldHere {
                element,
                property,
                segment,
                ms,
            } => self.key_hold_here(&element, &property, &segment, ms),
            ClientMessage::InsertTime { ms } => self.change_time(true, ms),
            ClientMessage::RemoveTime { ms } => self.change_time(false, ms),
            ClientMessage::KeyGestureBegin {
                kind,
                picks,
                about_ms,
            } => self.key_gesture_begin(&kind, &picks, about_ms),
            ClientMessage::KeyGestureUpdate { by_ms, factor } => {
                self.key_gesture_update(by_ms, factor)
            }
            ClientMessage::KeyGestureEnd => self.key_gesture_end(),
            ClientMessage::Present { from } => {
                let scenes: Vec<SceneId> = self
                    .document
                    .scenes()
                    .iter()
                    .map(|s| s.id().clone())
                    .collect();
                if self.bake_before(crate::baking::Intent::Present(from), &scenes) {
                    self.start_present(from);
                }
            }
            ClientMessage::KeyGestureCancel => self.key_gesture_cancel(),
            ClientMessage::BornHere { fade } => self.born_here(fade),
            ClientMessage::NewDrawing { name, w, h } => self.new_drawing(name, w, h),
            ClientMessage::ConfirmProgramAnswer { request, allow } => {
                self.confirm_program_answer(request, allow)
            }
            ClientMessage::OpenProjectFile { file } => self.open_project_file(file),
            ClientMessage::SaveProjectFile {
                file,
                text,
                base_digest,
            } => self.save_project_file(file, text, base_digest),
            ClientMessage::OpenInProgram { id } => {
                if let Ok(id) = ElementId::parse(&id) {
                    self.open_in_program(&id, None);
                }
            }
            ClientMessage::LayoutAction { request, action } => self.layout_action(request, &action),
            ClientMessage::DryRun { seq, action } => self.dry_run(seq, &action),
            ClientMessage::DryRunClear => self.dry_run_clear(),
            ClientMessage::ListAssets => self.list_assets(),
            ClientMessage::AssetPreview { path } => self.asset_preview(path),
            ClientMessage::CheckImage { path } => self.check_image(path),
            ClientMessage::PlaceImages { paths, x, y } => self.place_images(&paths, x, y),
            ClientMessage::FrameAck { seq } => {
                if self.in_flight == Some(seq) {
                    self.in_flight = None;
                }
            }
        }
        // A reload that waited for this gesture or playback can show now.
        self.apply_pending_images();
    }

    fn set_viewport(&mut self, width: f64, _height: f64, dpr: f64) {
        if !(width.is_finite() && dpr.is_finite()) || width < 1.0 || dpr <= 0.0 {
            return;
        }
        let device_width = (width * dpr).round().clamp(1.0, 16_384.0) as u32;
        // The same size again needs no new frame (a new window sets `needs_frame` itself).
        if self
            .viewport
            .as_ref()
            .is_some_and(|v| v.device_width == device_width && v.css_width == width)
        {
            return;
        }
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
        let segment = self.timeline.index();
        let tree = scene
            .elements()
            .iter()
            .map(|e| {
                let editors = &self.document.settings().editors;
                tree_row(scene, e, segment, true, false, editors)
            })
            .collect();
        let durations = scene.durations();
        let segments = scene
            .segments()
            .iter()
            .zip(&durations)
            .map(|(s, duration)| SegmentRow {
                id: s.id().to_string(),
                cue: s.cue().map(str::to_string),
                duration_ms: *duration,
            })
            .collect();
        let rows = self.track_rows();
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
            node_edit: self
                .shape_editing
                .node_edit
                .as_ref()
                .map(|n| n.id.to_string()),
            segments,
            current_segment: segment as u32,
            record: self.timeline.record,
            palette: self
                .document
                .settings()
                .colors
                .iter()
                .map(|(name, color)| crate::protocol::PaletteEntry {
                    name: name.clone(),
                    color: color.to_string(),
                })
                .collect(),
            generators: self.generators.names(),
        };
        self.send(message);
        self.send(ServerMessage::Tracks { rows });
        self.watched.sync(&self.document, &self.context);
        self.publish_files();
        self.publish_properties();
    }

    /// The tag, or the line of a code element, at a point on the slide, as a console expression.
    fn part_at(&self, resolved: &ResolvedScene, id: &ElementId, x: f64, y: f64) -> Option<String> {
        use ff2_core::model::Part;
        let inside =
            |b: ff2_core::eval::Bounds| x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h;
        let metrics = resolved.text_metrics.get(id)?;
        for tag in &metrics.tags {
            if resolved
                .part_bounds(id, &Part::Tag(tag.name.clone()))
                .is_some_and(inside)
            {
                return Some(format!("{id}.tag({})", crate::panel::quoted(&tag.name)));
            }
        }
        let is_code = self
            .current()
            .element(id)
            .is_some_and(|e| matches!(e.kind(), ff2_core::model::ElementKind::Code(_)));
        if is_code {
            for line in 1..=metrics.lines.len() as u32 {
                if resolved
                    .part_bounds(id, &Part::Lines(line, line))
                    .is_some_and(inside)
                {
                    return Some(format!("{id}.line({line})"));
                }
            }
        }
        None
    }

    /// Sends what the properties panel shows, if it changed.
    pub(crate) fn publish_properties(&mut self) {
        let resolved = self.resolved();
        self.publish_properties_with(&resolved);
    }

    fn publish_properties_with(&mut self, resolved: &ResolvedScene) {
        let (width, height) = self.document.settings().resolution;
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let view = crate::properties::panel_view(&crate::properties::PanelInput {
            scene,
            resolved,
            selection: &self.selection,
            playhead: (self.timeline.index(), self.timeline.ms()),
            resolution: (f64::from(width), f64::from(height)),
            playing: self.timeline.is_playing(),
            busy: self.console_busy(),
            colors: &self.document.settings().colors,
            calls: &*self.calls,
        });
        if self.sent_properties.as_ref() != Some(&view) {
            self.sent_properties = Some(view.clone());
            self.send(ServerMessage::Properties {
                view: Box::new(view),
            });
        }
    }

    /// Sends the file status and problem list, where they changed.
    pub(crate) fn publish_files(&mut self) {
        if let Some(files) = self.watched.changed_rows() {
            self.send(ServerMessage::FileStatus { files });
        }
        self.publish_problems();
    }

    /// The scene and first element that use a file, preferring the current scene.
    fn element_using(&self, path: &str) -> Option<(SceneId, ElementId)> {
        let current = self.document.scene(&self.current_scene).into_iter();
        let others = self
            .document
            .scenes()
            .iter()
            .filter(|s| s.id() != &self.current_scene);
        for scene in current.chain(others) {
            let mut found = None;
            scene.walk(&mut |element| {
                if found.is_none()
                    && matches!(element.kind(), ff2_core::model::ElementKind::Image(i) if i.path() == path)
                {
                    found = Some(element.id().clone());
                }
            });
            if let Some(id) = found {
                return Some((scene.id().clone(), id));
            }
        }
        None
    }

    /// Records that files cannot be watched, so the author knows saves will not reload.
    pub fn set_watch_problem(&mut self, error: impl std::fmt::Display) {
        self.watch_problem = Some(format!(
            "Files cannot be watched, so saved images and edited project files will not reload until the editor is restarted: {error}"
        ));
        self.publish_problems();
    }

    pub(crate) fn publish_problems(&mut self) {
        use crate::protocol::Problem;
        let mut items = Vec::new();
        if let Some(problem) = &self.watch_problem {
            items.push(Problem {
                text: problem.clone(),
                element: None,
                scene: None,
            });
        }
        let mut file_paths = HashSet::new();
        let file_problems: Vec<(String, String)> = self
            .watched
            .iter()
            .filter_map(|(_, f)| {
                f.problem()
                    .map(|p| (f.path.clone(), format!("{}: {p}", f.name())))
            })
            .collect();
        for (path, text) in file_problems {
            let using = self.element_using(&path);
            items.push(Problem {
                text,
                element: using.as_ref().map(|(_, id)| id.to_string()),
                scene: using.map(|(scene, _)| scene.to_string()),
            });
            file_paths.insert(path);
        }
        for diagnostic in &self.scene_diagnostics {
            if let Diagnostic::MissingImage { path, .. } = diagnostic
                && file_paths.contains(path)
            {
                continue;
            }
            let element = match diagnostic {
                Diagnostic::MissingImage { path, .. } => {
                    self.element_using(path).map(|(_, id)| id.to_string())
                }
                other => other.element().map(ToString::to_string),
            };
            let item = Problem {
                text: diagnostic.to_string(),
                element,
                scene: Some(self.current_scene.to_string()),
            };
            if !items.contains(&item) {
                items.push(item);
            }
        }
        for failure in &self.baking.failures {
            if !items.contains(failure) {
                items.push(failure.clone());
            }
        }
        if self.sent_problems.as_ref() != Some(&items) {
            self.sent_problems = Some(items.clone());
            self.send(ServerMessage::Problems { items });
        }
    }

    pub(crate) fn request_frame(&mut self) {
        self.needs_frame = true;
    }

    /// Drops a requested frame that would show the same picture, publishing the panel's view
    /// that it would have carried.
    pub(crate) fn skip_frame(&mut self) {
        if self.needs_frame && self.last_frame.is_some() {
            self.needs_frame = false;
            self.publish_properties();
        }
    }

    /// Whether a frame is wanted and will publish the panel's view with it.
    pub(crate) fn frame_requested(&self) -> bool {
        self.needs_frame && self.viewport.is_some()
    }

    // ---- rendering ------------------------------------------------------

    pub(crate) fn displayed_scene(&self) -> &Scene {
        self.key_gesture
            .as_ref()
            .and_then(|g| g.preview.as_ref())
            .or_else(|| self.panel_gesture.as_ref().and_then(|g| g.preview.as_ref()))
            .or(self.panel_pending.as_ref())
            .or(self.dry.preview.as_ref())
            .or_else(|| self.gesture.as_ref().and_then(|g| g.preview.as_ref()))
            .or_else(|| {
                self.shape_editing
                    .pen
                    .as_ref()
                    .and_then(|p| p.preview.as_ref())
            })
            .or_else(|| self.editor.as_ref().and_then(|e| e.preview.as_ref()))
            .or_else(|| self.document.scene(&self.current_scene))
            .expect("the current scene exists")
    }

    pub(crate) fn resolved(&self) -> ResolvedScene {
        let scene = self.displayed_scene();
        ff2_core::evaluate_with(
            scene,
            self.document.settings(),
            self.timeline.index(),
            self.timeline.ms(),
            &*self.context,
            &self.calls_for(scene.id()),
            &self.document.place_for(scene),
        )
    }

    /// Handles and guides for the frame: a selected arrow's, and anchor dots
    /// while Ctrl-dragging an end.
    fn overlay(&self, resolved: &ResolvedScene) -> Option<crate::protocol::Overlay> {
        let arrow = match self.selection.as_slice() {
            [id] => crate::path_ends::overlay(self.displayed_scene(), resolved, id),
            _ => None,
        };
        let anchors = self
            .gesture
            .as_ref()
            .map(|g| g.anchors.clone())
            .unwrap_or_default();
        let marquee = self.gesture.as_ref().and_then(|g| g.marquee.clone());
        let (mode, nodes) = self
            .shape_overlay(resolved)
            .unwrap_or((crate::protocol::OverlayMode::Selected, Vec::new()));
        let layout = self.layout_overlay(resolved);
        let text_cursor = self.text_cursor();
        let ghost = self.gesture.as_ref().and_then(|g| g.ghost.clone());
        let grid = self.dry_run_grid();
        let hover = self.node_hover_overlay(resolved);
        let relations =
            crate::binding_overlay::bindings(self.displayed_scene(), resolved, &self.selection);
        let moving = self.gesture.as_ref().is_some_and(|g| g.moves());
        let placeholders = crate::layout_overlay::placeholders(self.displayed_scene(), resolved);
        let resize = self.resize_overlay(resolved);
        (arrow.is_some()
            || resize.is_some()
            || !relations.is_empty()
            || hover.is_some()
            || !anchors.is_empty()
            || !nodes.is_empty()
            || marquee.is_some()
            || layout.is_some()
            || text_cursor.is_some()
            || ghost.is_some()
            || grid.is_some()
            || !placeholders.is_empty())
        .then_some(crate::protocol::Overlay {
            mode,
            arrow,
            anchors,
            nodes,
            marquee,
            layout,
            text_cursor,
            ghost,
            grid,
            hover,
            relations,
            moving,
            placeholders,
            resize,
        })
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
        self.report_diagnostics(&resolved);
        let (frame_width, frame_height) = frame_size(&settings, target_width);
        let scale = f64::from(target_width) / f64::from(settings.resolution.0);
        let regions = match &self.last_frame {
            Some(last) if last.scene == self.current_scene && last.device_width == target_width => {
                Some(changed_regions(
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
            .filter(|id| resolved.get(id).is_some_and(|e| e.alive))
            .filter_map(|id| {
                crate::layout_overlay::placeholder_box(self.displayed_scene(), &resolved, id)
                    .or_else(|| resolved.bounds_of(id))
                    .map(|b| ElementBounds {
                        id: id.to_string(),
                        x: b.x,
                        y: b.y,
                        w: b.w,
                        h: b.h,
                    })
            })
            .collect();
        let overlay = self.overlay(&resolved).map(Box::new);
        self.publish_properties_with(&resolved);
        self.send(ServerMessage::Geometry {
            seq,
            frame_width,
            frame_height,
            bounds,
            segment: self.timeline.index() as u32,
            ms: self.timeline.ms(),
            playing: self.timeline.is_playing(),
            preparing: self.preparing(),
            overlay,
        });
        self.last_frame = Some(LastFrame {
            scene: self.current_scene.clone(),
            device_width: target_width,
            resolved: resolved.clone(),
        });
        Some(RenderJob {
            context: self.context.clone(),
            seq,
            resolved,
            settings,
            target_width,
            regions,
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
        self.commit_forced(ops, false)
            .map_err(|refusal| match refusal {
                crate::components::Refusal::Op(error) => error,
                other => OpError::InvalidBinding(other.to_string()),
            })
    }

    /// `commit`, told whether to go ahead where regenerating a component breaks references.
    pub(crate) fn commit_forced(
        &mut self,
        mut ops: Vec<Op>,
        force: bool,
    ) -> Result<(), crate::components::Refusal> {
        self.check_function_bindings(&ops)?;
        let mut allocator = self.id_allocator.clone();
        self.refresh_components(&mut ops, &mut allocator, force)?;
        let transaction = Transaction::new(ops);
        self.history
            .commit(&mut self.document, transaction.clone())?;
        self.id_allocator = allocator;
        self.after_change(&transaction);
        Ok(())
    }

    /// The functions expressions may call. The editor sets them from its console backend.
    pub fn set_calls(&mut self, calls: Arc<dyn ff2_core::Calls + Send + Sync>) {
        self.calls = calls;
    }

    /// The generators of programmable components. The editor sets them from its console backend.
    pub fn set_generators(
        &mut self,
        generators: Arc<dyn ff2_core::component::Generators + Send + Sync>,
    ) {
        self.generators = generators;
    }

    /// Sends the state (and the panel view) again, for tests outside this crate.
    #[doc(hidden)]
    pub fn publish_state_for_tests(&mut self) {
        self.publish_state();
    }

    /// The current scene as it is evaluated and shown, for tests outside this crate.
    #[doc(hidden)]
    pub fn resolved_for_tests(&self) -> ResolvedScene {
        self.resolved()
    }

    /// Notices that generators changed, as the editor does between events, for tests outside
    /// this crate.
    #[doc(hidden)]
    pub fn poll_generator_changes_for_tests(&mut self) {
        self.poll_generator_changes();
    }

    /// Applies ops the way an edit would, for tests outside this crate.
    #[doc(hidden)]
    pub fn commit_for_tests(&mut self, ops: Vec<Op>) -> Result<(), OpError> {
        self.commit(ops)
    }

    pub(crate) fn after_change(&mut self, transaction: &Transaction) {
        // A popover's preview shows the document as it was.
        self.dry.preview = None;
        self.dry.grid = None;
        self.autosave.mark(transaction);
        self.diagnostics_dirty = true;
        if !self.baking.failures.is_empty() {
            self.baking.failures.clear();
            self.publish_problems();
        }
        self.thumbnails_changed();
        self.settle_current_scene();
        self.publish_state();
        self.request_frame();
        self.present.document_changed(&self.document);
        if transaction
            .ops
            .iter()
            .any(|op| matches!(op, Op::SetProjectSettings { .. }))
        {
            self.refresh_context();
            self.force_full_frame();
            self.present.force_full();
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
        self.timeline.settle(scene);
    }

    pub(crate) fn switch_scene(&mut self, id: SceneId) {
        if id != self.current_scene {
            self.current_scene = id;
            self.selection.clear();
            self.dry = Default::default();
            let scene = self
                .document
                .scene(&self.current_scene)
                .expect("the scene being opened exists");
            self.timeline = Timeline::at_start(scene);
            self.next_tick = None;
            self.thumbnails_reset();
            self.settle_current_scene();
            let opened = self.current_scene.clone();
            self.update_components_of(&opened);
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
        self.cancel_editor();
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
        self.cancel_editor();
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
        self.commit_editor();
        if self.selection.is_empty() {
            return;
        }
        let text = format!("{}.delete()", echo::target(&self.selection));
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        // Deleting a group already deletes what is inside it.
        let removed: Vec<ElementId> = self
            .selection
            .iter()
            .filter(|id| {
                !self
                    .selection
                    .iter()
                    .any(|other| other != *id && scene.is_within(id, other))
            })
            .cloned()
            .collect();
        // What reads a deleted element keeps its fallback value and a diagnostic.
        let _ = scene;
        let mut ops: Vec<Op> = Vec::new();
        ops.extend(removed.into_iter().map(|id| Op::RemoveElement {
            scene: self.current_scene.clone(),
            id,
        }));
        match self.commit(ops) {
            Ok(()) => self.echo(text),
            Err(error) => self.refuse("delete_selection", error),
        }
    }

    pub(crate) fn select(&mut self, ids: &[String]) {
        self.commit_editor();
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
        // An empty name goes back to the automatic one, the ID's text.
        let name = name
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| id.to_string());
        if !is_available_for_new_name(&name) {
            return self.refuse("rename_element", OpError::InvalidName(name));
        }
        let text = echo::rename_element(&id, Some(&name));
        let ops = match self.document.scene(&self.current_scene).map(|scene| {
            ff2_core::expr::edit::rename_ops(
                scene,
                &ff2_core::expr::edit::RenameTarget::Element(id.clone()),
                &name,
            )
        }) {
            Some(Ok(ops)) => ops,
            Some(Err(error)) => return self.refuse("rename_element", error),
            None => return self.refuse("rename_element", "unknown scene"),
        };
        match self.commit(ops) {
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

/// Whether a message must stop playback before it takes effect.
fn stops_playback(message: &ClientMessage) -> bool {
    !matches!(
        message,
        ClientMessage::Viewport { .. }
            | ClientMessage::FrameAck { .. }
            | ClientMessage::HitTest { .. }
            | ClientMessage::PointerMove { .. }
            | ClientMessage::ConsolePreview { .. }
            | ClientMessage::ConsoleComplete { .. }
            | ClientMessage::ConsoleHistory
            | ClientMessage::ConsoleInterrupt
            | ClientMessage::Play
            | ClientMessage::Next
            | ClientMessage::Back
            | ClientMessage::Select { .. }
            | ClientMessage::SetRecord { .. }
            | ClientMessage::Present { .. }
    )
}

/// The request name of a message that edits the document, if it does.
fn editing_request(message: &ClientMessage) -> Option<&'static str> {
    Some(match message {
        ClientMessage::DeleteSelection => "delete_selection",
        ClientMessage::CutSelection => "cut_selection",
        ClientMessage::Paste => "paste",
        ClientMessage::DuplicateSelection => "duplicate_selection",
        ClientMessage::ReorderSelection { .. } => "reorder_selection",
        ClientMessage::MoveElements { .. } => "move_elements",
        ClientMessage::PlaceImages { .. } => "place_images",
        ClientMessage::RenameElement { .. } => "rename_element",
        ClientMessage::AddScene => "add_scene",
        ClientMessage::DuplicateScene { .. } => "duplicate_scene",
        ClientMessage::RenameScene { .. } => "rename_scene",
        ClientMessage::MoveScene { .. } => "move_scene",
        ClientMessage::DeleteScene { .. } => "delete_scene",
        ClientMessage::AddCue => "add_cue",
        ClientMessage::RenameCue { .. } => "rename_cue",
        ClientMessage::DeleteCue { .. } => "delete_cue",
        ClientMessage::SetLifetime { .. } => "set_lifetime",
        ClientMessage::KeyEase { .. } => "key_ease",
        ClientMessage::KeyDelete { .. } => "key_delete",
        ClientMessage::KeyAddHere { .. } => "key_add_here",
        ClientMessage::TrackClear { .. } => "track_clear",
        ClientMessage::KeyHoldHere { .. } => "key_hold_here",
        ClientMessage::InsertTime { .. } => "insert_time",
        ClientMessage::RemoveTime { .. } => "remove_time",
        ClientMessage::KeyGestureBegin { .. } => "key_gesture",
        ClientMessage::BornHere { .. } => "born_here",
        ClientMessage::NewDrawing { .. } => "new_drawing",
        ClientMessage::NodeCommand { .. } => "node_command",
        ClientMessage::PenFinish { .. } => "pen_finish",
        ClientMessage::ArrowToToken { .. } => "arrow_to_token",
        ClientMessage::Undo => "undo",
        ClientMessage::Redo => "redo",
        _ => return None,
    })
}

pub(crate) fn changed_regions(
    resolved: &ResolvedScene,
    previous: &ResolvedScene,
    scale: f64,
    frame_width: u32,
    frame_height: u32,
) -> Vec<Region> {
    const NOTHING: Region = Region {
        x: 0,
        y: 0,
        width: 1,
        height: 1,
    };
    let regions: Vec<Region> = resolved
        .changed_areas(previous)
        .into_iter()
        .filter_map(|area| {
            let left = ((area.x * scale).floor() - REGION_MARGIN).max(0.0);
            let top = ((area.y * scale).floor() - REGION_MARGIN).max(0.0);
            let right =
                (((area.x + area.w) * scale).ceil() + REGION_MARGIN).min(f64::from(frame_width));
            let bottom =
                (((area.y + area.h) * scale).ceil() + REGION_MARGIN).min(f64::from(frame_height));
            (right > left && bottom > top).then_some(Region {
                x: left as u32,
                y: top as u32,
                width: (right - left) as u32,
                height: (bottom - top) as u32,
            })
        })
        .collect();
    if regions.is_empty() {
        vec![NOTHING]
    } else {
        regions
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
        for problem in &reload.problems {
            self.notice(
                NoticeLevel::Warning,
                &format!("project.toml: {problem}"),
                None,
            );
        }
        for (name, count, color) in &reload.replaced_colors {
            let uses = if *count == 1 {
                "use now uses"
            } else {
                "uses now use"
            };
            let text = format!("Removed color {name}: {count} {uses} its last value {color}.");
            self.notice(NoticeLevel::Info, &text, None);
        }
        if reload.transaction.is_empty() {
            return;
        }
        self.stop_playback();
        self.cancel_gesture();
        self.cancel_editor();
        self.diagnostics_dirty = true;
        self.thumbnails_changed();
        match self
            .history
            .commit(&mut self.document, reload.transaction.clone())
        {
            Ok(()) => {
                self.settle_current_scene();
                self.refresh_context();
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

/// One frame at 30 per second.
const TICK: Duration = Duration::from_micros(33_333);

impl Session {
    pub(crate) fn current(&self) -> &Scene {
        self.document
            .scene(&self.current_scene)
            .expect("the current scene exists")
    }

    pub(crate) fn track_rows(&self) -> Vec<TrackRow> {
        let scene = self.displayed_scene();
        let index = self.timeline.index().min(scene.segments().len() - 1);
        let segment = scene.segments()[index].id().clone();
        let mut rows = Vec::new();
        // The slide's own keyed variables, shown when nothing is selected.
        if self.selection.is_empty() {
            for (name, var) in scene.vars() {
                let ff2_core::VarValue::Keys(track) = &var.value else {
                    continue;
                };
                rows.push(TrackRow {
                    element: ff2_core::key_edit::SLIDE_OWNER.to_string(),
                    label: "slide".to_string(),
                    property: format!("vars.{name}"),
                    parent: None,
                    depth: 0,
                    alive: true,
                    keys: track
                        .iter()
                        .filter(|k| k.seg == segment)
                        .map(|k| KeyInfo {
                            at: k.at,
                            ease: crate::echo::ease_label(k.ease).to_string(),
                            value: key_value_label(&k.v),
                        })
                        .collect(),
                });
            }
        }
        for element in scene.elements() {
            self.collect_track_rows(
                scene, element, None, 0, true, false, index, &segment, &mut rows,
            );
        }
        rows
    }

    /// Rows for `element` and its descendants: shown when nothing is selected, or when the
    /// element or one of its ancestors is selected.
    #[allow(clippy::too_many_arguments)]
    fn collect_track_rows(
        &self,
        scene: &Scene,
        element: &Element,
        parent: Option<&ElementId>,
        depth: u32,
        parent_alive: bool,
        ancestor_selected: bool,
        index: usize,
        segment: &ff2_core::SegmentId,
        rows: &mut Vec<TrackRow>,
    ) {
        let (first, last) = scene.lifetime_range(element.lifetime());
        let alive = parent_alive && (first..=last).contains(&index);
        let selected = ancestor_selected || self.selection.contains(element.id());
        if self.selection.is_empty() || selected {
            for (property, track) in element.tracks() {
                let keys: Vec<KeyInfo> = track
                    .iter()
                    .filter(|k| &k.seg == segment)
                    .map(|k| KeyInfo {
                        at: k.at,
                        ease: crate::echo::ease_label(k.ease).to_string(),
                        value: key_value_label(&k.v),
                    })
                    .collect();
                // A selected element's animated properties show even where they have no keys
                // here, so a key can be added in any segment, an empty one included (FR-018).
                if !keys.is_empty() || (selected && !self.selection.is_empty() && !track.is_empty())
                {
                    rows.push(TrackRow {
                        element: element.id().to_string(),
                        label: element.name().to_string(),
                        property: property.name().to_string(),
                        parent: parent.map(ToString::to_string),
                        depth,
                        alive,
                        keys,
                    });
                }
            }
        }
        if self.selection.is_empty() || selected {
            for (name, var) in element.vars() {
                let ff2_core::VarValue::Keys(track) = &var.value else {
                    continue;
                };
                let keys: Vec<KeyInfo> = track
                    .iter()
                    .filter(|k| &k.seg == segment)
                    .map(|k| KeyInfo {
                        at: k.at,
                        ease: crate::echo::ease_label(k.ease).to_string(),
                        value: key_value_label(&k.v),
                    })
                    .collect();
                if !keys.is_empty() || (selected && !self.selection.is_empty()) {
                    rows.push(TrackRow {
                        element: element.id().to_string(),
                        label: element.name().to_string(),
                        property: format!("vars.{name}"),
                        parent: parent.map(ToString::to_string),
                        depth,
                        alive,
                        keys,
                    });
                }
            }
        }
        for child in element.children() {
            self.collect_track_rows(
                scene,
                child,
                Some(element.id()),
                depth + 1,
                alive,
                selected,
                index,
                segment,
                rows,
            );
        }
    }

    // ---- present window (feature 013) ---------------------------------

    pub fn present_connected(&mut self) {
        self.present.connected();
    }

    pub fn present_disconnected(&mut self) {
        self.present.disconnected();
    }

    pub fn handle_present(&mut self, message: crate::present_protocol::PresentClientMessage) {
        self.present.handle(&self.document, message, Instant::now());
    }

    pub fn present_deadline(&self) -> Option<Instant> {
        self.present.deadline()
    }

    pub fn present_tick(&mut self, now: Instant) {
        self.present.tick(&self.document, now);
    }

    pub fn take_present_outbound(&mut self) -> Vec<crate::present_protocol::PresentServerMessage> {
        self.present.take_outbound(&self.document)
    }

    pub fn next_present_render(&mut self) -> Option<RenderJob> {
        let context = self.context.clone();
        let baking = &self.baking;
        self.present
            .next_render(&self.document, &context, &|id| baking.playing(id))
    }

    /// The present window's state, for tests.
    pub fn present(&self) -> &crate::present::PresentSession {
        &self.present
    }

    /// The present window's state, for tests that drive its clock.
    pub fn present_mut(&mut self) -> (&mut crate::present::PresentSession, &Document) {
        (&mut self.present, &self.document)
    }

    pub fn timeline_deadline(&self) -> Option<Instant> {
        match (self.next_tick, self.thumbnail_deadline()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    pub fn timeline_tick(&mut self, now: Instant) {
        if !self.timeline.is_playing() {
            self.next_tick = None;
            return;
        }
        let scene = self.current().clone();
        match self.timeline.tick(&scene, now) {
            Tick::Idle => self.next_tick = None,
            Tick::Moved => {
                // On a fixed grid, so that timer delays do not add up.
                let planned = self.next_tick.unwrap_or(now) + TICK;
                self.next_tick = Some(planned.max(now));
                self.request_frame();
            }
            Tick::Finished => self.playback_ended(),
        }
    }

    /// Clears the small differences partial frames can leave on rotated edges.
    fn playback_ended(&mut self) {
        self.next_tick = None;
        self.force_full_frame();
        self.publish_state();
        self.apply_pending_images();
    }

    pub(crate) fn stop_playback(&mut self) {
        if self.timeline.is_playing() {
            self.timeline.stop();
            self.playback_ended();
        }
    }

    fn playback_command(&mut self, command: fn(&mut Timeline, &Scene, Instant)) {
        self.cancel_gesture();
        self.commit_editor();
        // A scene whose bindings call Python functions is baked first, so playback runs none.
        if !self.timeline.is_playing() {
            let scene = self.current_scene.clone();
            if !self.bake_before(crate::baking::Intent::Playback(command), &[scene]) {
                return;
            }
        }
        self.playback_now(command);
    }

    pub(crate) fn start_present(&mut self, from: crate::present_protocol::PresentStart) {
        let segment = self.timeline.index();
        self.present
            .start(&self.document, from, &self.current_scene, segment);
    }

    pub(crate) fn playback_now(&mut self, command: fn(&mut Timeline, &Scene, Instant)) {
        let scene = self.current().clone();
        let now = Instant::now();
        let before = self.timeline.index();
        command(&mut self.timeline, &scene, now);
        if self.timeline.is_playing() {
            self.next_tick = Some(now + TICK);
        } else {
            self.next_tick = None;
            self.force_full_frame();
        }
        if self.timeline.index() != before {
            self.publish_state();
        }
        self.request_frame();
    }

    pub(crate) fn move_playhead_within_segment(&mut self, ms: u32) {
        let scene = self.current().clone();
        self.timeline
            .seek(&scene, self.timeline.index(), f64::from(ms));
        self.request_frame();
    }

    fn moved_playhead(&mut self, previous_segment: usize) {
        if self.timeline.index() != previous_segment {
            self.publish_state();
        }
        self.request_frame();
    }

    fn seek(&mut self, segment: &str, ms: f64) {
        let scene = self.current().clone();
        let Some(index) = SegmentId::parse(segment)
            .ok()
            .and_then(|id| scene.segment_index(&id))
        else {
            return self.refuse("seek", "unknown segment");
        };
        let before = self.timeline.index();
        self.timeline.seek(&scene, index, ms);
        self.moved_playhead(before);
    }

    fn go_segment(&mut self, index: usize) {
        let scene = self.current().clone();
        let before = self.timeline.index();
        self.timeline.seek(&scene, index, f64::MAX);
        self.moved_playhead(before);
    }

    fn step_frames(&mut self, count: i32) {
        let scene = self.current().clone();
        let before = self.timeline.index();
        self.timeline.step_frames(&scene, count);
        self.moved_playhead(before);
    }

    fn go_edge(&mut self, end: bool) {
        let scene = self.current().clone();
        let before = self.timeline.index();
        self.timeline
            .seek(&scene, before, if end { f64::MAX } else { 0.0 });
        self.moved_playhead(before);
    }

    fn go_key(&mut self, forward: bool) {
        let scene = self.current().clone();
        let ids = (!self.selection.is_empty()).then(|| self.selection.clone());
        let index = self.timeline.index();
        let times = key_times(&scene, ids.as_deref(), index);
        let ms = self.timeline.ms();
        let target = if forward {
            times.iter().copied().find(|t| f64::from(*t) > ms)
        } else {
            times.iter().rev().copied().find(|t| f64::from(*t) < ms)
        };
        if let Some(target) = target {
            self.timeline.seek(&scene, index, f64::from(target));
            self.request_frame();
        }
    }

    fn set_record(&mut self, on: bool) {
        self.timeline.record = on;
        self.publish_state();
    }

    fn add_cue(&mut self) {
        self.commit_editor();
        let scene = self.current().clone();
        let colors = self.document.settings().colors.clone();
        match add_cue(
            &scene,
            &colors,
            self.timeline.index(),
            self.timeline.ms(),
            None,
        ) {
            Ok(edit) => match self.commit(edit.ops) {
                Ok(()) => {
                    self.echo("cue()".to_string());
                    if let Some(new) = edit.moved_to {
                        let scene = self.current().clone();
                        let index = scene.segment_index(&new).unwrap_or(0);
                        self.timeline.seek(&scene, index, 0.0);
                        self.publish_state();
                        self.request_frame();
                    }
                }
                Err(error) => self.refuse("add_cue", error),
            },
            Err(error) => self.refuse("add_cue", error),
        }
    }

    fn segment_position(&self, segment: &str) -> Option<usize> {
        SegmentId::parse(segment)
            .ok()
            .and_then(|id| self.current().segment_index(&id))
    }

    fn rename_cue(&mut self, segment: &str, name: Option<String>) {
        let Some(index) = self.segment_position(segment) else {
            return self.refuse("rename_cue", "unknown segment");
        };
        let name = name.filter(|n| !n.is_empty());
        let op = Op::RenameCue {
            scene: self.current_scene.clone(),
            id: self.current().segments()[index].id().clone(),
            name: name.clone(),
        };
        match self.commit(vec![op]) {
            Ok(()) => self.echo(echo::rename_cue(index, name.as_deref())),
            Err(error) => self.refuse("rename_cue", error),
        }
    }

    fn delete_cue(&mut self, segment: &str) {
        let Some(index) = self.segment_position(segment) else {
            return self.refuse("delete_cue", "unknown segment");
        };
        let scene = self.current().clone();
        let result = delete_cue(&scene, index).and_then(|ops| self.commit(ops));
        match result {
            Ok(()) => self.echo(echo::delete_cue(index)),
            Err(error) => self.refuse("delete_cue", error),
        }
    }

    fn set_lifetime(&mut self, id: &str, from: Option<u32>, to: Option<u32>) {
        let Ok(id) = ElementId::parse(id) else {
            return self.refuse("set_lifetime", "unknown element");
        };
        let scene = self.current();
        let Some(element) = scene.element(&id) else {
            return self.refuse("set_lifetime", "unknown element");
        };
        let segment = |index: Option<u32>| {
            index.and_then(|i| scene.segments().get(i as usize).map(|s| s.id().clone()))
        };
        let lifetime = Lifetime {
            from: segment(from),
            to: segment(to),
        };
        let text = echo::lifetime(&id, element.lifetime(), &lifetime, from, to);
        let op = Op::SetLifetime {
            scene: self.current_scene.clone(),
            id,
            lifetime,
        };
        match self.commit(vec![op]) {
            Ok(()) => self.echo(text),
            Err(error) => self.refuse("set_lifetime", error),
        }
    }

    fn born_here(&mut self, fade: bool) {
        if self.selection.is_empty() {
            return;
        }
        self.commit_editor();
        let fade_ms = fade.then_some(DEFAULT_FADE_MS);
        let scene = self.current().clone();
        let text = echo::born_here(&self.selection, fade);
        let result = born_here(
            &scene,
            &self.selection,
            self.timeline.index(),
            fade_ms,
            &self.document.settings().defaults,
        )
        .and_then(|ops| self.commit(ops));
        match result {
            Ok(()) => self.echo(text),
            Err(error) => self.refuse("born_here", error),
        }
    }
}
