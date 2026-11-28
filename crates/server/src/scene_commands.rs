//! Scene list commands.

use crate::echo;
use crate::protocol::{NoticeAction, NoticeLevel};
use crate::session::Session;
use fairyflow_core::{Op, Scene, SceneId};
use fairyflow_project::history;
use fairyflow_project::random::new_scene_id;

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

    fn scene_name(&self, id: &SceneId) -> String {
        self.document
            .scene(id)
            .expect("the scene exists")
            .name()
            .to_string()
    }

    /// Inserts `scene` after index `after`, makes it current and echoes `text`.
    fn insert_after(&mut self, request: &str, scene: Scene, after: usize, text: String) -> bool {
        let id = scene.id().clone();
        let op = Op::InsertScene {
            index: after + 1,
            scene,
        };
        match self.commit(vec![op]) {
            Ok(()) => {
                self.echo(text);
                self.switch_scene(id);
                self.publish_state();
                self.force_full_frame();
                true
            }
            Err(error) => {
                self.refuse(request, error);
                false
            }
        }
    }

    pub(crate) fn open_scene(&mut self, id: &str) {
        let Some(id) = self.parse_scene("open_scene", id) else {
            return;
        };
        self.cancel_gesture();
        self.commit_editor();
        self.switch_scene(id);
        self.publish_state();
        self.force_full_frame();
    }

    pub(crate) fn add_scene(&mut self) {
        let name = self.document.next_scene_name();
        let text = echo::add_scene(&name);
        let scene = Scene::new(new_scene_id(), name, Vec::new());
        let after = self.scene_index(&self.current_scene.clone());
        self.insert_after("add_scene", scene, after, text);
    }

    pub(crate) fn duplicate_scene(&mut self, id: &str, with_history: bool) {
        let Some(id) = self.parse_scene("duplicate_scene", id) else {
            return;
        };
        let source = self.document.scene(&id).expect("checked above");
        let name = self.document.copy_scene_name(source.name());
        let text = echo::duplicate_scene(source.name(), &name, with_history);
        let scene = Scene::new(new_scene_id(), name, source.elements().to_vec());
        let new_id = scene.id().clone();
        let after = self.scene_index(&id);
        if self.insert_after("duplicate_scene", scene, after, text) && with_history {
            self.copy_history(&id, &new_id);
        }
    }

    pub(crate) fn copy_history(&mut self, from: &SceneId, to: &SceneId) {
        if let Err(error) = history::copy(self.files.root(), from, to) {
            let text = format!("Could not copy the history: {error}");
            self.notice(NoticeLevel::Warning, &text, None);
        }
    }

    pub(crate) fn rename_scene(&mut self, id: &str, name: String) {
        let Some(id) = self.parse_scene("rename_scene", id) else {
            return;
        };
        let text = echo::rename_scene(&self.scene_name(&id), &name);
        match self.commit(vec![Op::RenameScene { id, name }]) {
            Ok(()) => self.echo(text),
            Err(error) => self.refuse("rename_scene", error),
        }
    }

    pub(crate) fn move_scene(&mut self, id: &str, index: usize) {
        let Some(id) = self.parse_scene("move_scene", id) else {
            return;
        };
        if self.scene_index(&id) == index {
            return;
        }
        let text = echo::move_scene(&self.scene_name(&id), index);
        match self.commit(vec![Op::MoveScene { id, index }]) {
            Ok(()) => self.echo(text),
            Err(error) => self.refuse("move_scene", error),
        }
    }

    pub(crate) fn delete_scene(&mut self, id: &str) {
        let Some(id) = self.parse_scene("delete_scene", id) else {
            return;
        };
        let was_current = id == self.current_scene;
        let text = echo::delete_scene(&self.scene_name(&id));
        match self.commit(vec![Op::RemoveScene { id }]) {
            Ok(()) => {
                self.echo(text);
                if was_current {
                    self.force_full_frame();
                }
                self.notice(NoticeLevel::Info, "Scene deleted", Some(NoticeAction::Undo));
            }
            Err(error) => self.refuse("delete_scene", error),
        }
    }
}
