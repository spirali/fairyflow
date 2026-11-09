//! The operation layer: every document change is an `Op` with a computed inverse.

use crate::coord::Coord;
use crate::ids::{ElementId, SceneId, is_valid_element_name, is_valid_scene_name};
use crate::model::{Document, Element, ElementKind, Rect, Scene, Settings};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    InsertElement {
        scene: SceneId,
        index: usize,
        element: Element,
    },
    RemoveElement {
        scene: SceneId,
        id: ElementId,
    },
    SetElementPosition {
        scene: SceneId,
        id: ElementId,
        x: Coord,
        y: Coord,
    },
    RenameElement {
        scene: SceneId,
        id: ElementId,
        name: Option<String>,
    },
    SetRect {
        scene: SceneId,
        id: ElementId,
        rect: Rect,
    },
    InsertScene {
        index: usize,
        scene: Scene,
    },
    RemoveScene {
        id: SceneId,
    },
    MoveScene {
        id: SceneId,
        index: usize,
    },
    RenameScene {
        id: SceneId,
        name: String,
    },
    ReplaceScene {
        scene: Scene,
    },
    SetProjectSettings {
        settings: Settings,
    },
}

#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum OpError {
    #[error("no scene with ID {0}")]
    UnknownScene(String),
    #[error("no element with ID {0}")]
    UnknownElement(String),
    #[error("position is out of range")]
    IndexOutOfRange,
    #[error("the name \"{0}\" is already used")]
    NameCollision(String),
    #[error("\"{0}\" is not a valid name")]
    InvalidName(String),
    #[error("a project must keep at least one scene")]
    LastScene,
    #[error("the geometry is not valid")]
    InvalidGeometry,
    #[error("a scene with ID {0} already exists")]
    DuplicateScene(String),
    #[error("this change cannot be previewed")]
    NotPreviewable,
    #[error("the document cannot be changed while prologue.py loads")]
    ReadOnly,
}

impl Op {
    /// The scene this op changes, if it targets a single existing scene.
    pub fn scene(&self) -> Option<&SceneId> {
        match self {
            Op::InsertElement { scene, .. }
            | Op::RemoveElement { scene, .. }
            | Op::SetElementPosition { scene, .. }
            | Op::RenameElement { scene, .. }
            | Op::SetRect { scene, .. } => Some(scene),
            Op::InsertScene { scene, .. } | Op::ReplaceScene { scene } => Some(scene.id()),
            Op::RemoveScene { id } | Op::MoveScene { id, .. } | Op::RenameScene { id, .. } => {
                Some(id)
            }
            Op::SetProjectSettings { .. } => None,
        }
    }

    /// Whether this op changes the content of a scene file.
    pub fn changes_scene_content(&self) -> bool {
        matches!(
            self,
            Op::InsertElement { .. }
                | Op::RemoveElement { .. }
                | Op::SetElementPosition { .. }
                | Op::RenameElement { .. }
                | Op::SetRect { .. }
                | Op::ReplaceScene { .. }
        )
    }
}

fn apply_element_op(scene: &mut Scene, op: Op) -> Result<Op, OpError> {
    let scene_id = scene.id.clone();
    match op {
        Op::InsertElement { index, element, .. } => {
            if index > scene.elements.len() {
                return Err(OpError::IndexOutOfRange);
            }
            let mut after = scene.clone();
            after.elements.insert(index, element);
            after.validate()?;
            let id = after.elements[index].id.clone();
            *scene = after;
            Ok(Op::RemoveElement {
                scene: scene_id,
                id,
            })
        }
        Op::RemoveElement { id, .. } => {
            let index = scene.index_of(&id)?;
            let element = scene.elements.remove(index);
            Ok(Op::InsertElement {
                scene: scene_id,
                index,
                element,
            })
        }
        Op::SetElementPosition { id, x, y, .. } => {
            let index = scene.index_of(&id)?;
            let ElementKind::Rect(rect) = &mut scene.elements[index].kind;
            let (old_x, old_y) = (rect.x, rect.y);
            rect.x = x;
            rect.y = y;
            Ok(Op::SetElementPosition {
                scene: scene_id,
                id,
                x: old_x,
                y: old_y,
            })
        }
        Op::RenameElement { id, name, .. } => {
            let index = scene.index_of(&id)?;
            if let Some(new_name) = &name {
                if !is_valid_element_name(new_name) {
                    return Err(OpError::InvalidName(new_name.clone()));
                }
                if scene.name_taken(new_name, Some(&id)) {
                    return Err(OpError::NameCollision(new_name.clone()));
                }
            }
            let previous = std::mem::replace(&mut scene.elements[index].name, name);
            Ok(Op::RenameElement {
                scene: scene_id,
                id,
                name: previous,
            })
        }
        Op::SetRect { id, rect, .. } => {
            let index = scene.index_of(&id)?;
            rect.validate()?;
            let ElementKind::Rect(current) = &mut scene.elements[index].kind;
            let previous = std::mem::replace(current, rect);
            Ok(Op::SetRect {
                scene: scene_id,
                id,
                rect: previous,
            })
        }
        _ => Err(OpError::NotPreviewable),
    }
}

impl Document {
    /// Applies `op` and returns its inverse. On error the document is unchanged.
    pub fn apply(&mut self, op: Op) -> Result<Op, OpError> {
        match op {
            Op::InsertElement { .. }
            | Op::RemoveElement { .. }
            | Op::SetElementPosition { .. }
            | Op::RenameElement { .. }
            | Op::SetRect { .. } => {
                let index = self.scene_index(op.scene().expect("element ops name a scene"))?;
                apply_element_op(&mut self.scenes[index], op)
            }
            Op::InsertScene { index, scene } => {
                if index > self.scenes.len() {
                    return Err(OpError::IndexOutOfRange);
                }
                scene.validate()?;
                if self.scene(scene.id()).is_some() {
                    return Err(OpError::DuplicateScene(scene.id.to_string()));
                }
                if self.scenes.iter().any(|s| s.name == scene.name) {
                    return Err(OpError::NameCollision(scene.name.clone()));
                }
                let id = scene.id.clone();
                self.scenes.insert(index, scene);
                Ok(Op::RemoveScene { id })
            }
            Op::RemoveScene { id } => {
                let index = self.scene_index(&id)?;
                if self.scenes.len() == 1 {
                    return Err(OpError::LastScene);
                }
                let scene = self.scenes.remove(index);
                Ok(Op::InsertScene { index, scene })
            }
            Op::MoveScene { id, index } => {
                let from = self.scene_index(&id)?;
                if index >= self.scenes.len() {
                    return Err(OpError::IndexOutOfRange);
                }
                let scene = self.scenes.remove(from);
                self.scenes.insert(index, scene);
                Ok(Op::MoveScene { id, index: from })
            }
            Op::RenameScene { id, name } => {
                let index = self.scene_index(&id)?;
                if !is_valid_scene_name(&name) {
                    return Err(OpError::InvalidName(name));
                }
                if self.scenes.iter().any(|s| s.name == name && s.id != id) {
                    return Err(OpError::NameCollision(name));
                }
                let previous = std::mem::replace(&mut self.scenes[index].name, name);
                Ok(Op::RenameScene { id, name: previous })
            }
            Op::ReplaceScene { scene } => {
                let index = self.scene_index(scene.id())?;
                scene.validate()?;
                if self
                    .scenes
                    .iter()
                    .any(|s| s.name == scene.name && s.id != scene.id)
                {
                    return Err(OpError::NameCollision(scene.name.clone()));
                }
                let previous = std::mem::replace(&mut self.scenes[index], scene);
                Ok(Op::ReplaceScene { scene: previous })
            }
            Op::SetProjectSettings { settings } => {
                let previous = std::mem::replace(&mut self.settings, settings);
                Ok(Op::SetProjectSettings { settings: previous })
            }
        }
    }

    /// Returns a copy of one scene with `ops` applied, leaving the document
    /// unchanged. Uses the same logic as `apply`.
    pub fn preview_scene(&self, scene: &SceneId, ops: &[Op]) -> Result<Scene, OpError> {
        let index = self.scene_index(scene)?;
        let mut preview = self.scenes[index].clone();
        for op in ops {
            if op.scene() != Some(scene) {
                return Err(OpError::NotPreviewable);
            }
            apply_element_op(&mut preview, op.clone())?;
        }
        Ok(preview)
    }
}
