//! The player's frames are the editor's, at the window's own size (feature 014, US2; FR-014,
//! FR-015, SC-006).

mod support;

use fairyflow_core::{Stop, evaluate_with};
use fairyflow_player::paint::Painter;
use fairyflow_player::presenter::draw_list;
use fairyflow_player::{LoadedTalk, Player, Role};
use fairyflow_raster::RenderContext;
use support::talk_package;
use tiny_skia::Pixmap;

/// What a single window of `size` shows at `at`.
fn shown(player: &mut Player, painter: &mut Painter, at: Stop, size: (u32, u32)) -> Pixmap {
    player.position.scene = at.scene;
    let scene = player.talk.scenes()[at.scene].clone();
    player.position.timeline.seek(&scene, at.segment, at.ms);
    let items = draw_list(Role::Single, player, size, 1.0);
    painter.paint(&player.talk, &items, size, at, false)
}

#[test]
fn every_stop_in_a_full_hd_window_is_the_editors_frame() {
    let (project, bytes) = talk_package();
    let document = project.document();
    let (editor, _) = RenderContext::for_project(&project.root, &document.settings().fonts, true);
    let talk = LoadedTalk::from_bytes(&bytes).unwrap();
    let stops = talk.stops().to_vec();
    let mut player = Player::new(talk, 0);
    let mut painter = Painter::new();
    for (number, at) in stops.into_iter().enumerate() {
        let scene = &document.scenes()[at.scene];
        let resolved = evaluate_with(
            scene,
            document.settings(),
            at.segment,
            at.ms,
            &editor,
            &fairyflow_core::NoCalls,
            &document.place_for(scene),
            false,
        );
        let wanted = fairyflow_raster::render(&editor, &resolved, document.settings(), 1920, None);
        let actual = shown(&mut player, &mut painter, at, (1920, 1080));
        assert!(actual.data() == wanted.data(), "stop {}", number + 1);
        // The same images the package is compared with.
        if scene.name() != "code" {
            let golden = support::fixtures::fixtures()
                .join(format!("golden/export_talk_stop{}.png", number + 1));
            let golden = Pixmap::load_png(golden).unwrap();
            assert!(
                actual.data() == golden.data(),
                "golden of stop {}",
                number + 1
            );
        }
    }
}

#[test]
fn a_smaller_window_is_drawn_at_its_own_size_on_black() {
    let (_project, bytes) = talk_package();
    let talk = LoadedTalk::from_bytes(&bytes).unwrap();
    let at = talk.stops()[8];
    let wanted = talk.still(at, 1280, 720);
    // Taller than 16:9: bars above and below.
    let mut player = Player::new(LoadedTalk::from_bytes(&bytes).unwrap(), 2);
    let mut painter = Painter::new();
    let frame = shown(&mut player, &mut painter, at, (1280, 900));
    assert_eq!((frame.width(), frame.height()), (1280, 900));
    let row = 1280 * 4;
    let top = (900 - 720) / 2;
    assert!(frame.data()[top * row..(top + 720) * row] == *wanted.data());
    for y in [0, top - 1, top + 720, 899] {
        let p = frame.pixel(640, y as u32).unwrap();
        assert_eq!((p.red(), p.green(), p.blue()), (0, 0, 0), "row {y}");
    }
    // Rendered at this size, not a Full HD frame made smaller.
    let full = talk.still(at, 1920, 1080);
    let mut scaled = Pixmap::new(1280, 720).unwrap();
    scaled.draw_pixmap(
        0,
        0,
        full.as_ref(),
        &tiny_skia::PixmapPaint {
            quality: tiny_skia::FilterQuality::Bilinear,
            ..Default::default()
        },
        tiny_skia::Transform::from_scale(2.0 / 3.0, 2.0 / 3.0),
        None,
    );
    assert!(scaled.data() != wanted.data());
}

#[test]
fn the_quit_hint_is_drawn_over_the_single_windows_slide() {
    let (_project, bytes) = talk_package();
    let mut player = Player::new(LoadedTalk::from_bytes(&bytes).unwrap(), 0);
    let mut painter = Painter::new();
    let at = player.talk.stops()[0];
    let plain = shown(&mut player, &mut painter, at, (960, 540));
    player.quit_armed_until = Some(2000.0);
    let armed = shown(&mut player, &mut painter, at, (960, 540));
    let changed: Vec<usize> = (0..540)
        .filter(|y| {
            plain.data()[y * 3840..(y + 1) * 3840] != armed.data()[y * 3840..(y + 1) * 3840]
        })
        .collect();
    // Only near the bottom.
    assert!(!changed.is_empty());
    assert!(changed[0] > 440, "{changed:?}");
    if let Some(folder) = std::env::var_os("FAIRYFLOW_SHOW") {
        armed
            .save_png(std::path::Path::new(&folder).join("single_hint.png"))
            .unwrap();
    }
}
