//! A packaged formula draws as the editor draws it, with no typesetter (feature 031, FR-011,
//! FR-011a).

mod support;

use fairyflow_player::LoadedTalk;
use fairyflow_raster::RenderContext;
use serde_json::{Value, json};
use support::Project;

#[test]
fn a_packaged_formula_is_the_editors_with_nothing_typeset() {
    let project = Project::talk();
    // One source twice, at another color and size.
    let source = "x = (-b plus.minus sqrt(b^2 - 4 a c)) / (2 a)";
    let path = project.root.join("scenes/intro.json");
    let mut scene: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let elements = scene["elements"].as_array_mut().unwrap();
    elements.push(json!({"id": "math1", "kind": "math", "source": source, "x": 100, "y": 700}));
    elements.push(json!({
        "id": "math2", "kind": "math", "source": source, "x": 900, "y": 700,
        "color": "accent", "size": 96,
    }));
    std::fs::write(&path, scene.to_string()).unwrap();

    let document = project.document();
    let report = project.export_document(&document, &fairyflow_core::NoCalls, &[]);
    let bytes = std::fs::read(report.unwrap().path).unwrap();
    let talk = LoadedTalk::from_bytes(&bytes).unwrap();

    let (editor, _) = RenderContext::for_project(&project.root, &document.settings().fonts, true);
    editor.set_typesetter(Some(fairyflow_math::shared()));
    let scene = &document.scenes()[0];
    let settings = document.settings();
    let ours = talk.evaluate(0, 0, 0.0);
    let theirs = fairyflow_core::evaluate_with(
        scene,
        settings,
        0,
        0.0,
        &editor,
        &fairyflow_core::NoCalls,
        &document.place_for(scene),
        false,
    );
    assert_eq!(ours.elements, theirs.elements);
    let width = settings.resolution.0;
    let drawn = |context: &RenderContext, resolved, settings| {
        fairyflow_raster::render(context, resolved, settings, width, None)
    };
    assert_eq!(
        drawn(talk.context(), &ours, talk.settings()).data(),
        drawn(&editor, &theirs, settings).data()
    );
    assert_eq!(talk.context().formula_typeset_count(), 0);
}
