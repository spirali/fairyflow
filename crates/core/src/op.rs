//! The operation layer: every document change is an `Op` with a computed inverse.

use crate::color::ColorRef;
use crate::coord::Coord;
use crate::coord::Ratio;
use crate::eval::ResolvedScene;
use crate::ids::{ElementId, SceneId, SegmentId, is_valid_element_name, is_valid_scene_name};
use crate::markup::MarkupError;
use crate::model::{
    Document, Element, ElementKind, Lifetime, Placement, Scene, Segment, Settings, Transform,
};
use crate::track::{Key, Property, Track, Value};
use thiserror::Error;

// Ops are short-lived and few, so a large variant costs nothing worth boxing for.
#[allow(clippy::large_enum_variant)]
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
    SetTransform {
        scene: SceneId,
        id: ElementId,
        transform: Transform,
    },
    SetLifetime {
        scene: SceneId,
        id: ElementId,
        lifetime: Lifetime,
    },
    SetTrack {
        scene: SceneId,
        id: ElementId,
        property: Property,
        track: Track,
    },
    InsertSegment {
        scene: SceneId,
        index: usize,
        segment: Segment,
    },
    RemoveSegment {
        scene: SceneId,
        id: SegmentId,
    },
    RenameCue {
        scene: SceneId,
        id: SegmentId,
        name: Option<String>,
    },
    /// Sets a segment's own length, so it can end after its latest key.
    SetSegmentLength {
        scene: SceneId,
        id: SegmentId,
        min_ms: Option<u32>,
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
    /// Sets a scene's own background, or `None` for the project's.
    SetSceneBackground {
        id: SceneId,
        background: Option<ColorRef>,
    },
    SetProjectSettings {
        settings: Settings,
    },
}

#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum OpError {
    #[error("unknown color \"{0}\" (no such project color)")]
    UnknownColor(String),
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
    #[error("a path with arrow heads needs a stroke")]
    HeadsNeedStroke,
    #[error("a scene with ID {0} already exists")]
    DuplicateScene(String),
    #[error("elements depend on each other in a cycle: {0}")]
    ReferenceCycle(String),
    #[error("give {0} a fixed size (w and h) to place, align or size its children by it")]
    NeedsFixedSize(String),
    #[error("{0}")]
    InvalidMarkup(MarkupError),
    #[error("{0}")]
    InvalidRelation(String),
    #[error("a {0} cannot contain other elements")]
    CannotHaveChildren(String),
    #[error("a row or column positions its children, so a child cannot be placed")]
    PlacementInStack,
    #[error("{0} is still used by the relation of {1}")]
    StillReferenced(String, String),
    #[error("an element cannot be moved inside itself")]
    IntoItself,
    #[error("a cue cannot go at the start of a segment with animation")]
    CueAtSegmentStart,
    #[error("the last segment has no cue to delete")]
    NoCueHere,
    #[error("no segment with ID {0}")]
    UnknownSegment(String),
    #[error("segment {0} already exists")]
    DuplicateSegment(String),
    #[error("a scene must keep at least one segment")]
    LastSegment,
    #[error("{0} must keep the same number of nodes in every keyframe")]
    ShapeMismatch(String),
    #[error("the last segment has no closing cue")]
    CueOnLastSegment,
    #[error("segment {0} is still used by {1}")]
    SegmentInUse(String, String),
    #[error("an element cannot die before it is born")]
    LifetimeOutOfOrder,
    #[error("a {1} has no {0}")]
    PropertyNotOnKind(String, String),
    #[error("a key has a value {0} cannot take")]
    InvalidKey(String),
    #[error("the keys of {0} are out of order")]
    KeysOutOfOrder(String),
    /// A keyframe edit named a key that does not exist; the text says which.
    #[error("{0}")]
    UnknownKey(String),
    #[error("two {0} keyframes would fall on one frame")]
    KeysWouldMerge(String),
    #[error("there is no time after the playhead to remove")]
    NoTimeToRemove,
    #[error("this change cannot be previewed")]
    NotPreviewable,
    #[error("the document cannot be changed while prologue.py loads")]
    ReadOnly,
    #[error("there is nothing to copy")]
    NothingToCopy,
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
            | Op::SetElementKind { scene, .. }
            | Op::SetTransform { scene, .. }
            | Op::SetLifetime { scene, .. }
            | Op::SetTrack { scene, .. }
            | Op::InsertSegment { scene, .. }
            | Op::RemoveSegment { scene, .. }
            | Op::RenameCue { scene, .. }
            | Op::SetSegmentLength { scene, .. } => Some(scene),
            Op::InsertScene { scene, .. } | Op::ReplaceScene { scene } => Some(scene.id()),
            Op::RemoveScene { id }
            | Op::MoveScene { id, .. }
            | Op::RenameScene { id, .. }
            | Op::SetSceneBackground { id, .. } => Some(id),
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
                | Op::SetTransform { .. }
                | Op::SetLifetime { .. }
                | Op::SetTrack { .. }
                | Op::InsertSegment { .. }
                | Op::RemoveSegment { .. }
                | Op::RenameCue { .. }
                | Op::SetSegmentLength { .. }
                | Op::ReplaceScene { .. }
                | Op::SetSceneBackground { .. }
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
        .is_some_and(|p| p.kind.lays_out())
}

/// Refuses removing `id` while something outside it still relates to it.
fn check_not_referenced(scene: &Scene, id: &ElementId) -> Result<(), OpError> {
    let mut user = None;
    scene.walk(&mut |e| {
        for relative in e.relations() {
            if let Some(target) = relative.reference.element_id()
                && scene.is_within(target, id)
                && !scene.is_within(&e.id, id)
            {
                user = Some((target.clone(), e.id.clone()));
            }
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

fn element_using_segment(scene: &Scene, id: &SegmentId) -> Option<ElementId> {
    let mut user = None;
    scene.walk(&mut |e| {
        let in_lifetime =
            e.lifetime.from.as_ref() == Some(id) || e.lifetime.to.as_ref() == Some(id);
        if in_lifetime || e.tracks.values().flatten().any(|k| &k.seg == id) {
            user = Some(e.id.clone());
        }
    });
    user
}

pub(crate) fn apply_element_op(scene: &mut Scene, op: Op) -> Result<Op, OpError> {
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
            // A row or column places its children, so a relation there would be ignored. A stored
            // position or an own alignment is kept for when the child leaves, or used across.
            if in_stack(scene, parent.as_ref()) && placement.is_relative() {
                return Err(OpError::PlacementInStack);
            }
            placement.validate()?;
            crate::model::check_own_anchor(
                &scene
                    .element(&id)
                    .ok_or_else(|| OpError::UnknownElement(id.to_string()))?
                    .kind,
                &placement,
            )?;
            let mut previous = std::mem::replace(&mut scene.element_mut(&id)?.placement, placement);
            // Not only relations: an automatic placement makes a position depend on the
            // element's size, which can close a cycle through relations inside it.
            if let Err(error) = scene.validate_relations() {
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
        Op::SetTransform { id, transform, .. } => {
            transform.validate()?;
            let mut previous = std::mem::replace(&mut scene.element_mut(&id)?.transform, transform);
            // A transform decides whether a group's position depends on its size.
            if let Err(error) = scene.validate_relations() {
                std::mem::swap(&mut scene.element_mut(&id)?.transform, &mut previous);
                return Err(error);
            }
            Ok(Op::SetTransform {
                scene: scene_id,
                id,
                transform: previous,
            })
        }
        Op::SetLifetime { id, lifetime, .. } => {
            scene.validate_lifetime(&lifetime)?;
            let previous = std::mem::replace(&mut scene.element_mut(&id)?.lifetime, lifetime);
            Ok(Op::SetLifetime {
                scene: scene_id,
                id,
                lifetime: previous,
            })
        }
        Op::SetTrack {
            id,
            property,
            track,
            ..
        } => {
            let kind = &scene
                .element(&id)
                .ok_or_else(|| OpError::UnknownElement(id.to_string()))?
                .kind;
            if !property.applies_to(kind) {
                return Err(OpError::PropertyNotOnKind(
                    property.name().to_string(),
                    kind.name().to_string(),
                ));
            }
            let (parent, _) = position_of(scene, &id)?;
            if property.is_position() && in_stack(scene, parent.as_ref()) {
                return Err(OpError::PlacementInStack);
            }
            crate::track::validate_track(property, &track, &scene.segment_order())?;
            let element = scene.element_mut(&id)?;
            let previous = if track.is_empty() {
                element.tracks.remove(&property)
            } else {
                element.tracks.insert(property, track)
            };
            // A shape key must match the element's node count.
            let checked = scene
                .element_mut(&id)?
                .validate_own()
                .and_then(|()| scene.validate_relations());
            if let Err(error) = checked {
                let element = scene.element_mut(&id)?;
                match previous {
                    Some(track) => {
                        element.tracks.insert(property, track);
                    }
                    None => {
                        element.tracks.remove(&property);
                    }
                }
                return Err(error);
            }
            Ok(Op::SetTrack {
                scene: scene_id,
                id,
                property,
                track: previous.unwrap_or_default(),
            })
        }
        Op::InsertSegment { index, segment, .. } => {
            if index > scene.segments.len() {
                return Err(OpError::IndexOutOfRange);
            }
            let id = segment.id.clone();
            scene.segments.insert(index, segment);
            if let Err(error) = scene.validate() {
                scene.segments.remove(index);
                return Err(error);
            }
            Ok(Op::RemoveSegment {
                scene: scene_id,
                id,
            })
        }
        Op::RemoveSegment { id, .. } => {
            let index = scene
                .segment_index(&id)
                .ok_or_else(|| OpError::UnknownSegment(id.to_string()))?;
            if let Some(user) = element_using_segment(scene, &id) {
                return Err(OpError::SegmentInUse(id.to_string(), user.to_string()));
            }
            let segment = scene.segments.remove(index);
            if let Err(error) = scene.validate() {
                scene.segments.insert(index, segment);
                return Err(error);
            }
            Ok(Op::InsertSegment {
                scene: scene_id,
                index,
                segment,
            })
        }
        Op::RenameCue { id, name, .. } => {
            let index = scene
                .segment_index(&id)
                .ok_or_else(|| OpError::UnknownSegment(id.to_string()))?;
            let previous = std::mem::replace(&mut scene.segments[index].cue, name);
            if let Err(error) = scene.validate() {
                scene.segments[index].cue = previous;
                return Err(error);
            }
            Ok(Op::RenameCue {
                scene: scene_id,
                id,
                name: previous,
            })
        }
        Op::SetSegmentLength { id, min_ms, .. } => {
            let index = scene
                .segment_index(&id)
                .ok_or_else(|| OpError::UnknownSegment(id.to_string()))?;
            let previous = std::mem::replace(&mut scene.segments[index].min_ms, min_ms);
            Ok(Op::SetSegmentLength {
                scene: scene_id,
                id,
                min_ms: previous,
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
        if let Some(op) = bake_arrow_end(scene, resolved, e, &inside) {
            ops.extend(op);
        }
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
            // A relation's position tracks hold its offset, so keep the motion.
            let slot = |property| {
                crate::timeline::value_at(scene, e, property, resolved.at, &[])
                    .as_number()
                    .unwrap_or_default()
            };
            let shift_x = x.to_f64() - slot(Property::X);
            let shift_y = y.to_f64() - slot(Property::Y);
            for (property, shift) in [(Property::X, shift_x), (Property::Y, shift_y)] {
                let Some(track) = e.tracks.get(&property) else {
                    continue;
                };
                let moved = track
                    .iter()
                    .map(|key| {
                        let value = key.v.as_number().unwrap_or_default() + shift;
                        Key {
                            v: Value::Number(Ratio::from_f64(value).unwrap_or(Ratio::ZERO)),
                            ..key.clone()
                        }
                    })
                    .collect();
                ops.push(Op::SetTrack {
                    scene: scene.id.clone(),
                    id: e.id.clone(),
                    property,
                    track: moved,
                });
            }
        }
    });
    ops
}

/// The ops fixing a pinned path's end where it is now, when its target goes.
fn bake_arrow_end(
    scene: &Scene,
    resolved: &ResolvedScene,
    e: &Element,
    inside: &dyn Fn(&ElementId) -> bool,
) -> Option<Vec<Op>> {
    let ElementKind::Path(path) = &e.kind else {
        return None;
    };
    let Placement::Relative(relative) = &path.end.as_ref()?.placement else {
        return None;
    };
    if inside(&e.id) || !relative.reference.element_id().is_some_and(inside) {
        return None;
    }
    let current = resolved.get(&e.id)?;
    let crate::eval::ResolvedKind::Path {
        ends: Some(ends), ..
    } = &current.kind
    else {
        return None;
    };
    let (wx, wy) = current.transform.apply(ends.end.0, ends.end.1);
    let (px, py) = resolved
        .parent_transform(current)
        .inverse()
        .map_or((wx, wy), |i| i.apply(wx, wy));
    let (x, y) = (Coord::from_f64(px).ok()?, Coord::from_f64(py).ok()?);
    let mut fixed = path.clone();
    if let Some(end) = &mut fixed.end {
        end.placement = Placement::at(x, y);
    }
    let mut ops = vec![Op::SetElementKind {
        scene: scene.id.clone(),
        id: e.id.clone(),
        kind: ElementKind::Path(fixed),
    }];
    // The end's tracks held offsets from the target, so keep the motion.
    let slot = |property| {
        crate::timeline::value_at(scene, e, property, resolved.at, &[])
            .as_number()
            .unwrap_or_default()
    };
    for (property, now) in [(Property::EndX, px), (Property::EndY, py)] {
        let Some(track) = e.tracks.get(&property) else {
            continue;
        };
        let shift = now - slot(property);
        let moved = track
            .iter()
            .map(|key| Key {
                v: Value::Number(
                    Ratio::from_f64(key.v.as_number().unwrap_or_default() + shift)
                        .unwrap_or(Ratio::ZERO),
                ),
                ..key.clone()
            })
            .collect();
        ops.push(Op::SetTrack {
            scene: scene.id.clone(),
            id: e.id.clone(),
            property,
            track: moved,
        });
    }
    Some(ops)
}

impl Document {
    /// Applies `op` and returns its inverse. On error the document is unchanged.
    ///
    /// Every color name in the changed scene (or, for new settings, anywhere) must be a project
    /// color afterwards (feature 015, R-08).
    pub fn apply(&mut self, op: Op) -> Result<Op, OpError> {
        let touched = match &op {
            Op::SetProjectSettings { .. } => None,
            other => Some(other.scene().cloned()),
        };
        let inverse = self.apply_unchecked(op)?;
        let unknown = match touched {
            Some(Some(id)) => self
                .scene(&id)
                .and_then(|scene| scene.unknown_color(&self.settings.colors)),
            Some(None) => None,
            None => self.settings.unknown_color().or_else(|| {
                self.scenes
                    .iter()
                    .find_map(|scene| scene.unknown_color(&self.settings.colors))
            }),
        };
        if let Some(name) = unknown {
            self.apply_unchecked(inverse)
                .expect("an op's inverse always applies");
            return Err(OpError::UnknownColor(name));
        }
        Ok(inverse)
    }

    fn apply_unchecked(&mut self, op: Op) -> Result<Op, OpError> {
        match op {
            Op::InsertElement { .. }
            | Op::RemoveElement { .. }
            | Op::ReparentElement { .. }
            | Op::SetPlacement { .. }
            | Op::RenameElement { .. }
            | Op::SetElementKind { .. }
            | Op::SetTransform { .. }
            | Op::SetLifetime { .. }
            | Op::SetTrack { .. }
            | Op::InsertSegment { .. }
            | Op::RemoveSegment { .. }
            | Op::RenameCue { .. }
            | Op::SetSegmentLength { .. } => {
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
            Op::SetSceneBackground { id, background } => {
                let index = self.scene_index(&id)?;
                let previous = std::mem::replace(&mut self.scenes[index].background, background);
                Ok(Op::SetSceneBackground {
                    id,
                    background: previous,
                })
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
