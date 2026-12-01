//! The local editor server.

pub mod assets;
mod autosave;
pub mod baking;
mod binding_overlay;
mod clipboard;
mod coalesce;
pub mod code_reload;
pub mod components;
pub mod console;
mod dash;
pub mod drawing;
mod echo;
mod editor;
mod eval_cache;
pub mod events;
pub mod external_editor;
pub mod files;
mod function_gate;
pub mod generator_worker;
mod gesture;
pub mod image_reload;
pub mod import;
pub mod instance;
mod key_commands;
mod key_gesture;
mod layout;
pub mod layout_actions;
pub mod layout_overlay;
pub mod logging;
pub mod math_gate;
pub mod moments;
pub mod native_player;
mod node_edit;
pub mod panel;
mod panel_gesture;
mod path_ends;
pub mod playback;
pub mod present;
pub mod present_protocol;
pub mod project_files;
pub mod properties;
pub mod protocol;
mod python;
pub mod render_worker;
mod scene_commands;
mod sent;
pub mod session;
pub mod stale;
mod swatches;
pub mod thumbnails;
pub mod ws;

use axum::Router;
use axum::routing::get;
use console::{ConsoleBackend, ConsoleJob};
use events::{EditorEvent, EventSink};
use fairyflow_project::{ProjectError, open_or_create};
use instance::Instance;
use protocol::ServerMessage;
use session::Session;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::time::{Instant, SystemTime};
use thiserror::Error;
use tokio::signal::unix::{Signal, SignalKind, signal};
use tokio::sync::{mpsc, oneshot};
use tower_http::services::ServeDir;
use ws::{ConnectionGate, Event, Outgoing, encode};

#[derive(Debug, Error)]
pub enum RunError {
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

pub struct RunOptions {
    pub project: PathBuf,
    /// The command that plays a package: its program and first arguments.
    pub player: Vec<std::ffi::OsString>,
    pub web_dist: PathBuf,
    /// Hears what the editor does, once it runs.
    pub events: Option<EventSink>,
    /// Called when a console command is still running at the stop, so the process exits
    /// without `run` returning. Says whether the last save succeeded.
    pub before_forced_exit: Option<ForcedExit>,
}

pub type ForcedExit = Box<dyn FnOnce(bool) + Send>;

fn editor_url(port: u16, secret: &str) -> String {
    format!("http://127.0.0.1:{port}/#secret={secret}")
}

/// Runs the editor until interrupted. Calls `on_ready` with the window's URL,
/// whether another process was already serving this project, and the serving
/// process's ID where known. In that case it returns immediately afterwards.
pub fn run<B: ConsoleBackend>(
    options: RunOptions,
    backend: B,
    on_ready: impl FnOnce(String, bool, Option<u32>),
) -> Result<(), RunError> {
    let root = options.project.as_path();
    if root.exists() && !root.is_dir() {
        return Err(ProjectError::NotAFolder(root.to_path_buf()).into());
    }
    std::fs::create_dir_all(root)?;
    let mut lock = match instance::acquire(root)? {
        Instance::Running { port, secret, pid } => {
            on_ready(editor_url(port, &secret), true, pid);
            return Ok(());
        }
        Instance::Acquired(lock) => lock,
    };
    let project = open_or_create(root)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async move {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = listener.local_addr()?.port();
        let secret = fairyflow_project::random::new_secret();
        lock.publish(port, &secret)?;

        let mut session = Session::new(project);
        session.set_calls(backend.calls());
        session.set_generators(backend.generators());
        if let Some(sink) = options.events {
            session.set_events(sink);
        }
        let (events, received) = mpsc::unbounded_channel();
        let gate = Arc::new(ConnectionGate {
            secret: secret.clone(),
            origin: format!("http://127.0.0.1:{port}"),
            events: events.clone(),
            next_connection: AtomicU64::new(1),
        });
        let router = Router::new()
            .route("/ws", get(ws::upgrade))
            .route(
                "/import",
                axum::routing::post(import::upload)
                    .layer(axum::extract::DefaultBodyLimit::max(import::BODY_LIMIT)),
            )
            .with_state(gate)
            .fallback_service(ServeDir::new(&options.web_dist));

        let (stop_server, stopped) = oneshot::channel::<()>();
        let server = tokio::spawn(async move {
            axum::serve(listener, router)
                .with_graceful_shutdown(async {
                    let _ = stopped.await;
                })
                .await
        });

        // Listening before announcing the URL, so a stop request is never lost.
        let signals = (
            signal(SignalKind::interrupt())?,
            signal(SignalKind::terminate())?,
        );
        on_ready(editor_url(port, &secret), false, Some(std::process::id()));
        let before_forced_exit = options.before_forced_exit;
        run_session(
            session,
            options.player,
            backend,
            events,
            received,
            signals,
            before_forced_exit,
        )
        .await;
        let _ = stop_server.send(());
        server.abort();
        drop(lock);
        Ok(())
    })
}

async fn sleep_until(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline.into()).await,
        None => std::future::pending().await,
    }
}

/// Handles events one at a time until a stop signal arrives, then saves.
async fn run_session<B: ConsoleBackend>(
    mut session: Session,
    player_command: Vec<std::ffi::OsString>,
    backend: B,
    events: mpsc::UnboundedSender<Event>,
    mut received: mpsc::UnboundedReceiver<Event>,
    (mut interrupt, mut terminate): (Signal, Signal),
    mut before_forced_exit: Option<ForcedExit>,
) {
    let render_events = events.clone();
    let renderer = render_worker::spawn(move |frame| {
        let _ = render_events.send(Event::Rendered {
            target: ws::FrameTarget::Editor,
            frame,
        });
    });
    // The present window has its own worker, so it and the editor never wait for each other.
    let present_events = events.clone();
    let present_renderer = render_worker::spawn(move |frame| {
        let _ = present_events.send(Event::Rendered {
            target: ws::FrameTarget::Present,
            frame,
        });
    });
    // One watch for project files and image files, as such watches are scarce.
    let mut image_watcher = match fairyflow_project::watcher::ImageWatcher::with_project(
        session.files().root(),
        {
            let events = events.clone();
            move |paths| {
                let _ = events.send(Event::FilesChanged(paths));
            }
        },
        {
            let events = events.clone();
            move |paths| {
                let _ = events.send(Event::ImagesChanged(paths));
            }
        },
    ) {
        Ok(watcher) => Some(watcher),
        Err(error) => {
            tracing::warn!("cannot watch the project folder: {error}");
            session.set_watch_problem(error);
            None
        }
    };
    let loaded_events = events.clone();
    let reloader = image_reload::spawn(move |loaded| {
        let _ = loaded_events.send(Event::ImagesLoaded(loaded));
    });
    let mut watched_generation = None;
    let mut code_generation = None;
    {
        let events = events.clone();
        session.launcher_mut().set_wake(move || {
            let _ = events.send(Event::EditorExited);
        });
    }

    let thumbnail_events = events.clone();
    let thumbnails = thumbnails::spawn(move |message| {
        let _ = thumbnail_events.send(Event::Thumbnail(Box::new(message)));
    });

    // Component previews while a value is dragged run here, so the drag keeps moving.
    let generated_events = events.clone();
    let generator_worker = generator_worker::GeneratorWorker::spawn(move |done| {
        let _ = generated_events.send(Event::Generated(Box::new(done)));
    });

    {
        let events = events.clone();
        session.set_formula_listener(move || {
            let _ = events.send(Event::FormulasReady);
        });
    }

    let players = native_player::Players::default();
    let mut player_launches = 0;

    let interrupter = backend.interrupter();
    let console_events = events.clone();
    let (console, console_done) = spawn_console(backend, move |reply| {
        let _ = console_events.send(Event::Console(reply));
    });

    let mut client: Option<(u64, mpsc::UnboundedSender<Outgoing>)> = None;
    // An event taken from the queue while collapsing pointer moves, handled next (FR-007).
    let mut pending: Option<Event> = None;
    let mut present: Option<(u64, mpsc::UnboundedSender<Outgoing>)> = None;
    // The kind of window behind every open connection, including ones another has replaced.
    let mut windows: HashMap<u64, events::Window> = HashMap::new();

    loop {
        tokio::select! {
            _ = interrupt.recv() => break,
            _ = terminate.recv() => break,
            _ = sleep_until(session.save_deadline()) => {
                if let Err(error) = session.flush() {
                    tracing::warn!("save failed: {error}");
                }
            }
            _ = sleep_until(session.console_deadline()) => {
                session.console_tick(Instant::now());
            }
            _ = sleep_until(session.timeline_deadline()) => {
                session.timeline_tick(Instant::now());
            }
            _ = sleep_until(session.present_deadline()) => {
                session.present_tick(Instant::now());
            }
            event = async { match pending.take() { Some(e) => Some(e), None => received.recv().await } } => {
                let Some(event) = event else { break };
                match event {
                    Event::Connected { connection, role: ws::Role::Editor, sender } => {
                        connected(&session, &mut windows, connection, events::Window::Editor);
                        if let Some((_, previous)) = client.take() {
                            let _ = previous.send(encode(&ServerMessage::SessionReplaced));
                        }
                        client = Some((connection, sender));
                        session.client_connected();
                    }
                    Event::Connected { connection, role: ws::Role::Present, sender } => {
                        connected(&session, &mut windows, connection, events::Window::Present);
                        if let Some((_, previous)) = present.take() {
                            let _ = previous.send(ws::encode_present(
                                &present_protocol::PresentServerMessage::SessionReplaced,
                            ));
                        }
                        present = Some((connection, sender));
                        session.present_connected();
                    }
                    Event::Disconnected { connection } => {
                        if let Some(window) = windows.remove(&connection) {
                            let at = SystemTime::now();
                            session.raise(EditorEvent::Disconnected { at, window });
                        }
                        if client.as_ref().is_some_and(|(id, _)| *id == connection) {
                            client = None;
                        }
                        if present.as_ref().is_some_and(|(id, _)| *id == connection) {
                            present = None;
                            session.present_disconnected();
                        }
                    }
                    Event::Present { connection, message } => {
                        if present.as_ref().is_some_and(|(id, _)| *id == connection) {
                            session.handle_present(message);
                        }
                    }
                    Event::Client { connection, message } => {
                        if client.as_ref().is_some_and(|(id, _)| *id == connection) {
                            let message = if matches!(message, crate::protocol::ClientMessage::PointerMove { .. }) {
                                let (latest, next) = coalesce::latest_move(
                                    message,
                                    || match received.try_recv() {
                                        Ok(Event::Client { connection: c, message })
                                            if c == connection
                                                && matches!(message, crate::protocol::ClientMessage::PointerMove { .. }) =>
                                        {
                                            Some(message)
                                        }
                                        Ok(other) => {
                                            pending = Some(other);
                                            None
                                        }
                                        Err(_) => None,
                                    },
                                    |_| true,
                                );
                                debug_assert!(next.is_none());
                                latest
                            } else {
                                message
                            };
                            session.handle(message);
                        }
                    }
                    Event::Rendered { target: ws::FrameTarget::Editor, frame } => {
                        if let Some((_, sender)) = &client {
                            let _ = sender.send(Outgoing::Frame(frame));
                        }
                    }
                    Event::Rendered { target: ws::FrameTarget::Present, frame } => {
                        if let Some((_, sender)) = &present {
                            let _ = sender.send(Outgoing::Frame(frame));
                        }
                    }
                    Event::FilesChanged(paths) => session.files_changed(&paths),
                    Event::ImagesChanged(paths) => {
                        session.image_files_changed();
                        let _ = reloader.send(image_reload::Request {
                            paths,
                            context: session.render_context(),
                        });
                    }
                    Event::ImagesLoaded(loaded) => session.images_loaded(loaded),
                    Event::FormulasReady => session.formulas_ready(),
                    Event::EditorExited => session.poll_editor_exits(),
                    Event::Console(reply) => session.console_reply(reply),
                    Event::Generated(done) => session.generated(*done),
                    Event::Baked(done) => session.bake_finished(*done),
                    Event::Player(report) => session.player_report(report),
                    Event::StaleChecked(done) => session.stale_checked(*done),
                    Event::Thumbnail(message) => {
                        if let Some((_, sender)) = &client {
                            let _ = sender.send(encode(&message));
                        }
                    }
                    Event::Import { name, bytes, reply } => {
                        session.import_file(name, bytes, move |result| {
                            let _ = reply.send(result);
                        });
                    }
                }
            }
        }
        session.apply_pending_images();
        session.poll_function_changes();
        session.poll_generator_changes();
        // Whatever ended with this event, a load of the project's code may have waited for it.
        session.try_start_code_reload();
        if let Some(watcher) = &mut image_watcher
            && watched_generation != Some(session.watched_generation())
        {
            watched_generation = Some(session.watched_generation());
            watcher.set_files(&session.watched_paths());
        }
        if let Some(watcher) = &mut image_watcher
            && code_generation != Some(session.code_folders_generation())
        {
            code_generation = Some(session.code_folders_generation());
            if watcher.set_code_folders(session.code_folders()) {
                session.code_folders_watched();
            }
        }
        for job in session.take_thumbnail_jobs(Instant::now()) {
            let _ = thumbnails.send(job);
        }
        for job in session.take_generator_jobs() {
            generator_worker.submit(job);
        }
        for job in session.take_bake_jobs() {
            let events = events.clone();
            std::thread::spawn(move || {
                let _ = events.send(Event::Baked(Box::new(job.run())));
            });
        }
        if let Some(job) = session.take_player_job() {
            player_launches += 1;
            let (events, players, command) =
                (events.clone(), players.clone(), player_command.clone());
            let number = player_launches;
            std::thread::spawn(move || {
                players.play(job, &command, number, |report| {
                    let _ = events.send(Event::Player(report));
                });
            });
        }
        for job in session.take_stale_jobs() {
            let events = events.clone();
            std::thread::spawn(move || {
                let _ = events.send(Event::StaleChecked(Box::new(job.run())));
            });
        }
        for job in session.take_background_jobs() {
            let events = events.clone();
            std::thread::spawn(move || {
                if let Some(message) = job() {
                    let _ = events.send(Event::Thumbnail(Box::new(message)));
                }
            });
        }
        for job in session.take_console_jobs() {
            console.send(job).expect("the console thread is running");
        }
        if session.take_console_interrupt() {
            interrupter.interrupt();
        }
        let outbound = session.take_outbound();
        if let Some((_, sender)) = &client {
            for message in &outbound {
                let _ = sender.send(encode(message));
            }
            if let Some(job) = session.next_render() {
                for message in session.take_outbound() {
                    let _ = sender.send(encode(&message));
                }
                renderer.send(job).expect("the render worker is running");
            }
        }
        if let Some((_, sender)) = &present {
            let job = session.next_present_render();
            for message in session.take_present_outbound() {
                let _ = sender.send(ws::encode_present(&message));
            }
            if let Some(job) = job {
                present_renderer
                    .send(job)
                    .expect("the present render worker is running");
            }
        }
    }
    players.release();
    let saved = match session.flush() {
        Ok(()) => true,
        Err(error) => {
            eprintln!("could not save: {error}");
            false
        }
    };
    let mut force_exit = move || -> ! {
        if let Some(hook) = before_forced_exit.take() {
            hook(saved);
        }
        std::process::exit(0)
    };
    if session.console_stuck() {
        // Returning to Python would wait for the command that is still running.
        force_exit();
    }
    // The generator worker runs Python too: it finishes its generation before Python goes.
    drop(generator_worker);
    // The console thread runs Python. Returning while it is still inside (for example, still
    // starting when a stop signal arrives at once) would let Python shut down under it, which
    // aborts the process, so it is given a moment to finish first.
    drop(console);
    if console_done
        .recv_timeout(std::time::Duration::from_secs(5))
        .is_err()
    {
        force_exit();
    }
}

/// Records a new connection and reports it.
fn connected(
    session: &Session,
    windows: &mut HashMap<u64, events::Window>,
    connection: u64,
    window: events::Window,
) {
    windows.insert(connection, window);
    let at = SystemTime::now();
    session.raise(EditorEvent::Connected { at, window });
}

/// Starts the console thread. The receiver hears when the thread has finished, after the
/// sender is dropped.
fn spawn_console<B: ConsoleBackend>(
    mut backend: B,
    deliver: impl Fn(console::ConsoleReply) + Send + 'static,
) -> (
    std::sync::mpsc::Sender<ConsoleJob>,
    std::sync::mpsc::Receiver<()>,
) {
    let (sender, receiver) = std::sync::mpsc::channel::<ConsoleJob>();
    let (done, finished) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        backend.start();
        while let Ok(job) = receiver.recv() {
            deliver(backend.handle(job));
        }
        drop(backend);
        let _ = done.send(());
    });
    (sender, finished)
}
