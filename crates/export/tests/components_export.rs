//! Components travel as their stored output; no generator runs (feature 014, US1; FR-035,
//! feature 023 SC-003).

mod support;

use ff2_core::format::write_scene;
use ff2_core::{ElementId, ElementKind, NoCalls, SceneId, evaluate_with};
use ff2_export::StaleComponent;
use ff2_raster::RenderContext;
use support::{Project, Wave, read};

#[test]
fn a_constant_component_round_trips_byte_for_byte_and_needs_no_generator() {
    let project = Project::extras();
    let document = project.document();
    let package = read(&project.export_with(&Wave::default(), &[]).unwrap());
    let original = document.scene(&SceneId::parse("waves").unwrap()).unwrap();
    let packed = &package.scenes[0];
    assert_eq!(write_scene(packed), write_scene(original));
    let component = ElementId::new("component", 1);
    let found = packed.element(&component).unwrap();
    let ElementKind::Component(kind) = found.kind() else {
        panic!("not a component");
    };
    assert_eq!(kind.generator, "stack");
    assert_eq!(kind.params.len(), 2);
    assert_eq!(found.children().len(), 4);

    // Evaluating it from the package, where there is no generator, gives the editor's frame.
    let context = RenderContext::new(&[support::fixtures().join("fonts")], false);
    let settings = package
        .manifest
        .settings
        .to_settings(package.manifest.resolution);
    let place = document.place_for(original);
    let resolve =
        |scene, settings| evaluate_with(scene, settings, 0, 0.0, &context, &NoCalls, &place);
    let ours = resolve(packed, &settings);
    let theirs = resolve(original, document.settings());
    let inside = |r: &ff2_core::ResolvedScene| {
        found
            .children()
            .iter()
            .map(|c| r.get(c.id()).unwrap().clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(inside(&ours), inside(&theirs));
}

#[test]
fn a_stale_component_is_a_warning() {
    let project = Project::extras();
    let stale = [StaleComponent {
        scene: SceneId::parse("waves").unwrap(),
        element: ElementId::new("component", 1),
        reason: "its generator now gives a different output".to_string(),
    }];
    let report = project.export_with(&Wave::default(), &stale).unwrap();
    assert_eq!(
        report.warnings,
        [(
            "waves".to_string(),
            "component s is stale (its generator now gives a different output)".to_string()
        )]
    );
}

/// Enabled when animated components exist (feature 023, US5; feature 014, T036).
#[test]
#[ignore = "animated components are not built yet (feature 023, US5)"]
fn an_animated_component_round_trips_with_its_stored_bake() {
    // A parameter keyed 3 → 5 at a cue: the component's `bake` is written and read unchanged.
    let project = Project::new("export_animated");
    let document = project.document();
    let package = read(&project.export().unwrap());
    assert_eq!(
        write_scene(&package.scenes[0]),
        write_scene(&document.scenes()[0])
    );
}
