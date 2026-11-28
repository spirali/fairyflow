//! `render_moments` renders saved projects exactly as the editor does, and only reads them.

use fairyflow_core::evaluate;
use fairyflow_raster::{RenderContext, render};
use fairyflow_server::moments::{RenderMomentsError, render_moments};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

/// A copy of the sample fixture project that finds the fixture fonts.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let source = fixtures().join("content/sample_project");
    fs::create_dir(dir.path().join("scenes")).unwrap();
    fs::copy(
        source.join("scenes/all.json"),
        dir.path().join("scenes/all.json"),
    )
    .unwrap();
    fs::copy(source.join("gradient.png"), dir.path().join("gradient.png")).unwrap();
    let fonts = fixtures().join("fonts").canonicalize().unwrap();
    let manifest = fs::read_to_string(source.join("project.toml"))
        .unwrap()
        .replace(
            "paths = []",
            &format!("paths = [{:?}]", fonts.display().to_string()),
        );
    fs::write(dir.path().join("project.toml"), manifest).unwrap();
    dir
}

fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                found.insert(path.clone(), fs::read(&path).unwrap());
            }
        }
    }
    found
}

#[test]
fn matches_the_editors_evaluator_and_renderer() {
    let dir = project();
    let pictures =
        render_moments(dir.path(), "all", &[(0, None), (0, Some(0.0))], 640, false).unwrap();
    assert_eq!(pictures.len(), 2);

    let loaded = fairyflow_project::load::open_or_create(dir.path()).unwrap();
    let document = &loaded.document;
    let scene = &document.scenes()[0];
    let fonts: Vec<PathBuf> = document
        .settings()
        .fonts
        .paths
        .iter()
        .map(|p| dir.path().join(p))
        .collect();
    let context = RenderContext::new(&fonts, false);
    context.set_project_root(dir.path().to_path_buf());
    let end = f64::from(scene.durations()[0]);
    let resolved = evaluate(scene, document.settings(), 0, end, &context);
    let expected = render(&context, &resolved, document.settings(), 640, None)
        .encode_png()
        .unwrap();
    assert!(
        pictures[0] == expected,
        "differs from a direct evaluate and render"
    );
}

#[test]
fn renders_identically_every_time() {
    let dir = project();
    let first = render_moments(dir.path(), "all", &[(0, None)], 480, false).unwrap();
    let second = render_moments(dir.path(), "all", &[(0, None)], 480, false).unwrap();
    assert!(first == second);
}

#[test]
fn accepts_a_scene_id_as_well_as_a_name() {
    let dir = project();
    let loaded = fairyflow_project::load::open_or_create(dir.path()).unwrap();
    let id = loaded.document.scenes()[0].id().to_string();
    let by_id = render_moments(dir.path(), &id, &[(0, None)], 320, false).unwrap();
    let by_name = render_moments(dir.path(), "all", &[(0, None)], 320, false).unwrap();
    assert!(by_id == by_name);
}

#[test]
fn reports_unknown_scenes_segments_and_projects() {
    let dir = project();
    assert!(matches!(
        render_moments(dir.path(), "nope", &[(0, None)], 320, false),
        Err(RenderMomentsError::UnknownScene(_))
    ));
    assert!(matches!(
        render_moments(dir.path(), "all", &[(5, None)], 320, false),
        Err(RenderMomentsError::UnknownSegment { asked: 6, count: 1 })
    ));
    let empty = tempfile::tempdir().unwrap();
    assert!(matches!(
        render_moments(empty.path(), "all", &[(0, None)], 320, false),
        Err(RenderMomentsError::NoProject(_))
    ));
    assert!(
        !empty.path().join("project.toml").exists(),
        "must never create a project"
    );
}

#[test]
fn never_changes_the_project() {
    let dir = project();
    let before = files(dir.path());
    render_moments(
        dir.path(),
        "all",
        &[(0, None), (0, Some(100.0))],
        320,
        false,
    )
    .unwrap();
    assert_eq!(files(dir.path()), before);
}
