//! Document.

use super::*;

/// The default is an empty placeholder, never a valid project.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Document {
    /// Shared, so frames and render jobs don't copy it (feature 024, FR-008).
    pub(crate) settings: std::sync::Arc<Settings>,
    pub(crate) scenes: Vec<Scene>,
}

impl Document {
    /// Builds a document, checking every rule the op layer maintains except the one against
    /// cycles among expressions, which a loaded file may break (FR-041).
    pub fn new(settings: Settings, scenes: Vec<Scene>) -> Result<Document, OpError> {
        if scenes.is_empty() {
            return Err(OpError::LastScene);
        }
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        for scene in &scenes {
            scene.validate_structure()?;
            if !ids.insert(scene.id.clone()) {
                return Err(OpError::DuplicateScene(scene.id.to_string()));
            }
            if !names.insert(scene.name.clone()) {
                return Err(OpError::NameCollision(scene.name.clone()));
            }
        }
        let mut scenes = scenes;
        for scene in &mut scenes {
            scene.materialize(&settings);
        }
        Ok(Document {
            settings: std::sync::Arc::new(settings),
            scenes,
        })
    }

    /// The settings, shared: a cheap handle that stays valid after the document changes.
    pub fn shared_settings(&self) -> std::sync::Arc<Settings> {
        self.settings.clone()
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }
    pub fn scenes(&self) -> &[Scene] {
        &self.scenes
    }

    pub fn scene(&self, id: &SceneId) -> Option<&Scene> {
        self.scenes.iter().find(|s| &s.id == id)
    }

    /// Where `scene` sits in the presentation: its index, and the steps before and in all
    /// scenes, in manifest order (feature 022).
    pub fn place_of(&self, scene: &SceneId) -> Option<crate::eval::Place> {
        let scene_index = self.scenes.iter().position(|s| &s.id == scene)?;
        let steps = |s: &Scene| s.segments().len();
        Some(crate::eval::Place {
            scene_index,
            scene_count: self.scenes.len(),
            steps_before: self.scenes[..scene_index].iter().map(steps).sum(),
            deck_steps: self.scenes.iter().map(steps).sum(),
        })
    }

    /// `place_of` for a scene value, which may be a preview of a scene of this document; a scene
    /// that is not part of it counts as the only one.
    pub fn place_for(&self, scene: &Scene) -> crate::eval::Place {
        self.place_of(&scene.id)
            .unwrap_or_else(|| crate::eval::Place::alone(scene))
    }

    pub(super) fn name_is_free(&self, name: &str) -> bool {
        self.scenes.iter().all(|s| s.name != name)
    }

    /// The first free name of the form `scene-N`.
    pub fn next_scene_name(&self) -> String {
        (1u32..)
            .map(|n| format!("scene-{n}"))
            .find(|name| self.name_is_free(name))
            .expect("some number is free")
    }

    /// A free name for a copy of the scene called `original`.
    pub fn copy_scene_name(&self, original: &str) -> String {
        let base: String = original.chars().take(58).collect();
        let first = format!("{base}-copy");
        if self.name_is_free(&first) {
            return first;
        }
        (2u32..)
            .map(|n| format!("{base}-copy{n}"))
            .find(|name| self.name_is_free(name))
            .expect("some number is free")
    }

    pub(crate) fn scene_index(&self, id: &SceneId) -> Result<usize, OpError> {
        self.scenes
            .iter()
            .position(|s| &s.id == id)
            .ok_or_else(|| OpError::UnknownScene(id.to_string()))
    }
}
