//! Baking Python function calls into the package (feature 014, US1; R-21, R-22, FR-032 to
//! FR-034), with a host that computes the fixture's `wave` without Python.

mod support;

use fairyflow_core::bake::bake_scene;
use fairyflow_core::{Calls, NoCalls, SceneId};
use fairyflow_export::{BakeProblem, ExportError};
use fairyflow_raster::RenderContext;
use support::{Project, Wave, read};

fn waves() -> SceneId {
    SceneId::parse("waves").unwrap()
}

#[test]
fn a_scene_that_calls_functions_gets_a_baked_entry() {
    let project = Project::extras();
    let report = project.export_with(&Wave::default(), &[]).unwrap();
    assert_eq!((report.scenes, report.stops), (2, 5));
    let package = read(&report);
    let entries: Vec<(&str, Option<&str>)> = package
        .manifest
        .scenes
        .iter()
        .map(|s| (s.name.as_str(), s.baked.as_deref()))
        .collect();
    assert_eq!(
        entries,
        [("waves", Some("baked/waves.json")), ("progress", None)]
    );
    assert!(package.baked[0].is_some() && package.baked[1].is_none());
}

#[test]
fn the_packed_bake_is_the_editors() {
    let project = Project::extras();
    let document = project.document();
    let package = read(&project.export_with(&Wave::default(), &[]).unwrap());
    let (context, _) = RenderContext::for_project(&project.root, &document.settings().fonts, true);
    let host = Wave::default();
    host.generation.set(4);
    let (mut direct, report) = bake_scene(
        document.scene(&waves()).unwrap(),
        document.settings(),
        &context,
        &host,
        &document.place_of(&waves()).unwrap(),
        &mut |_, _| {},
    );
    assert!(report.failures.is_empty());
    direct.revision = 0;
    direct.generations.values_mut().for_each(|g| *g = 0);
    assert_eq!(package.baked[0].as_ref(), Some(&direct));
}

#[test]
fn the_package_does_not_depend_on_the_session() {
    let project = Project::extras();
    let host = Wave::default();
    let path = project.export_with(&host, &[]).unwrap().path;
    let first = std::fs::read(&path).unwrap();
    // The functions were registered again, unchanged.
    host.generation.set(12);
    project.export_with(&host, &[]).unwrap();
    assert!(first == std::fs::read(&path).unwrap());
}

fn problems(error: ExportError) -> Vec<BakeProblem> {
    match error {
        ExportError::Bake(problems) => problems,
        other => panic!("{other}"),
    }
}

#[test]
fn a_function_that_raises_stops_the_export() {
    let project = Project::extras();
    let host = Wave {
        limit: Some(2.0),
        ..Wave::default()
    };
    let error = project.export_with(&host, &[]).unwrap_err();
    let message = error.to_string();
    let found = problems(error);
    assert!(
        matches!(
            &found[0],
            BakeProblem::Failure { scene, at, problem, seconds }
                if scene == "waves" && at == "g.dot.y" && *seconds > 0.9 && *seconds < 1.0
                    && problem == "wave() raised ValueError: phase out of range"
        ),
        "{found:?}"
    );
    assert!(
        message.starts_with(&format!("{} problem", found.len())),
        "{message}"
    );
    assert!(
        message.contains("scene \"waves\" at 0.967 s: g.dot.y: wave() raised ValueError"),
        "{message}"
    );
    assert!(!project.root.join("export").exists());
}

#[test]
fn a_missing_function_is_named_with_every_place_that_uses_it() {
    let project = Project::extras();
    // A second use, in the same scene.
    project.edit(
        "scenes/waves.json",
        "\"exprs\": {\n            \"y\": {",
        "\"exprs\": {\n            \"x\": {\n              \"=\": \"wave(phase, 1)\",\n              \
         \"fallback\": 0\n            },\n            \"y\": {",
    );
    let error = project.export_with(&NoCalls, &[]).unwrap_err();
    assert_eq!(
        error.to_string(),
        "1 problem, nothing was written:\n  \
         scene \"waves\": wave() is not registered (used by g.dot.x, g.dot.y)"
    );
}

#[test]
fn missing_assets_and_bake_failures_are_reported_together() {
    let project = Project::extras();
    project.edit("scenes/waves.json", "\"DejaVu Sans\"", "\"No Such Font\"");
    let error = project.export_with(&NoCalls, &[]).unwrap_err();
    let ExportError::Missing { items, bake } = &error else {
        panic!("{error}");
    };
    assert_eq!((items.len(), bake.len()), (1, 1));
    assert!(
        error
            .to_string()
            .starts_with("2 problems, nothing was written:")
    );
}

#[test]
fn inputs_that_stay_constant_run_the_function_once() {
    let project = Project::extras();
    project.edit("scenes/waves.json", "wave(phase, 3)", "wave(0.5, 3)");
    let host = Wave::default();
    let report = project.export_with(&host, &[]).unwrap();
    assert_eq!(host.runs.get(), 1);
    // Every frame asks the host, which answers from its cache.
    assert!(report.calls > 1);
}

#[test]
fn the_report_counts_the_calls() {
    let project = Project::extras();
    let report = project.export_with(&Wave::default(), &[]).unwrap();
    let document = project.document();
    let (_, direct) = bake_scene(
        document.scene(&waves()).unwrap(),
        document.settings(),
        &RenderContext::new(&[], false),
        &Wave::default() as &dyn Calls,
        &document.place_of(&waves()).unwrap(),
        &mut |_, _| {},
    );
    assert_eq!(report.calls, direct.calls);
    // 3 s and an empty segment on the 30 fps grid.
    assert_eq!(report.calls, 92);
}
