//! Deterministic reading and writing of scene files.

use crate::color::ColorRef;
use crate::ids::SceneId;
use crate::model::{Element, Scene, SceneCamera, Segment, Variable, default_segments};
use crate::op::OpError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

pub const SCHEMA_VERSION: u32 = 9;

#[derive(Debug, Error)]
pub enum FormatError {
    #[error("{0}")]
    Syntax(#[from] serde_json::Error),
    #[error("{0}")]
    Invalid(#[from] OpError),
}

#[derive(Serialize)]
struct SceneFileOut<'a> {
    schema_version: u32,
    id: &'a SceneId,
    #[serde(skip_serializing_if = "Option::is_none")]
    segments: Option<&'a [Segment]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    background: Option<&'a ColorRef>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    vars: &'a BTreeMap<String, Variable>,
    #[serde(skip_serializing_if = "Option::is_none")]
    camera: Option<&'a SceneCamera>,
    elements: &'a [Element],
}

#[derive(Deserialize)]
struct SceneFileIn {
    id: SceneId,
    #[serde(default)]
    segments: Option<Vec<Segment>>,
    #[serde(default)]
    background: Option<ColorRef>,
    #[serde(default)]
    vars: BTreeMap<String, Variable>,
    #[serde(default)]
    camera: SceneCamera,
    elements: Vec<Element>,
}

/// Writes a scene with two-space indent, LF line endings and a trailing newline.
pub fn write_scene(scene: &Scene) -> String {
    let file = SceneFileOut {
        schema_version: SCHEMA_VERSION,
        id: scene.id(),
        segments: (scene.segments() != default_segments()).then_some(scene.segments()),
        background: scene.background(),
        vars: scene.vars(),
        camera: (!scene.camera().is_default()).then_some(scene.camera()),
        elements: scene.elements(),
    };
    let mut text = serde_json::to_string_pretty(&file).expect("scenes always serialize");
    text.push('\n');
    text
}

/// Parses a current-version scene document. `name` is the file stem.
pub fn scene_from_value(name: &str, value: serde_json::Value) -> Result<Scene, FormatError> {
    let file: SceneFileIn = serde_json::from_value(value)?;
    let mut scene = Scene::new(file.id, name.to_string(), file.elements)
        .with_background(file.background)
        .with_vars(file.vars)
        .with_camera(file.camera);
    if let Some(segments) = file.segments {
        scene = scene.with_segments(segments);
    }
    scene.validate_structure()?;
    Ok(scene)
}

/// Parses scene file text that is already at the current schema version.
pub fn parse_scene(name: &str, text: &str) -> Result<Scene, FormatError> {
    scene_from_value(name, serde_json::from_str(text)?)
}
