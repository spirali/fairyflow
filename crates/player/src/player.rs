//! The player without its windows: where in the talk it is, and what each key does
//! (feature 014, contracts/player-cli.md and R-19).

use crate::talk::LoadedTalk;
use fairyflow_core::{Stop, TalkPosition};

/// How long the first press of Q waits for the second.
pub const QUIT_WITHIN_MS: f64 = 2000.0;
pub const QUIT_HINT: &str = "Press Q again to quit";

/// The keys the player knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Right,
    Left,
    PageDown,
    PageUp,
    Space,
    Enter,
    Home,
    End,
    F5,
    F11,
    Escape,
    Q,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
}

/// What a key asks the windows to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Nothing,
    /// What is shown has changed.
    Redraw,
    /// Full screen on or off for the window the key was pressed in.
    ToggleFullscreen,
    /// The window the key was pressed in leaves full screen.
    LeaveFullscreen,
    Quit,
}

pub struct Player {
    pub talk: LoadedTalk,
    pub position: TalkPosition,
    pub quit_armed_until: Option<f64>,
}

impl Player {
    /// A player at the start of the scene at `scene`, counted from 0.
    pub fn new(talk: LoadedTalk, scene: usize) -> Player {
        let position = TalkPosition::at(talk.scenes(), scene);
        Player {
            talk,
            position,
            quit_armed_until: None,
        }
    }

    /// Moves to the stop before the current scene's segment at `segment`, counted from 0, so
    /// Next plays it.
    pub fn start_at_segment(&mut self, segment: usize) {
        let scene = &self.talk.scenes()[self.position.scene];
        self.position.timeline.seek_stop_before(scene, segment);
    }

    /// Handles a key pressed at `now_ms`. `repeat` marks the events of a key held down.
    pub fn handle_key(
        &mut self,
        key: Key,
        modifiers: Modifiers,
        repeat: bool,
        now_ms: f64,
    ) -> Action {
        let scenes = self.talk.scenes();
        let position = &mut self.position;
        // Only Next and Back repeat, so that a held key cannot quit or jump across the talk.
        let next_or_back = matches!(key, Key::Right | Key::Left | Key::Space | Key::Enter)
            || (matches!(key, Key::PageDown | Key::PageUp) && !modifiers.shift);
        if repeat && !next_or_back {
            return Action::Nothing;
        }
        match key {
            Key::PageDown if modifiers.shift => position.next_scene(scenes),
            Key::PageUp if modifiers.shift => position.previous_scene(scenes),
            Key::Right | Key::PageDown | Key::Space | Key::Enter => {
                position.next(scenes, now_ms);
            }
            Key::Left | Key::PageUp => {
                position.back(scenes, now_ms);
            }
            Key::Home if modifiers.ctrl => position.home_scene(scenes),
            Key::End if modifiers.ctrl => position.end_scene(scenes),
            Key::Home => position.home_talk(scenes),
            Key::End => position.end_talk(scenes),
            Key::F5 | Key::F11 => return Action::ToggleFullscreen,
            // Escape never quits.
            Key::Escape => return Action::LeaveFullscreen,
            Key::Q => {
                if self.quit_armed_until.is_some_and(|until| now_ms <= until) {
                    return Action::Quit;
                }
                self.quit_armed_until = Some(now_ms + QUIT_WITHIN_MS);
            }
        }
        Action::Redraw
    }

    /// Closing a window from its title bar quits at once.
    pub fn close_requested(&self) -> Action {
        Action::Quit
    }

    /// Advances the animation and lets an armed quit expire. Returns whether what is shown has
    /// changed.
    pub fn tick(&mut self, now_ms: f64) -> bool {
        let expired = self.quit_armed_until.is_some_and(|until| now_ms > until);
        if expired {
            self.quit_armed_until = None;
        }
        let moved = self.position.tick(self.talk.scenes(), now_ms) != fairyflow_core::Tick::Idle;
        expired || moved
    }

    pub fn is_playing(&self) -> bool {
        self.position.timeline.is_playing()
    }

    /// The moment to show.
    pub fn frame_moment(&self) -> Stop {
        Stop {
            scene: self.position.scene,
            segment: self.position.timeline.index(),
            ms: self.position.timeline.ms(),
        }
    }
}
