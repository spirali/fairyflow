//! Whether the native player keeps up with 60 frames a second (feature 014, R-15; FR-020,
//! SC-004): the feature 005 playback slide, exported to a package and played at 1920x1080
//! through the player's own drawing, without windows.

use crate::{percentile, playback};
use anyhow::Result;
use fairyflow_core::{Document, NoCalls, SegmentId, Settings};
use fairyflow_export::{Request, export_package};
use fairyflow_player::paint::Painter;
use fairyflow_player::presenter::draw_list;
use fairyflow_player::{Key, LoadedTalk, Modifiers, Player, Role};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Instant;

const SIZE: (u32, u32) = (1920, 1080);
const FRAME_MS: f64 = 1000.0 / 60.0;
const BUDGET_MS: f64 = 16.7;
const FIRST_FRAME_MS: f64 = 100.0;
const GATE_FRACTION: f64 = 0.95;
/// Times the three-second segment is played forward and back.
const ROUNDS: usize = 3;

/// The playback slide as a package.
fn package(fixtures: &Path) -> Result<Vec<u8>> {
    let folder = tempfile::tempdir()?;
    let mut settings = Settings::default();
    settings.fonts.paths = vec![fixtures.join("fonts").to_string_lossy().into_owned()];
    let scene = playback::scene(&fixtures.canonicalize()?);
    assert_eq!(*scene.segments()[0].id(), SegmentId::new(1));
    let document = Document::new(settings, vec![scene])?;
    let report = export_package(&Request {
        document: &document,
        root: folder.path(),
        target: None,
        calls: &NoCalls,
        stale: &[],
        interrupted: &|| false,
        system_fonts: true,
    })?;
    Ok(std::fs::read(report.path)?)
}

struct Windows {
    roles: &'static [Role],
    painter: Painter,
    /// Where the pixels go, as a window's buffer would take them.
    buffer: Vec<u32>,
}

impl Windows {
    /// Draws every window, as far as the pixels a window system is handed. Returns the
    /// milliseconds spent painting and copying to the buffer.
    fn draw(&mut self, player: &Player) -> (f64, f64) {
        let (mut painting, mut copying) = (0.0, 0.0);
        for role in self.roles {
            let items = draw_list(*role, player, SIZE, 1.0);
            let start = Instant::now();
            let frame = self.painter.paint(
                &player.talk,
                &items,
                SIZE,
                player.frame_moment(),
                player.is_playing(),
            );
            painting += start.elapsed().as_secs_f64() * 1000.0;
            let start = Instant::now();
            for (target, source) in self.buffer.iter_mut().zip(frame.data().as_chunks::<4>().0) {
                let [r, g, b, _] = *source;
                *target = u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b);
            }
            std::hint::black_box(&self.buffer);
            copying += start.elapsed().as_secs_f64() * 1000.0;
        }
        (painting, copying)
    }
}

pub fn run(fixtures: &Path, twin: bool, paced: bool) -> Result<Value> {
    let talk = LoadedTalk::from_bytes(&package(fixtures)?)?;
    let mut player = Player::new(talk, 0);
    let mut windows = Windows {
        roles: if twin {
            &[Role::Projector, Role::Presenter]
        } else {
            &[Role::Single]
        },
        painter: Painter::new(),
        buffer: vec![0; (SIZE.0 * SIZE.1) as usize],
    };
    windows.draw(&player);
    let mut times = Vec::new();
    let (mut ticks, mut paints, mut copies) = (Vec::new(), Vec::new(), Vec::new());
    let mut first = Vec::new();
    let mut now = 0.0;
    for _ in 0..ROUNDS {
        for key in [Key::Right, Key::Left] {
            let pressed = Instant::now();
            player.handle_key(key, Modifiers::default(), false, now);
            let mut frames = 0;
            while player.is_playing() {
                now += FRAME_MS;
                let start = Instant::now();
                player.tick(now);
                ticks.push(start.elapsed().as_secs_f64() * 1000.0);
                let (painting, copying) = windows.draw(&player);
                paints.push(painting);
                copies.push(copying);
                times.push(start.elapsed().as_secs_f64() * 1000.0);
                // Paced as a window is, one frame each 1/60 s: the cores idle between frames.
                if paced {
                    let next = start + std::time::Duration::from_secs_f64(FRAME_MS / 1000.0);
                    std::thread::sleep(next.saturating_duration_since(Instant::now()));
                }
                if frames == 0 {
                    first.push(pressed.elapsed().as_secs_f64() * 1000.0);
                }
                frames += 1;
            }
            // Past the window in which a second Back jumps.
            now += 2000.0;
        }
    }
    let phase = |mut values: Vec<f64>| {
        values.sort_by(f64::total_cmp);
        json!({ "p50": percentile(&values, 0.5), "p95": percentile(&values, 0.95) })
    };
    let phases =
        json!({ "tick_ms": phase(ticks), "paint_ms": phase(paints), "copy_ms": phase(copies) });
    times.sort_by(f64::total_cmp);
    first.sort_by(f64::total_cmp);
    let within = times.iter().filter(|t| **t <= BUDGET_MS).count() as f64 / times.len() as f64;
    let slowest_first = first[first.len() - 1];
    Ok(json!({
        "mode": if twin { "twin" } else { "single" },
        "paced": paced,
        "size": [SIZE.0, SIZE.1],
        "threads": std::thread::available_parallelism().map_or(0, usize::from),
        "frames": times.len(),
        "frame_p50_ms": percentile(&times, 0.5),
        "frame_p95_ms": percentile(&times, 0.95),
        "frame_max_ms": times[times.len() - 1],
        "fraction_within_16_7_ms": within,
        "phases": phases,
        "first_frame_after_a_key_max_ms": slowest_first,
        "gate": {
            "fraction": GATE_FRACTION,
            "first_frame_ms": FIRST_FRAME_MS,
            "passed": within >= GATE_FRACTION && slowest_first < FIRST_FRAME_MS,
        },
    }))
}
