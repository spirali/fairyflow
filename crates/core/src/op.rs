//! The operation layer: every document change is an `Op` with a computed inverse.

use crate::coord::Coord;
use crate::eval::ResolvedScene;
use crate::ids::{ElementId, SceneId, is_valid_element_name, is_valid_scene_name};
use crate::markup::MarkupError;
use crate::model::{Document, Element, ElementKind, Placement, Scene, Settings};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    InsertElement {
        scene: SceneId,
        /// The containing group or stack; `None` for the top level.
        parent: Option<ElementId>,
        index: usize,
        element: Element,
    },
    RemoveElement {
        scene: SceneId,
        id: ElementId,
    },
    ReparentElement {
        scene: SceneId,
        id: ElementId,
        parent: Option<ElementId>,
        index: usize,
    },
    SetPlacement {
        scene: SceneId,
        id: ElementId,
        placement: Placement,
    },
    RenameElement {
        scene: SceneId,
        id: ElementId,
        name: Option<String>,
    },
    SetElementKind {
        scene: SceneId,
        id: ElementId,
        kind: ElementKind,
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
    #[error("elements depend on each other in a cycle: {0}")]
    ReferenceCycle(String),
    #[error("{0}")]
    InvalidMarkup(MarkupError),
    #[error("{0}")]
    InvalidRelation(String),
    #[error("a {0} cannot contain other elements")]
    CannotHaveChildren(String),
    #[error("a stack positions its children, so a child cannot be placed")]
    PlacementInStack,
    #[error("{0} is still used by the relation of {1}")]
    StillReferenced(String, String),
    #[error("an element cannot be moved inside itself")]
    IntoItself,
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
            | Op::ReparentElement { scene, .. }
            | Op::SetPlacement { scene, .. }
            | Op::RenameElement { scene, .. }
            | Op::SetElementKind { scene, .. } => Some(scene),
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
                | Op::ReparentElement { .. }
                | Op::SetPlacement { .. }
                | Op::RenameElement { .. }
                | Op::SetElementKind { .. }
                | Op::ReplaceScene { .. }
        )
    }
}

/// The parent and index of `id`.
fn position_of(scene: &Scene, id: &ElementId) -> Result<(Option<ElementId>, usize), OpError> {
    scene
        .locate(id)
        .map(|(parent, index)| (parent.map(|p| p.id.clone()), index))
        .ok_or_else(|| OpError::UnknownElement(id.to_string()))
}

fn in_stack(scene: &Scene, parent: Option<&ElementId>) -> bool {
    parent
        .and_then(|id| scene.element(id))
        .is_some_and(|p| matches!(p.kind, ElementKind::Stack(_)))
}

/// Refuses removing `id` while something outside it still relates to it.
fn check_not_referenced(scene: &Scene, id: &ElementId) -> Result<(), OpError> {
    let mut user = None;
    scene.walk(&mut |e| {
        if let Placement::Relative(relative) = &e.placement
            && let Some(target) = relative.reference.element_id()
            && scene.is_within(target, id)
            && !scene.is_within(&e.id, id)
        {
            user = Some((target.clone(), e.id.clone()));
        }
    });
    match user {
        Some((target, user)) => Err(OpError::StillReferenced(
            target.to_string(),
            user.to_string(),
        )),
        None => Ok(()),
    }
}

fn apply_element_op(scene: &mut Scene, op: Op) -> Result<Op, OpError> {
    let scene_id = scene.id.clone();
    match op {
        Op::InsertElement {
            parent,
            index,
            element,
            ..
        } => {
            let mut after = scene.clone();
            let siblings = after.children_mut(parent.as_ref())?;
            if index > siblings.len() {
                return Err(OpError::IndexOutOfRange);
            }
            let id = element.id.clone();
            siblings.insert(index, element);
            after.validate()?;
            *scene = after;
            Ok(Op::RemoveElement {
                scene: scene_id,
                id,
            })
        }
        Op::RemoveElement { id, .. } => {
            let (parent, index) = position_of(scene, &id)?;
            check_not_referenced(scene, &id)?;
            let element = scene.children_mut(parent.as_ref())?.remove(index);
            Ok(Op::InsertElement {
                scene: scene_id,
                parent,
                index,
                element,
            })
        }
        Op::ReparentElement {
            id, parent, index, ..
        } => {
            let (old_parent, old_index) = position_of(scene, &id)?;
            if let Some(target) = &parent
                && scene.is_within(target, &id)
            {
                return Err(OpError::IntoItself);
            }
            let mut after = scene.clone();
            let element = after.children_mut(old_parent.as_ref())?.remove(old_index);
            let siblings = after.children_mut(parent.as_ref())?;
            if index > siblings.len() {
                return Err(OpError::IndexOutOfRange);
            }
            siblings.insert(index, element);
            after.validate()?;
            *scene = after;
            Ok(Op::ReparentElement {
                scene: scene_id,
                id,
                parent: old_parent,
                index: old_index,
            })
        }
        Op::SetPlacement { id, placement, .. } => {
            let (parent, _) = position_of(scene, &id)?;
            if in_stack(scene, parent.as_ref()) {
                return Err(OpError::PlacementInStack);
            }
            placement.validate()?;
            let relative = placement.is_relative();
            let mut previous = std::mem::replace(&mut scene.element_mut(&id)?.placement, placement);
            if relative && let Err(error) = scene.validate_relations() {
                std::mem::swap(&mut scene.element_mut(&id)?.placement, &mut previous);
                return Err(error);
            }
            Ok(Op::SetPlacement {
                scene: scene_id,
                id,
                placement: previous,
            })
        }
        Op::RenameElement { id, name, .. } => {
            scene.element_mut(&id)?;
            if let Some(new_name) = &name {
                if !is_valid_element_name(new_name) {
                    return Err(OpError::InvalidName(new_name.clone()));
                }
                if scene.name_taken(new_name, Some(&id)) {
                    return Err(OpError::NameCollision(new_name.clone()));
                }
            }
            let previous = std::mem::replace(&mut scene.element_mut(&id)?.name, name);
            Ok(Op::RenameElement {
                scene: scene_id,
                id,
                name: previous,
            })
        }
        Op::SetElementKind { id, kind, .. } => {
            kind.validate()?;
            let element = scene.element_mut(&id)?;
            if !element.children.is_empty() && !kind.can_have_children() {
                return Err(OpError::CannotHaveChildren(kind.name().to_string()));
            }
            let mut previous = std::mem::replace(&mut element.kind, kind);
            // A stack refuses related children, and a group's transform decides
            // whether its children depend on its size.
            let checked = scene
                .element_mut(&id)?
                .validate_own()
                .and_then(|()| scene.validate_relations());
            if let Err(error) = checked {
                std::mem::swap(&mut scene.element_mut(&id)?.kind, &mut previous);
                return Err(error);
            }
            Ok(Op::SetElementKind {
                scene: scene_id,
                id,
                kind: previous,
            })
        }
        _ => Err(OpError::NotPreviewable),
    }
}

/// The ops that give every element relating to one of `removed` a fixed
/// position, where it is now, so the removal leaves no broken relation.
pub fn bake_dependents(scene: &Scene, resolved: &ResolvedScene, removed: &[ElementId]) -> Vec<Op> {
    let inside = |id: &ElementId| removed.iter().any(|r| scene.is_within(id, r));
    let mut ops = Vec::new();
    scene.walk(&mut |e| {
        let Placement::Relative(relative) = &e.placement else {
            return;
        };
        if inside(&e.id) || !relative.reference.element_id().is_some_and(inside) {
            return;
        }
        let Some(current) = resolved.get(&e.id) else {
            return;
        };
        if let (Ok(x), Ok(y)) = (
            Coord::from_f64(current.local.x),
            Coord::from_f64(current.local.y),
        ) {
            ops.push(Op::SetPlacement {
                scene: scene.id.clone(),
                id: e.id.clone(),
                placement: Placement::at(x, y),
            });
        }
    });
    ops
}

impl Document {
    /// Applies `op` and returns its inverse. On error the document is unchanged.
    pub fn apply(&mut self, op: Op) -> Result<Op, OpError> {
        match op {
            Op::InsertElement { .. }
            | Op::RemoveElement { .. }
            | Op::ReparentElement { .. }
            | Op::SetPlacement { .. }
            | Op::RenameElement { .. }
            | Op::SetElementKind { .. } => {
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
