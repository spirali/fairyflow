//! Twin view without windows: one position, the presenter's layout and what it shows
//! (feature 014, US3; FR-022 to FR-027).

mod support;

use fairyflow_player::paint::Painter;
use fairyflow_player::presenter::{
    GROUND, Item, Rect, WARNING, draw_list, fitted, layout, preview_stop, shown_stop,
};
use fairyflow_player::{Action, Key, LoadedTalk, Modifiers, Player, Role};
use support::{extras_package, player};

const NONE: Modifiers = Modifiers {
    ctrl: false,
    shift: false,
};
const HD: (u32, u32) = (1920, 1080);

fn items(role: Role, player: &Player) -> Vec<Item> {
    draw_list(role, player, HD, 1.0)
}

fn texts(items: &[Item]) -> Vec<String> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Text { text, .. } | Item::Pill { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn preview(items: &[Item]) -> Option<fairyflow_core::Stop> {
    items.iter().find_map(|item| match item {
        Item::Next { at, .. } => Some(*at),
        _ => None,
    })
}

fn press(player: &mut Player, key: Key, now: f64) -> Action {
    player.handle_key(key, NONE, false, now)
}

fn advance(player: &mut Player, now: &mut f64) {
    press(player, Key::PageDown, *now);
    *now += 5000.0;
    player.tick(*now);
}

#[test]
fn both_windows_show_the_one_position() {
    let mut player = player();
    // A key from either window goes to the same player, which both windows draw from.
    press(&mut player, Key::End, 0.0);
    for role in [Role::Projector, Role::Presenter] {
        assert!(
            items(role, &player)
                .iter()
                .any(|i| matches!(i, Item::Current { .. }))
        );
    }
    assert_eq!(player.frame_moment(), player.talk.stops()[8]);
    assert_eq!(
        items(Role::Projector, &player),
        [Item::Current {
            area: Rect {
                x: 0,
                y: 0,
                w: 1920,
                h: 1080
            },
            background: [0, 0, 0, 255],
        }]
    );
    assert!(texts(&items(Role::Presenter, &player)).contains(&"stop 2 of 2".to_string()));
}

#[test]
fn the_presenter_is_split_70_to_30_above_a_status_bar() {
    let found = layout(HD, 1.0);
    // 1040 pixels above the 40 pixel status bar; 16.8 pixels of padding, rounded.
    assert_eq!(
        found.status,
        Rect {
            x: 0,
            y: 1040,
            w: 1920,
            h: 40
        }
    );
    assert_eq!(
        found.current,
        Rect {
            x: 17,
            y: 17,
            w: 1344 - 34,
            h: 1040 - 34
        }
    );
    assert_eq!(
        found.next,
        Some(Rect {
            x: 1344 + 17,
            y: 17,
            w: 576 - 34,
            h: 1040 - 34
        })
    );
    // The bar and the padding follow the scale factor.
    assert_eq!(layout((3840, 2160), 2.0).status.h, 80);
}

#[test]
fn a_narrow_presenter_stacks_and_then_hides_the_next_stop() {
    let stacked = layout((800, 640), 1.0);
    let next = stacked.next.unwrap();
    // 65% and 35% of the 600 pixels above the bar.
    assert_eq!(stacked.current.h, 390 - 34);
    assert_eq!(next.y, 390 + 17);
    assert_eq!(next.h, 210 - 34);
    assert_eq!((stacked.current.w, next.w), (766, 766));
    // The logical width decides.
    assert_eq!(layout((1600, 640 * 2), 2.0).next.unwrap().x, 34);
    let tiny = layout((480, 640), 1.0);
    assert_eq!(tiny.next, None);
    assert_eq!(tiny.current.h, 600 - 34);
    assert_eq!(tiny.status.h, 40);
}

#[test]
fn a_slide_is_fitted_with_its_proportions() {
    let area = Rect {
        x: 10,
        y: 20,
        w: 1000,
        h: 1000,
    };
    assert_eq!(
        fitted(area, HD),
        Rect {
            x: 10,
            y: 20 + (1000 - 563) / 2,
            w: 1000,
            h: 563
        }
    );
}

#[test]
fn the_status_names_the_scene_and_counts_stops() {
    let mut player = player();
    let mut now = 0.0;
    for _ in 0..4 {
        advance(&mut player, &mut now);
    }
    let found = texts(&items(Role::Presenter, &player));
    assert!(
        found.contains(&"Scene 2 of 3 \u{b7} code".to_string()),
        "{found:?}"
    );
    assert!(found.contains(&"stop 1 of 3".to_string()), "{found:?}");
    assert!(found.iter().all(|t| !t.contains("step")), "{found:?}");
}

#[test]
fn while_a_segment_plays_the_status_shows_where_it_is_going() {
    let mut player = player();
    press(&mut player, Key::PageDown, 0.0);
    player.tick(100.0);
    assert_eq!(shown_stop(&player), (2, 4));
    assert_eq!(preview_stop(&player), Some(player.talk.stops()[2]));
    player.tick(5000.0);
    assert_eq!(shown_stop(&player), (2, 4));
    press(&mut player, Key::PageUp, 6000.0);
    player.tick(6100.0);
    assert_eq!(shown_stop(&player), (1, 4));
}

#[test]
fn the_next_preview_follows_and_names_the_next_scene() {
    let mut player = player();
    let stops = player.talk.stops().to_vec();
    let mut now = 0.0;
    for number in 0..stops.len() {
        let shown = items(Role::Presenter, &player);
        let found = texts(&shown);
        assert_eq!(preview(&shown), stops.get(number + 1).copied(), "{number}");
        match stops.get(number + 1) {
            Some(next) if next.scene == stops[number].scene => {
                assert!(found.contains(&"NEXT".to_string()), "{found:?}");
            }
            Some(next) => {
                let name = player.talk.scenes()[next.scene].name();
                let label = format!("NEXT \u{b7} {name}");
                assert!(found.contains(&label), "{found:?}");
            }
            None => {
                assert!(found.contains(&"End of talk".to_string()), "{found:?}");
                assert!(found.iter().all(|t| !t.starts_with("NEXT")), "{found:?}");
            }
        }
        advance(&mut player, &mut now);
    }
}

#[test]
fn the_preview_shows_baked_values() {
    let (_project, bytes) = extras_package();
    let mut player = Player::new(LoadedTalk::from_bytes(&bytes).unwrap(), 0);
    let next = preview(&items(Role::Presenter, &player)).unwrap();
    let resolved = player.talk.evaluate(next.scene, next.segment, next.ms);
    let dot = resolved
        .get(&fairyflow_core::ElementId::new("ellipse", 1))
        .unwrap();
    // The group is at y = 500, and the baked wave at phase 6.283 times 3 is below zero.
    let y = dot.transform.apply_bounds(dot.local_bounds).y - 500.0;
    let wanted = support::fixtures::wave(support::fixtures::PHASE_END, 3.0);
    assert!((y - wanted).abs() < 0.01, "{y} against {wanted}");

    // The preview painted for the window is that still.
    let shown = items(Role::Presenter, &player);
    let area = shown
        .iter()
        .find_map(|item| match item {
            Item::Next { area, .. } => Some(*area),
            _ => None,
        })
        .unwrap();
    let frame = Painter::new().paint(&player.talk, &shown, HD, player.frame_moment(), false);
    let still = player.talk.still(next, area.w, area.h);
    for y in 0..area.h {
        for x in 0..area.w {
            assert_eq!(
                frame.pixel(area.x + x, area.y + y),
                still.pixel(x, y),
                "{x},{y}"
            );
        }
    }
    // The presenter's own ground, not black, is around the slides.
    let ground = frame.pixel(2, 2).unwrap();
    assert_eq!(
        [ground.red(), ground.green(), ground.blue()],
        [GROUND[0], GROUND[1], GROUND[2]]
    );
    player.quit_armed_until = None;
}

#[test]
fn the_quit_hint_is_for_the_presenter_only() {
    let mut player = player();
    press(&mut player, Key::Q, 0.0);
    let hint = "Press Q again to quit".to_string();
    assert!(items(Role::Presenter, &player).iter().any(|item| matches!(
        item,
        Item::Text { text, color, .. } if *text == hint && *color == WARNING
    )));
    assert!(texts(&items(Role::Projector, &player)).is_empty());
    assert_eq!(
        texts(&items(Role::Single, &player)),
        std::slice::from_ref(&hint)
    );
    player.tick(2001.0);
    assert!(!texts(&items(Role::Presenter, &player)).contains(&hint));
}

#[test]
fn the_presenter_window_can_be_drawn_for_review() {
    let mut player = player();
    let mut now = 0.0;
    for _ in 0..3 {
        advance(&mut player, &mut now);
    }
    press(&mut player, Key::Q, now);
    let mut painter = Painter::new();
    for (name, size) in [("presenter", HD), ("presenter_narrow", (800, 640))] {
        let list = draw_list(Role::Presenter, &player, size, 1.0);
        let frame = painter.paint(&player.talk, &list, size, player.frame_moment(), false);
        assert_eq!((frame.width(), frame.height()), size);
        if let Some(folder) = std::env::var_os("FAIRYFLOW_SHOW") {
            frame
                .save_png(std::path::Path::new(&folder).join(format!("{name}.png")))
                .unwrap();
        }
    }
}
