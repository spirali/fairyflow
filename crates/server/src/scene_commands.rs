//! Scene list commands.

use crate::protocol::{NoticeAction, NoticeLevel};
use crate::session::Session;
use ff2_core::{Op, Scene, SceneId};
use ff2_project::random::new_scene_id;

impl Session {
    fn parse_scene(&mut self, request: &str, id: &str) -> Option<SceneId> {
        match SceneId::parse(id) {
            Ok(id) if self.document.scene(&id).is_some() => Some(id),
            _ => {
                self.refuse(request, "unknown scene");
                None
            }
        }
    }

    fn scene_index(&self, id: &SceneId) -> usize {
        self.document
            .scenes()
            .iter()
            .position(|s| s.id() == id)
            .expect("the scene exists")
    }

    fn name_is_free(&self, name: &str) -> bool {
        self.document.scenes().iter().all(|s| s.name() != name)
    }

    fn next_scene_name(&self) -> String {
        (1u32..)
            .map(|n| format!("scene-{n}"))
            .find(|name| self.name_is_free(name))
            .expect("some number is free")
    }

    fn copy_name(&self, original: &str) -> String {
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

    fn insert_after_current(&mut self, request: &str, scene: Scene, after: usize) {
        let id = scene.id().clone();
        let op = Op::InsertScene {
            index: after + 1,
            scene,
        };
        // The window starts an inline rename when the current scene changes
        // to the new one, so switch before publishing.
        match self.commit(vec![op]) {
            Ok(()) => {
                self.switch_scene(id);
                self.publish_state();
                self.force_full_frame();
            }
            Err(error) => self.refuse(request, error),
        }
    }

    pub(crate) fn open_scene(&mut self, id: &str) {
        let Some(id) = self.parse_scene("open_scene", id) else {
            return;
        };
        self.cancel_gesture();
        self.switch_scene(id);
        self.publish_state();
        self.force_full_frame();
    }

    pub(crate) fn add_scene(&mut self) {
        let scene = Scene::new(new_scene_id(), self.next_scene_name(), Vec::new());
        let after = self.scene_index(&self.current_scene.clone());
        self.insert_after_current("add_scene", scene, after);
    }

    pub(crate) fn duplicate_scene(&mut self, id: &str) {
        let Some(id) = self.parse_scene("duplicate_scene", id) else {
            return;
        };
        let source = self.document.scene(&id).expect("checked above");
        let scene = Scene::new(
            new_scene_id(),
            self.copy_name(source.name()),
            source.elements().to_vec(),
        );
        let after = self.scene_index(&id);
        self.insert_after_current("duplicate_scene", scene, after);
    }

    pub(crate) fn rename_scene(&mut self, id: &str, name: String) {
        let Some(id) = self.parse_scene("rename_scene", id) else {
            return;
        };
        if let Err(error) = self.commit(vec![Op::RenameScene { id, name }]) {
            self.refuse("rename_scene", error);
        }
    }

    pub(crate) fn move_scene(&mut self, id: &str, index: usize) {
        let Some(id) = self.parse_scene("move_scene", id) else {
            return;
        };
        if self.scene_index(&id) == index {
            return;
        }
        if let Err(error) = self.commit(vec![Op::MoveScene { id, index }]) {
            self.refuse("move_scene", error);
        }
    }

    pub(crate) fn delete_scene(&mut self, id: &str) {
        let Some(id) = self.parse_scene("delete_scene", id) else {
            return;
        };
        let was_current = id == self.current_scene;
        match self.commit(vec![Op::RemoveScene { id }]) {
            Ok(()) => {
                if was_current {
                    self.force_full_frame();
                }
                self.notice(NoticeLevel::Info, "Scene deleted", Some(NoticeAction::Undo));
            }
            Err(error) => self.refuse("delete_scene", error),
        }
    }
}
