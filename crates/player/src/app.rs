//! The windows: winit for windows and keys, softbuffer to put pixels in them. All of the
//! player's state is in [`Player`]; both windows draw from it (feature 014, R-14 to R-16).

use crate::PlayerError;
use crate::paint::Painter;
use crate::player::{Action, Key, Modifiers, Player};
use crate::presenter::{Role, draw_list};
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, OwnedDisplayHandle};
use winit::keyboard::{Key as Logical, ModifiersState, NamedKey};
use winit::window::{Fullscreen, Window, WindowId};

/// The fastest the player draws: 60 frames a second.
const MAX_REFRESH_MHZ: u32 = 60_000;
/// Resizing is over when no new size has come for this long.
const RESIZE_SETTLES: Duration = Duration::from_millis(200);

type Surface = softbuffer::Surface<OwnedDisplayHandle, Rc<Window>>;

struct PlayerWindow {
    role: Role,
    window: Rc<Window>,
    surface: Surface,
}

pub(crate) struct App {
    player: Player,
    painter: Painter,
    roles: &'static [Role],
    /// What the window titles start with.
    name: String,
    windows: Vec<PlayerWindow>,
    modifiers: ModifiersState,
    /// The clock the animations run on: it starts here and only goes forward.
    started: Instant,
    /// When the next frame of an animation is due.
    next_frame: Option<Instant>,
    resized: Option<Instant>,
    pub failure: Option<PlayerError>,
}

fn failed(error: impl std::fmt::Display) -> PlayerError {
    PlayerError::Render(error.to_string())
}

fn key_of(logical: &Logical) -> Option<Key> {
    Some(match logical {
        Logical::Named(named) => match named {
            NamedKey::ArrowRight => Key::Right,
            NamedKey::ArrowLeft => Key::Left,
            NamedKey::PageDown => Key::PageDown,
            NamedKey::PageUp => Key::PageUp,
            NamedKey::Space => Key::Space,
            NamedKey::Enter => Key::Enter,
            NamedKey::Home => Key::Home,
            NamedKey::End => Key::End,
            NamedKey::F5 => Key::F5,
            NamedKey::F11 => Key::F11,
            NamedKey::Escape => Key::Escape,
            _ => return None,
        },
        Logical::Character(text) if text.eq_ignore_ascii_case("q") => Key::Q,
        Logical::Character(text) if text == " " => Key::Space,
        _ => return None,
    })
}

impl App {
    pub fn new(player: Player, roles: &'static [Role], name: String) -> App {
        App {
            player,
            painter: Painter::new(),
            roles,
            name,
            windows: Vec::new(),
            modifiers: ModifiersState::empty(),
            started: Instant::now(),
            next_frame: None,
            resized: None,
            failure: None,
        }
    }

    fn now_ms(&self) -> f64 {
        self.started.elapsed().as_secs_f64() * 1000.0
    }

    fn open(
        &self,
        event_loop: &ActiveEventLoop,
        context: &softbuffer::Context<OwnedDisplayHandle>,
        role: Role,
        index: usize,
    ) -> Result<PlayerWindow, PlayerError> {
        // Half of the first monitor, not full screen. Wayland places the windows itself.
        let size = event_loop
            .available_monitors()
            .next()
            .map(|monitor| monitor.size())
            .filter(|size| size.width > 0 && size.height > 0)
            .map_or(PhysicalSize::new(960, 540), |size| {
                PhysicalSize::new(size.width / 2, size.height / 2)
            });
        let title = match role {
            Role::Single => format!("{} \u{2014} FairyFlow", self.name),
            Role::Projector => format!("{} \u{2014} FairyFlow projector", self.name),
            Role::Presenter => format!("{} \u{2014} FairyFlow presenter", self.name),
        };
        let offset = 60 + 80 * index as i32;
        let attributes = Window::default_attributes()
            .with_title(title)
            .with_inner_size(size)
            .with_position(PhysicalPosition::new(offset, offset));
        let window = Rc::new(event_loop.create_window(attributes).map_err(failed)?);
        let surface = Surface::new(context, window.clone()).map_err(failed)?;
        Ok(PlayerWindow {
            role,
            window,
            surface,
        })
    }

    fn draw(&mut self, index: usize) -> Result<(), PlayerError> {
        let window = &mut self.windows[index];
        let size = window.window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return Ok(());
        };
        let items = draw_list(
            window.role,
            &self.player,
            (size.width, size.height),
            window.window.scale_factor(),
        );
        self.painter.resizing = self.resized.is_some();
        let frame = self.painter.paint(
            &self.player.talk,
            &items,
            (size.width, size.height),
            self.player.frame_moment(),
            self.player.is_playing(),
        );
        window.surface.resize(width, height).map_err(failed)?;
        let mut buffer = window.surface.buffer_mut().map_err(failed)?;
        // The frame is opaque, so its premultiplied colors are the colors.
        for (target, source) in buffer.iter_mut().zip(frame.data().as_chunks::<4>().0) {
            let [r, g, b, _] = *source;
            *target = u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b);
        }
        window.window.pre_present_notify();
        buffer.present().map_err(failed)
    }

    fn redraw_all(&self) {
        for window in &self.windows {
            window.window.request_redraw();
        }
    }

    /// The time between frames on the monitor of the first window, at most 60 a second.
    fn frame_interval(&self) -> Duration {
        let refresh = self
            .windows
            .first()
            .and_then(|w| w.window.current_monitor())
            .and_then(|monitor| monitor.refresh_rate_millihertz())
            .map_or(MAX_REFRESH_MHZ, |mhz| mhz.clamp(1000, MAX_REFRESH_MHZ));
        Duration::from_secs_f64(1000.0 / f64::from(refresh))
    }

    fn act(&mut self, event_loop: &ActiveEventLoop, index: usize, action: Action) {
        let window = &self.windows[index].window;
        match action {
            Action::Nothing => {}
            Action::Redraw => {
                // An animation just started draws its first frame now.
                self.next_frame = None;
                self.redraw_all();
            }
            Action::ToggleFullscreen => {
                let full = window.fullscreen().is_none();
                window.set_fullscreen(full.then_some(Fullscreen::Borderless(None)));
            }
            Action::LeaveFullscreen => window.set_fullscreen(None),
            Action::Quit => event_loop.exit(),
        }
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: PlayerError) {
        self.failure = Some(error);
        event_loop.exit();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if !self.windows.is_empty() {
            return;
        }
        let opened = (|| {
            let context =
                softbuffer::Context::new(event_loop.owned_display_handle()).map_err(failed)?;
            self.roles
                .iter()
                .enumerate()
                .map(|(index, role)| self.open(event_loop, &context, *role, index))
                .collect::<Result<Vec<_>, _>>()
        })();
        match opened {
            Ok(windows) => {
                self.windows = windows;
                self.redraw_all();
            }
            Err(error) => self.fail(event_loop, error),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(index) = self.windows.iter().position(|w| w.window.id() == id) else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => {
                let action = self.player.close_requested();
                self.act(event_loop, index, action);
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state == ElementState::Pressed => {
                let Some(key) = key_of(&event.logical_key) else {
                    return;
                };
                let modifiers = Modifiers {
                    ctrl: self.modifiers.control_key(),
                    shift: self.modifiers.shift_key(),
                };
                let now = self.now_ms();
                // The animation is where the clock says before the key acts on it.
                self.player.tick(now);
                let action = self.player.handle_key(key, modifiers, event.repeat, now);
                self.act(event_loop, index, action);
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.resized = Some(Instant::now());
                self.windows[index].window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                if let Err(error) = self.draw(index) {
                    self.fail(event_loop, error);
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let mut wake: Option<Instant> = None;
        let mut sooner = |at: Instant| wake = Some(wake.map_or(at, |w| w.min(at)));
        if self
            .resized
            .is_some_and(|at| now.duration_since(at) >= RESIZE_SETTLES)
        {
            self.resized = None;
            self.redraw_all();
        } else if let Some(at) = self.resized {
            sooner(at + RESIZE_SETTLES);
        }
        if self.player.is_playing() {
            let due = self.next_frame.unwrap_or(now);
            if now >= due {
                // The clock runs on whether or not frames keep up: a late frame is skipped,
                // and the animation takes as long as it should.
                self.player.tick(self.now_ms());
                self.redraw_all();
                let next = (due + self.frame_interval()).max(now);
                self.next_frame = self.player.is_playing().then_some(next);
            }
            if let Some(next) = self.next_frame {
                sooner(next);
            }
        } else {
            self.next_frame = None;
        }
        if let Some(until) = self.player.quit_armed_until {
            if self.player.tick(self.now_ms()) {
                self.redraw_all();
            }
            if self.player.quit_armed_until.is_some() {
                // A millisecond past the deadline, when it has expired.
                let left = (until - self.now_ms()).max(0.0) + 1.0;
                sooner(Instant::now() + Duration::from_secs_f64(left / 1000.0));
            }
        }
        event_loop.set_control_flow(wake.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}
