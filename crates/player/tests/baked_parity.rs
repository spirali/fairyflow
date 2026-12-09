//! Baked results and presentation values in the player are the editor's (feature 014, US2;
//! SC-008, feature 021 SC-001, feature 022 SC-003).

mod support;

use fairyflow_core::timeline::FRAMES_PER_SECOND;
use fairyflow_core::{ElementId, ResolvedKind, ResolvedScene, evaluate_with};
use fairyflow_player::LoadedTalk;
use fairyflow_raster::RenderContext;
use support::fixtures::{PHASE_END, PHASE_END_MS, wave};
use support::{Wave, extras_package};

fn top(resolved: &ResolvedScene, id: ElementId) -> f64 {
    let element = resolved.get(&id).unwrap();
    element.transform.apply_bounds(element.local_bounds).y
}

fn width(resolved: &ResolvedScene, id: ElementId) -> f64 {
    resolved.get(&id).unwrap().local_bounds.w
}

fn dot() -> ElementId {
    ElementId::new("ellipse", 1)
}

fn bar() -> ElementId {
    ElementId::new("rect", 1)
}

fn step() -> ElementId {
    ElementId::new("text", 1)
}

#[test]
fn every_frame_of_the_grid_is_the_editors_live_frame() {
    let (project, bytes) = extras_package();
    let document = project.document();
    let talk = LoadedTalk::from_bytes(&bytes).unwrap();
    let (editor, _) = RenderContext::for_project(&project.root, &document.settings().fonts, true);
    let host = Wave::default();
    let mut compared = 0;
    for (index, scene) in document.scenes().iter().enumerate() {
        let place = document.place_of(scene.id()).unwrap();
        for (segment, duration) in scene.durations().into_iter().enumerate() {
            let frames = (u64::from(duration) * 30).div_ceil(1000);
            for frame in 0..=frames {
                let t = (frame as f64 * 1000.0 / FRAMES_PER_SECOND).min(f64::from(duration));
                let ours = talk.evaluate(index, segment, t);
                let theirs = evaluate_with(
                    scene,
                    document.settings(),
                    segment,
                    t,
                    &editor,
                    &host,
                    &place,
                    false,
                );
                assert_eq!(
                    ours.elements, theirs.elements,
                    "scene {index}, segment {segment}, {t} ms"
                );
                compared += 1;
            }
        }
    }
    assert!(compared > 90, "{compared}");
}

#[test]
fn between_grid_frames_a_baked_value_is_within_one_frames_change() {
    let (_project, bytes) = extras_package();
    let talk = LoadedTalk::from_bytes(&bytes).unwrap();
    let phase = |t: f64| PHASE_END * t / PHASE_END_MS;
    for frame in 0..90 {
        let at = |k: f64| k * 1000.0 / FRAMES_PER_SECOND;
        let (from, to) = (at(f64::from(frame)), at(f64::from(frame) + 1.0));
        let between = (from + to) / 2.0;
        // The group is at y = 500.
        let baked = top(&talk.evaluate(0, 0, between), dot()) - 500.0;
        let live = wave(phase(between), 3.0);
        // One frame's change around here: the largest of this frame's and its neighbours', since
        // at a peak this frame's own ends can be level.
        let change = (-1..=1)
            .map(|k| {
                let k = f64::from(frame + k);
                (wave(phase(at(k + 1.0)), 3.0) - wave(phase(at(k)), 3.0)).abs()
            })
            .fold(0.0, f64::max);
        assert!(
            (baked - live).abs() <= change + 0.01,
            "frame {frame}: {baked} against {live}"
        );
    }
}

#[test]
fn progress_runs_over_the_whole_talk() {
    let (_project, bytes) = extras_package();
    let talk = LoadedTalk::from_bytes(&bytes).unwrap();
    let stops = talk.stops();
    let (first, last) = (stops[0], stops[stops.len() - 1]);
    assert_eq!(stops.len(), 5);
    assert_eq!(last.scene, 1);
    let at_end = talk.evaluate(last.scene, last.segment, last.ms);
    assert_eq!(width(&at_end, bar()), 1600.0);
    let at_start = talk.evaluate(first.scene, first.segment, first.ms);
    assert_eq!(width(&at_start, bar()), 0.0);
    // The label shows this scene's step: it is drawn as a text saying exactly that.
    for segment in 0..2 {
        let resolved = talk.evaluate(0, segment, 0.0);
        let element = resolved.get(&step()).unwrap();
        let ResolvedKind::Text { text, .. } = &element.kind else {
            panic!("not a text: {:?}", element.kind);
        };
        assert_eq!(text.markup(), format!("Step {segment}"));
    }
}

#[test]
fn the_player_links_no_python() {
    let tree = std::process::Command::new(env!("CARGO"))
        .args([
            "tree",
            "--offline",
            "--locked",
            "--package",
            "fairyflow-player",
            "--edges",
            "normal",
            "--prefix",
            "none",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(
        tree.status.success(),
        "{}",
        String::from_utf8_lossy(&tree.stderr)
    );
    let names = String::from_utf8(tree.stdout).unwrap();
    assert!(names.contains("fairyflow-core"));
    for forbidden in [
        "pyo3",
        "fairyflow-pyext",
        "fairyflow-server",
        "fairyflow-project",
        "axum",
    ] {
        assert!(
            !names.lines().any(|line| line.starts_with(forbidden)),
            "the player depends on {forbidden}"
        );
    }
}

/// Feature 023 SC-006 in a package (feature 014, T036): an animated component plays from its
/// stored bake, with no generator, and every grid frame is the editor's.
#[test]
fn an_animated_component_plays_the_editors_frames_without_python() {
    let (project, bytes) = support::animated_package();
    let document = project.document();
    let talk = LoadedTalk::from_bytes(&bytes).unwrap();
    let (editor, _) = RenderContext::for_project(&project.root, &document.settings().fonts, true);
    let scene = &document.scenes()[0];
    let place = document.place_of(scene.id()).unwrap();
    let duration = scene.durations()[0];
    let frames = (u64::from(duration) * 30).div_ceil(1000);
    let mut counts = std::collections::BTreeSet::new();
    for frame in 0..=frames {
        let t = (frame as f64 * 1000.0 / FRAMES_PER_SECOND).min(f64::from(duration));
        let ours = talk.evaluate(0, 0, t);
        let theirs = evaluate_with(
            scene,
            document.settings(),
            0,
            t,
            &editor,
            &fairyflow_core::NoCalls,
            &place,
            false,
        );
        assert_eq!(ours.elements, theirs.elements, "{t} ms");
        counts.insert(ours.elements.len());
    }
    // The step from three bars to five is in the package.
    assert_eq!(counts.len(), 2, "{counts:?}");
}
