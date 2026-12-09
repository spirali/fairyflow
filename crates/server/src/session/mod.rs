//! The session: owns the document and handles every command in order. It does
//! no I/O of its own, so it can be driven directly by tests.

mod edit;
mod frame;
mod playback;
mod publish;

use crate::autosave::Autosave;
use crate::console::ConsoleControl;
use crate::echo;
use crate::eval_cache::Slot;
use crate::events::{EditorEvent, EventSink};
use crate::playback::{Tick, Timeline};
use crate::protocol::{
    ClientMessage, ConsoleLineKind, ElementBounds, KeyInfo, NoticeAction, NoticeLevel, SceneRow,
    SegmentRow, ServerMessage, TrackRow, TreeRow,
};
use crate::render_worker::RenderJob;
use fairyflow_core::eval::Diagnostic;
use fairyflow_core::ids::is_available_for_new_name;
use fairyflow_core::timeline::{add_cue, born_here, delete_cue};
use fairyflow_core::{
    Document, Element, ElementId, History, IdAllocator, Lifetime, Op, OpError, ResolvedScene,
    Scene, SceneId, SegmentId, Transaction,
};
use fairyflow_project::{LoadedProject, ProjectFiles};
use fairyflow_raster::{Region, RenderContext, frame_size};
use std::collections::HashSet;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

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
    resolved: Arc<ResolvedScene>,
}

/// What a component's inputs at the playhead depend on: the document, the moment, what lies
/// outside the scene (images loaded, functions) and the component.
pub(crate) type InputsKey = (
    crate::eval_cache::SceneRevision,
    (usize, f64),
    (u64, u64),
    fairyflow_core::ElementId,
);

pub struct Session {
    /// Shared with a running console command, which copies it only when it first edits
    /// (feature 024, FR-009b).
    pub(crate) document: Arc<Document>,
    pub(crate) files: ProjectFiles,
    pub(crate) history: History,
    pub(crate) current_scene: SceneId,
    current_index: usize,
    pub(crate) selection: Vec<ElementId>,
    /// The slide itself is selected (feature 036): view state, never saved.
    pub(crate) slide_selected: bool,
    /// Whether the canvas shows zoom groups and the slide camera as played or unzoomed.
    pub(crate) view_mode: crate::protocol::ViewMode,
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
    /// The folders and files of the project's code (feature 029).
    pub(crate) code_tree: crate::code_reload::CodeTree,
    /// The functions expressions may call: the console backend's, or none (feature 021).
    pub(crate) calls: Arc<dyn fairyflow_core::Calls + Send + Sync>,
    /// The generators of programmable components: the console backend's, or none (feature 023).
    pub(crate) generators: Arc<dyn fairyflow_core::component::Generators + Send + Sync>,
    /// The generator changes the session has seen, and the scenes still to be brought up to date
    /// with them when they are opened (feature 023).
    pub(crate) generator_changes: u64,
    pub(crate) outdated_scenes: std::collections::BTreeSet<SceneId>,
    /// Components to generate again because a function their inputs call changed (feature 023).
    pub(crate) function_outdated: std::collections::BTreeSet<(SceneId, ElementId)>,
    /// Which components were compared with their code, and which differ (feature 023, R-12).
    pub(crate) stale: crate::stale::StaleState,
    /// Bakes of scenes that call functions, for Play and Present (feature 021).
    pub(crate) baking: crate::baking::Baking,
    /// A talk waiting to be played in the native player, and whether one is being prepared.
    player_job: Option<crate::native_player::PlayerJob>,
    player_preparing: bool,
    /// The generation of `calls` the session last drew with.
    pub(crate) calls_generation: u64,
    pub(crate) editor: Option<crate::editor::EditorSession>,
    pub(crate) timeline: Timeline,
    /// Turns instants into the milliseconds the playhead counts in.
    clock: crate::playback::Clock,
    pub(crate) thumbnails: crate::thumbnails::Thumbnails,
    next_tick: Option<Instant>,
    pub(crate) diagnostics_dirty: bool,
    pub(crate) context: Arc<RenderContext>,
    /// Told when a formula that took too long has been typeset (feature 031); every new
    /// context gets it.
    formula_listener: Option<FormulaListener>,
    context_fonts: fairyflow_core::FontSettings,
    reported: HashSet<(SceneId, Diagnostic)>,
    pub(crate) watched: crate::files::WatchedFiles,
    /// The current scene's diagnostics at the last frame, for the problem list.
    scene_diagnostics: Vec<Diagnostic>,
    pub(crate) launcher: crate::external_editor::Launcher,
    /// Where each running program's open attempt came from.
    pub(crate) running_origins: std::collections::HashMap<PathBuf, crate::external_editor::Origin>,
    pub(crate) pending_confirmation: Option<crate::external_editor::PendingConfirmation>,
    /// Why files cannot be watched, if they cannot.
    watch_problem: Option<String>,
    pub(crate) next_confirmation: u32,
    /// What the window was last sent: the panel, the tree's swatches, the styles and the
    /// problems.
    sent: crate::sent::Sent,
    /// The style each creation tool gives new elements, where one was chosen. Not part of the
    /// document, and empty when the editor opens (feature 028, FR-015).
    tool_styles: std::collections::BTreeMap<crate::protocol::Tool, String>,
    /// The style the Styles view shows, and a rename of it that is on its way.
    selected_style: Option<String>,
    pub(crate) style_rename: Option<(String, String)>,
    /// While on, canvas clicks pick an element for a field instead of selecting.
    pub(crate) pick_mode: bool,
    /// A live preview from the properties panel (research R-02).
    pub(crate) panel_gesture: Option<crate::panel_gesture::PanelGesture>,
    /// What a drag shows of the components it changes, and what the generator worker is asked.
    pub(crate) live: std::cell::RefCell<crate::components::Live>,
    pub(crate) key_gesture: Option<crate::key_gesture::KeyGesture>,
    /// The present window's place in the talk (feature 013).
    pub(crate) present: crate::present::PresentSession,
    /// A committed panel change shown at once while its console command runs (research R-14).
    pub(crate) panel_pending: Option<Scene>,
    /// The open popover's dry run (research R-12).
    pub(crate) dry: crate::layout::DryRunView,
    /// Evaluations shared until something they read changes (feature 024).
    pub(crate) eval_cache: crate::eval_cache::EvalCache,
    /// What the shown scene's expressions read, for the binding lines (feature 024).
    pub(crate) references: crate::eval_cache::Memo<
        crate::eval_cache::SceneRevision,
        std::sync::Arc<Vec<crate::binding_overlay::Reference>>,
    >,
    /// The selected component's inputs at the playhead, for the panel (feature 023).
    pub(crate) component_inputs:
        crate::eval_cache::Memo<InputsKey, Option<fairyflow_core::component::Inputs>>,
    project_name: std::cell::OnceCell<String>,
    events: Option<EventSink>,
    pub(crate) next_server_request: u32,
    /// The window's tool session of the latest press (research R-02).
    pub(crate) tool_session: u32,
    /// Work waiting to run off the session's thread (previews, image checks, imports).
    pub(crate) background: Vec<crate::assets::BackgroundJob>,
    /// The last copy or cut: lives as long as the editor and is never saved (feature 016).
    pub(crate) clipboard: Option<fairyflow_core::copy::Clip>,
    /// A duplicate, paste or Ctrl+drag waiting for the answer about drawing files.
    pub(crate) pending_copy: Option<(u32, crate::clipboard::PendingCopy)>,
}

/// Whether the canvas may use the system's fonts. `FAIRYFLOW_SYSTEM_FONTS=0` limits
/// it to the project's fonts, so documentation screenshots match on any machine.
fn system_fonts() -> bool {
    std::env::var("FAIRYFLOW_SYSTEM_FONTS").map_or(true, |value| value != "0")
}

/// A render context for the project's font folders and aliases, and the aliases that could not
/// be set.
fn new_context(
    root: &std::path::Path,
    fonts: &fairyflow_core::FontSettings,
) -> (Arc<RenderContext>, Vec<(String, String)>) {
    let (context, unresolved) = RenderContext::for_project(root, fonts, system_fonts());
    context.set_typesetter(Some(fairyflow_math::shared()));
    (Arc::new(context), unresolved)
}

fn alias_warning((generic, font): &(String, String)) -> String {
    format!("project.toml: the font \"{font}\" for {generic} was not found.")
}

type FormulaListener = Arc<dyn Fn() + Send + Sync>;

type Editors = std::collections::BTreeMap<String, Vec<String>>;

/// A key's value, short enough for a tooltip.
pub(crate) fn key_value_label(value: &fairyflow_core::Value) -> String {
    match value {
        fairyflow_core::Value::Number(n) => crate::panel::number(n.to_f64()),
        fairyflow_core::Value::Color(c) => c.to_string(),
        fairyflow_core::Value::Shape(shape) => format!("{} nodes", shape.nodes().len()),
        fairyflow_core::Value::Point(x, y) => {
            format!(
                "({}, {})",
                crate::panel::number(x.to_f64()),
                crate::panel::number(y.to_f64())
            )
        }
        fairyflow_core::Value::Dash(lengths) if lengths.is_empty() => "solid".to_string(),
        fairyflow_core::Value::Dash(lengths) => crate::dash::text(lengths),
        fairyflow_core::Value::Bool(b) => b.to_string(),
        fairyflow_core::Value::Str(s) => s.clone(),
        fairyflow_core::Value::Linear(g) => format!(
            "gradient {}° ({} stops)",
            crate::panel::number(g.angle.to_f64()),
            g.stops.len()
        ),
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
    let (first, last) = scene.lifetime_range(element.lifetime());
    let alive = parent_alive && (first..=last).contains(&segment);
    TreeRow {
        id: element.id().to_string(),
        name: element.name().map(str::to_string),
        kind: element.kind().shown_name().to_string(),
        run: element.kind().lays_out(),
        container: matches!(element.kind(), fairyflow_core::model::ElementKind::Group(_)),
        children: element
            .children()
            .iter()
            .map(|child| {
                let inside = matches!(
                    element.kind(),
                    fairyflow_core::model::ElementKind::Component(_)
                );
                tree_row(scene, child, segment, alive, locked || inside, editors)
            })
            .collect(),
        alive,
        locked,
        file: match element.kind() {
            fairyflow_core::model::ElementKind::Image(image) => Some(image.path().to_string()),
            _ => None,
        },
        program: match element.kind() {
            fairyflow_core::model::ElementKind::Image(image) => {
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
        let code_root = project.files.root().to_path_buf();
        let session = Session {
            document: Arc::new(project.document),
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
            code_tree: crate::code_reload::CodeTree::scan(&code_root),
            calls: Arc::new(fairyflow_core::NoCalls),
            generators: Arc::new(fairyflow_core::component::NoGenerators),
            generator_changes: 0,
            outdated_scenes: Default::default(),
            function_outdated: Default::default(),
            stale: Default::default(),
            baking: Default::default(),
            player_job: None,
            player_preparing: false,
            calls_generation: 0,
            editor: None,
            timeline,
            clock: Default::default(),
            thumbnails: Default::default(),
            next_tick: None,
            diagnostics_dirty: true,
            context,
            context_fonts,
            formula_listener: None,
            watched: Default::default(),
            scene_diagnostics: Vec::new(),
            launcher: Default::default(),
            running_origins: Default::default(),
            pending_confirmation: None,
            watch_problem: None,
            next_confirmation: 0,
            reported: HashSet::new(),
            sent: Default::default(),
            tool_styles: Default::default(),
            selected_style: None,
            style_rename: None,
            pick_mode: false,
            slide_selected: false,
            view_mode: Default::default(),
            panel_gesture: None,
            live: std::cell::RefCell::default(),
            key_gesture: None,
            present: crate::present::PresentSession::default(),
            panel_pending: None,
            dry: Default::default(),
            eval_cache: Default::default(),
            references: Default::default(),
            component_inputs: Default::default(),
            project_name: Default::default(),
            events: None,
            next_server_request: 0,
            tool_session: 0,
            background: Vec::new(),
            clipboard: None,
            pending_copy: None,
        };
        (session, unresolved)
    }

    /// Sets what is told when a formula that took too long has been typeset.
    pub(crate) fn set_formula_listener(&mut self, listener: impl Fn() + Send + Sync + 'static) {
        let listener: Arc<dyn Fn() + Send + Sync> = Arc::new(listener);
        self.context.set_formula_listener(Some(listener.clone()));
        self.formula_listener = Some(listener);
    }

    /// Fonts come with the context, so new font paths need a new one.
    fn refresh_context(&mut self) {
        let fonts = self.document.settings().fonts.clone();
        if fonts != self.context_fonts {
            let (context, unresolved) = new_context(self.files.root(), &fonts);
            // The last good version of each image survives new fonts (FR-006).
            fairyflow_raster::image_cache::carry_images(&self.context, &context);
            context.set_formula_listener(self.formula_listener.clone());
            self.context = context;
            self.context_fonts = fonts;
            self.eval_cache.invalidate();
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
        for diagnostic in &resolved.diagnostics {
            // An element's own missing font is shown at its font field while the element is
            // selected, so it is not also a notice, whoever set the font (FR-018).
            if let Diagnostic::MissingFont {
                element: Some(id),
                member: Some(_),
                ..
            } = diagnostic
                && self.selection.contains(id)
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
        self.in_flight = None;
        self.last_frame = None;
        self.needs_frame = true;
        self.outbound.clear();
        self.sent = Default::default();
        self.pick_mode = false;
        self.panel_gesture = None;
        self.key_gesture = None;
        self.editor = None;
        self.thumbnails_reset();
        self.image_thumbnails_reset();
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
                alt,
                tool_session,
            } => {
                self.tool_session = tool_session;
                self.pointer_down(x, y, tool, extend, snap, alt)
            }
            ClientMessage::PointerMove {
                x,
                y,
                snap,
                constrain,
                alt,
            } => self.pointer_move(x, y, snap, constrain, alt),
            ClientMessage::NodeEdit { id } => self.set_node_edit(id),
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
            ClientMessage::SelectSlide => self.select_slide(),
            ClientMessage::SetViewMode { mode } => self.set_view_mode(mode),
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
            ClientMessage::RenameElement { id, name } => self.rename_element(id, name),
            ClientMessage::OpenScene { id } => self.open_scene(&id),
            ClientMessage::KeepStale { id } => self.keep_stale(&id),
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
            ClientMessage::TrustAnswer { trust } => self.trust_answer(trust),
            ClientMessage::TrustProject => self.trust_project(),
            ClientMessage::WithdrawTrust => self.withdraw_trust(),
            ClientMessage::OpenCode { file, line } => self.open_code(&file, line),
            ClientMessage::EditComponentCode { id } => self.edit_component_code(&id),
            ClientMessage::PanelEdit {
                request,
                targets,
                target,
                change,
            } => self.panel_edit(request, &targets, &target, &change),
            ClientMessage::Ping => self.send(ServerMessage::Pong),
            ClientMessage::CheckExpression {
                request,
                id,
                key,
                text,
                others,
            } => self.check_expression(request, &id, &key, &text, &others),
            ClientMessage::PanelGestureBegin {
                targets,
                target,
                member,
            } => self.panel_gesture_begin(&targets, target, member),
            ClientMessage::PanelGestureUpdate { value } => self.panel_gesture_update(value),
            ClientMessage::PanelGestureEnd { request } => self.panel_gesture_end(request),
            ClientMessage::PanelGestureCancel => self.panel_gesture_cancel(),
            ClientMessage::PickMode { on } => self.pick_mode = on,
            ClientMessage::GoPropertyKey {
                id,
                member,
                forward,
            } => self.go_property_key(id, &member, forward),
            ClientMessage::HitTest { x, y } => {
                let resolved = self.resolved();
                let id = crate::layout_overlay::hit_with_placeholders(
                    self.displayed_scene(),
                    &resolved,
                    x,
                    y,
                    self.pick_mode,
                    &*self.context,
                );
                // Picking for a field also names the tag or code line clicked inside the
                // element (FR-015).
                let part = id
                    .as_ref()
                    .filter(|_| self.pick_mode)
                    .and_then(|id| self.part_at(&resolved, id, x, y));
                let id = id.map(|id| id.to_string());
                self.send(ServerMessage::HitResult { id, part });
            }
            ClientMessage::OpenEditorAt { x, y } => self.open_editor_at(x, y),
            ClientMessage::OpenEditor { id } => self.open_editor(id),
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
            ClientMessage::SetLifetime { id, from, to } => self.set_lifetime(id, from, to),
            ClientMessage::KeyEase { picks, ease } => self.key_ease(&picks, &ease),
            ClientMessage::KeyDelete { picks } => self.key_delete(&picks),
            ClientMessage::KeyAddHere {
                element,
                property,
                segment,
                ms,
            } => self.key_add_here(element, &property, &segment, ms),
            ClientMessage::TrackClear { element, property } => self.track_clear(element, &property),
            ClientMessage::KeyHoldHere {
                element,
                property,
                segment,
                ms,
            } => self.key_hold_here(element, &property, &segment, ms),
            ClientMessage::InsertTime { ms } => self.change_time(true, ms),
            ClientMessage::RemoveTime { ms } => self.change_time(false, ms),
            ClientMessage::SetSegmentDuration { index, ms } => {
                self.set_segment_duration(index as usize, ms);
            }
            ClientMessage::RemoveIdleTime { index } => self.remove_idle_time(index as usize),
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
            ClientMessage::PresentNative => self.present_native(),
            ClientMessage::KeyGestureCancel => self.key_gesture_cancel(),
            ClientMessage::BornHere { fade } => self.born_here(fade),
            ClientMessage::NewDrawing { name, w, h } => self.new_drawing(name, w, h),
            ClientMessage::ToolStyle { tool, style } => self.set_tool_style(tool, style),
            ClientMessage::SelectStyle { name } => self.select_style(name),
            ClientMessage::ConfirmProgramAnswer { request, allow } => {
                self.confirm_program_answer(request, allow)
            }
            ClientMessage::OpenProjectFile { file } => self.open_project_file(file),
            ClientMessage::SaveProjectFile {
                file,
                text,
                base_digest,
            } => self.save_project_file(file, text, base_digest),
            ClientMessage::OpenInProgram { id } => self.open_in_program(&id, None),
            ClientMessage::LayoutAction { request, action } => self.layout_action(request, &action),
            ClientMessage::DryRun { seq, action } => self.dry_run(seq, &action),
            ClientMessage::DryRunClear => self.dry_run_clear(),
            ClientMessage::ListAssets => self.list_assets(),
            ClientMessage::AssetPreview { path } => self.asset_preview(path),
            ClientMessage::CheckImage { path } => self.check_image(path),
            ClientMessage::PlaceImage { path } => self.place_image(&path),
            ClientMessage::PlaceImages { paths, x, y } => self.place_images(&paths, x, y),
            ClientMessage::FrameAck { seq } => {
                if self.in_flight == Some(seq) {
                    self.in_flight = None;
                }
            }
        }
        // A reload that waited for this gesture or playback can show now.
        self.apply_pending_images();
        self.try_start_code_reload();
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
        self.console_line(ConsoleLineKind::Echo, text);
    }

    pub(crate) fn notice(&mut self, level: NoticeLevel, text: &str, action: Option<NoticeAction>) {
        if level == NoticeLevel::Warning {
            self.problem(text);
        }
        self.send(ServerMessage::Notice {
            level,
            text: text.to_string(),
            action,
            location: crate::code_reload::location_in(text),
        });
    }

    /// Where events go from now on.
    pub fn set_events(&mut self, sink: EventSink) {
        self.events = Some(sink);
    }

    pub(crate) fn raise(&self, event: EditorEvent) {
        if let Some(sink) = &self.events {
            sink(event);
        }
    }

    pub(crate) fn problem(&self, text: &str) {
        self.raise(EditorEvent::Problem {
            at: SystemTime::now(),
            text: text.to_string(),
        });
    }

    pub(crate) fn refuse(&mut self, request: &str, reason: impl ToString) {
        self.send(ServerMessage::Refused {
            request: request.to_string(),
            reason: reason.to_string(),
        });
    }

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
        // On the whole list, so that regenerated component output is checked too.
        self.check_math(&ops)?;
        Ok(self.commit_transaction(ops, allocator)?)
    }

    /// Makes `ops`, which need no further work, one undo step and shows the result.
    /// `allocator` has the IDs they use taken.
    fn commit_transaction(&mut self, ops: Vec<Op>, allocator: IdAllocator) -> Result<(), OpError> {
        let transaction = Transaction::new(ops);
        self.history
            .commit(Arc::make_mut(&mut self.document), transaction.clone())?;
        self.id_allocator = allocator;
        self.after_change(&transaction);
        Ok(())
    }

    /// The functions expressions may call. The editor sets them from its console backend.
    pub fn set_calls(&mut self, calls: Arc<dyn fairyflow_core::Calls + Send + Sync>) {
        self.calls = calls;
        self.eval_cache.invalidate();
    }

    /// The generators of programmable components. The editor sets them from its console backend.
    pub fn set_generators(
        &mut self,
        generators: Arc<dyn fairyflow_core::component::Generators + Send + Sync>,
    ) {
        self.generators = generators;
        self.schedule_stale_check();
    }

    /// Sends the state (and the panel view) again, for tests outside this crate.
    #[doc(hidden)]
    pub fn publish_state_for_tests(&mut self) {
        self.publish_state();
    }

    /// The current scene as it is evaluated and shown, for tests outside this crate.
    #[doc(hidden)]
    pub fn resolved_for_tests(&self) -> ResolvedScene {
        (*self.resolved()).clone()
    }

    /// The scene as it is shown (a drag's preview, or the document's), for tests outside this
    /// crate.
    #[doc(hidden)]
    pub fn displayed_scene_for_tests(&self) -> Scene {
        self.displayed_scene().clone()
    }

    /// Notices that generators changed, as the editor does between events, for tests outside
    /// this crate.
    #[doc(hidden)]
    pub fn poll_generator_changes_for_tests(&mut self) {
        self.poll_generator_changes();
    }

    /// Runs the stale checks the session asked for, on this thread, for tests outside this
    /// crate.
    #[doc(hidden)]
    pub fn run_stale_checks_for_tests(&mut self) {
        for job in self.take_stale_jobs() {
            let done = job.run();
            self.stale_checked(done);
        }
    }

    /// Generates the stale components of the open scene again, as `ff.update_stale()` does,
    /// for tests outside this crate.
    #[doc(hidden)]
    pub fn update_stale_for_tests(&mut self) -> Result<(), crate::components::Refusal> {
        let scene = self.current_scene.clone();
        let asked: Vec<(SceneId, ElementId)> = self
            .stale_in_current()
            .into_iter()
            .map(|id| (scene.clone(), id))
            .collect();
        let mut ops = Vec::new();
        let mut allocator = self.id_allocator.clone();
        self.refresh_components_with(&mut ops, &mut allocator, false, &asked)?;
        self.regenerated_unchanged(&asked);
        if !ops.is_empty() {
            self.commit_transaction(ops, allocator)?;
        }
        Ok(())
    }

    /// Applies ops the way an edit would, for tests outside this crate.
    #[doc(hidden)]
    pub fn commit_for_tests(&mut self, ops: Vec<Op>) -> Result<(), OpError> {
        self.commit(ops)
    }

    pub fn save_deadline(&self) -> Option<Instant> {
        self.autosave.deadline()
    }

    /// Writes pending edits. A failure is reported and retried later.
    pub fn flush(&mut self) -> io::Result<()> {
        match self.autosave.flush(&mut self.files, &self.document) {
            Ok(0) => Ok(()),
            Ok(files) => {
                self.raise(EditorEvent::Saved {
                    at: SystemTime::now(),
                    files,
                });
                Ok(())
            }
            Err(error) => {
                let text = format!("Could not save: {error}");
                self.notice(NoticeLevel::Warning, &text, None);
                Err(error)
            }
        }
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
            | ClientMessage::Ping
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
            | ClientMessage::PresentNative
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
        ClientMessage::PlaceImage { .. } => "place_image",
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
        ClientMessage::SetSegmentDuration { .. } => "set_segment_duration",
        ClientMessage::RemoveIdleTime { .. } => "remove_idle_time",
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
    /// Takes changes made to project files outside the editor: scenes and settings are loaded,
    /// and changed code is loaded again.
    pub fn files_changed(&mut self, paths: &[std::path::PathBuf]) {
        let mut paths = paths.to_vec();
        let moved = self.refresh_code_folders(&paths);
        paths.extend(moved);
        if self.console_busy() {
            self.console.deferred_files.extend(paths);
            return;
        }
        let (code, other) = self.split_code_paths(paths);
        // Scenes and settings first: loading code makes the console busy.
        if !other.is_empty() {
            self.load_changed_files(&other);
        }
        if !code.is_empty() {
            self.code_changed(code);
        }
    }

    /// Loads changed scene and settings files as one undo step. The files already hold this
    /// content, so nothing is written back.
    fn load_changed_files(&mut self, paths: &[std::path::PathBuf]) {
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
        for (name, count, value) in &reload.replaced_constants {
            let uses = if *count == 1 {
                "use now uses"
            } else {
                "uses now use"
            };
            let value = constant_text(value);
            let text = format!("Removed constant {name}: {count} {uses} its last value {value}.");
            self.notice(NoticeLevel::Info, &text, None);
        }
        for (name, count) in &reload.removed_styles {
            let elements = if *count == 1 { "element" } else { "elements" };
            let text = format!("{count} {elements} kept the look of style \"{name}\".");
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
        match self.history.commit(
            Arc::make_mut(&mut self.document),
            reload.transaction.clone(),
        ) {
            Ok(()) => {
                // Values frozen because their style or constant went are saved; what the files
                // already hold is not written again.
                if !reload.write_back.is_empty() {
                    self.autosave.mark(&reload.write_back);
                }
                self.eval_cache.invalidate();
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

/// A constant's value as a message writes it.
fn constant_text(value: &fairyflow_core::ConstValue) -> String {
    use fairyflow_core::ConstValue;
    match value {
        ConstValue::Number(n) => n.to_f64().to_string(),
        ConstValue::Color(c) => c.to_string(),
        ConstValue::Bool(b) => b.to_string(),
        ConstValue::Str(s) => format!("\"{s}\""),
        ConstValue::Point(x, y) => format!("({x}, {y})"),
        ConstValue::Dash(lengths) => {
            let lengths: Vec<String> = lengths.iter().map(ToString::to_string).collect();
            format!("[{}]", lengths.join(", "))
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
        let segment = *scene.segments()[index].id();
        let mut rows = Vec::new();
        // The slide's own keyed variables, shown when nothing is selected.
        if self.selection.is_empty() {
            // The slide camera's keys come first (feature 036).
            for (property, track) in &scene.camera().tracks {
                rows.push(TrackRow {
                    element: fairyflow_core::key_edit::SLIDE_OWNER.to_string(),
                    label: "slide".to_string(),
                    property: property.name().to_string(),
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
            for (name, var) in scene.vars() {
                let fairyflow_core::VarValue::Keys(track) = &var.value else {
                    continue;
                };
                rows.push(TrackRow {
                    element: fairyflow_core::key_edit::SLIDE_OWNER.to_string(),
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
        segment: &fairyflow_core::SegmentId,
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
                        label: element.label().to_string(),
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
            let params: Vec<(String, &fairyflow_core::Track)> = match element.kind() {
                fairyflow_core::ElementKind::Component(component) => component
                    .params
                    .iter()
                    .filter_map(|p| match &p.value {
                        fairyflow_core::model::ParamValue::Scalar(
                            fairyflow_core::VarValue::Keys(track),
                        ) => Some((format!("params.{}", p.name), track)),
                        _ => None,
                    })
                    .collect(),
                _ => Vec::new(),
            };
            for (property, track) in params {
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
                        label: element.label().to_string(),
                        property,
                        parent: parent.map(ToString::to_string),
                        depth,
                        alive,
                        keys,
                    });
                }
            }
            for (name, var) in element.vars() {
                let fairyflow_core::VarValue::Keys(track) = &var.value else {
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
                        label: element.label().to_string(),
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
}
