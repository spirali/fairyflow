//! Projects holding formulas, loaded as the editor loads them, and contexts that typeset.

#![allow(dead_code)]

use fairyflow_core::{Document, ResolvedScene, Scene, evaluate};
use fairyflow_math::TypstTypesetter;
use fairyflow_raster::RenderContext;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use tiny_skia::Pixmap;

/// The width of the slides, which they are also drawn at.
pub const WIDTH: u32 = 1280;

/// A context that typesets with a typesetter of its own and knows no fonts.
pub fn context() -> RenderContext {
    let context = RenderContext::new(&[], false);
    context.set_typesetter(Some(Arc::new(TypstTypesetter::new())));
    context
}

/// A math element as a scene file writes it.
pub fn math(number: usize, source: &str, (x, y): (i32, i32), size: u32) -> Value {
    json!({
        "id": format!("math{number}"), "kind": "math", "source": source,
        "x": x, "y": y, "size": size,
    })
}

/// A project folder with one scene for each list of elements, and `styles` as `project.toml`
/// writes them.
pub struct Project {
    pub dir: tempfile::TempDir,
    pub root: PathBuf,
}

impl Project {
    pub fn new(styles: &str, scenes: &[Vec<Value>]) -> Project {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("talk");
        std::fs::create_dir_all(root.join("scenes")).unwrap();
        let names: Vec<String> = (1..=scenes.len()).map(|n| format!("\"s{n}\"")).collect();
        // The other built-in styles may be absent; `text` is here to be another style's base.
        let manifest = format!(
            "schema_version = 9\nresolution = [{WIDTH}, 720]\nscenes = [{}]\n\n[styles.text]\n\n{styles}",
            names.join(", ")
        );
        std::fs::write(root.join("project.toml"), manifest).unwrap();
        for (index, elements) in scenes.iter().enumerate() {
            let n = index + 1;
            let scene =
                json!({"schema_version": 9, "id": format!("scene{n}"), "elements": elements});
            std::fs::write(root.join(format!("scenes/s{n}.json")), scene.to_string()).unwrap();
        }
        Project { dir, root }
    }

    pub fn document(&self) -> Document {
        let loaded = fairyflow_project::open_or_create(&self.root).unwrap();
        let missing = |p: &String| p.ends_with("built-in values are used");
        assert!(loaded.problems.iter().all(missing), "{:?}", loaded.problems);
        loaded.document
    }
}

/// The first segment's start, as the editor evaluates it.
pub fn resolve(context: &RenderContext, document: &Document, scene: &Scene) -> ResolvedScene {
    evaluate(scene, document.settings(), 0, 0.0, context)
}

pub fn draw(context: &RenderContext, document: &Document, scene: &Scene) -> Pixmap {
    let resolved = resolve(context, document, scene);
    fairyflow_raster::render(context, &resolved, document.settings(), WIDTH, None)
}
