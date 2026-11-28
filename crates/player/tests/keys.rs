//! What each key does, without windows (feature 014, US2; FR-017 to FR-019, R-19).

mod support;

use fairyflow_core::Stop;
use fairyflow_player::{Action, Key, Modifiers, Player};

const NONE: Modifiers = Modifiers {
    ctrl: false,
    shift: false,
};
const CTRL: Modifiers = Modifiers {
    ctrl: true,
    shift: false,
};
const SHIFT: Modifiers = Modifiers {
    ctrl: false,
    shift: true,
};

struct Run {
    player: Player,
    now: f64,
}

impl Run {
    fn new() -> Run {
        Run {
            player: support::player(),
            now: 0.0,
        }
    }

    fn press(&mut self, key: Key, modifiers: Modifiers) -> Action {
        self.player.handle_key(key, modifiers, false, self.now)
    }

    fn held(&mut self, key: Key, modifiers: Modifiers) -> Action {
        self.player.handle_key(key, modifiers, true, self.now)
    }

    fn wait(&mut self, ms: f64) -> bool {
        self.now += ms;
        self.player.tick(self.now)
    }

    /// The number of the stop shown, from 0 over the talk.
    fn stop(&self) -> usize {
        let at: Stop = self.player.frame_moment();
        assert!(!self.player.is_playing());
        self.player
            .talk
            .stops()
            .iter()
            .position(|s| *s == at)
            .unwrap_or_else(|| panic!("{at:?} is not a stop"))
    }
}

#[test]
fn the_next_keys_play_to_the_next_stop_and_the_back_keys_return() {
    for key in [Key::Right, Key::PageDown, Key::Space, Key::Enter] {
        let mut run = Run::new();
        assert_eq!(run.press(key, NONE), Action::Redraw, "{key:?}");
        assert!(run.player.is_playing());
        run.wait(5000.0);
        assert_eq!(run.stop(), 1);
    }
    for key in [Key::Left, Key::PageUp] {
        let mut run = Run::new();
        run.press(Key::Right, NONE);
        run.wait(5000.0);
        assert_eq!(run.press(key, NONE), Action::Redraw, "{key:?}");
        assert!(run.player.is_playing());
        run.wait(5000.0);
        assert_eq!(run.stop(), 0);
    }
}

#[test]
fn home_and_end_jump_to_the_talks_and_the_scenes_edges() {
    let mut run = Run::new();
    run.press(Key::End, NONE);
    assert_eq!(run.stop(), 8);
    run.press(Key::Home, NONE);
    assert_eq!(run.stop(), 0);
    run.press(Key::PageDown, SHIFT);
    assert_eq!(run.stop(), 4);
    run.press(Key::End, CTRL);
    assert_eq!(run.stop(), 6);
    run.press(Key::Home, CTRL);
    assert_eq!(run.stop(), 4);
    run.press(Key::PageDown, SHIFT);
    assert_eq!(run.stop(), 7);
    run.press(Key::PageUp, SHIFT);
    assert_eq!(run.stop(), 4);
}

#[test]
fn only_next_and_back_repeat() {
    let mut run = Run::new();
    assert_eq!(run.held(Key::PageDown, NONE), Action::Redraw);
    run.wait(5000.0);
    assert_eq!(run.held(Key::Left, NONE), Action::Redraw);
    run.wait(5000.0);
    assert_eq!(run.stop(), 0);
    for (key, modifiers) in [
        (Key::PageDown, SHIFT),
        (Key::End, NONE),
        (Key::F5, NONE),
        (Key::Escape, NONE),
        (Key::Q, NONE),
    ] {
        assert_eq!(run.held(key, modifiers), Action::Nothing, "{key:?}");
    }
    assert_eq!(run.stop(), 0);
    assert_eq!(run.player.quit_armed_until, None);
}

#[test]
fn full_screen_keys_and_escape_never_quit() {
    let mut run = Run::new();
    assert_eq!(run.press(Key::F5, NONE), Action::ToggleFullscreen);
    assert_eq!(run.press(Key::F11, NONE), Action::ToggleFullscreen);
    for _ in 0..3 {
        assert_eq!(run.press(Key::Escape, NONE), Action::LeaveFullscreen);
    }
    // Escape leaves the quit as it is.
    run.press(Key::Q, NONE);
    run.press(Key::Escape, NONE);
    assert!(run.player.quit_armed_until.is_some());
    assert_eq!(run.press(Key::Q, NONE), Action::Quit);
}

#[test]
fn quitting_takes_a_second_press_within_two_seconds() {
    for second in [NONE, CTRL] {
        let mut run = Run::new();
        assert_eq!(run.press(Key::Q, CTRL), Action::Redraw);
        assert_eq!(run.player.quit_armed_until, Some(2000.0));
        assert!(!run.wait(2000.0));
        assert_eq!(run.press(Key::Q, second), Action::Quit);
    }
    let mut run = Run::new();
    run.press(Key::Q, NONE);
    // Expiring is a change to show: the hint goes.
    assert!(run.wait(2001.0));
    assert_eq!(run.player.quit_armed_until, None);
    assert_eq!(run.press(Key::Q, NONE), Action::Redraw);
    // A late second press only arms again, even before any tick.
    run.now += 2500.0;
    assert_eq!(run.press(Key::Q, NONE), Action::Redraw);
}

#[test]
fn closing_a_window_quits_at_once() {
    assert_eq!(Run::new().player.close_requested(), Action::Quit);
}
