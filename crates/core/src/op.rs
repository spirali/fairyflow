//! The operation layer: every document change is an `Op` with a computed inverse.

use crate::color::ColorRef;
use crate::component::ComponentBake;
use crate::expr::Expr;
use crate::ids::{ElementId, SceneId, SegmentId, is_valid_element_name, is_valid_scene_name};
use crate::markup::MarkupError;
use crate::model::{
    Document, Element, ElementKind, Lifetime, Placement, Port, Scene, Segment, Settings, Transform,
    VarValue, Variable,
};
use crate::style::{
    StyleProps, builtin_style_for, is_builtin, materialize_element, materialize_tree,
};
use crate::track::{PropKey, Property, Track};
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
    /// Gives an element the name the user chose, or removes it with `None`.
    RenameElement {
        scene: SceneId,
        id: ElementId,
        name: Option<String>,
    },
    /// Binds a property to an expression, or unbinds it with `None`. The caller removes the
    /// property's keys first (in the same transaction): a property has keys or an expression.
    SetExpression {
        scene: SceneId,
        element: ElementId,
        key: PropKey,
        expr: Option<Expr>,
    },
    /// Sets, replaces or removes (`None`) a variable. `owner` is a group, or `None` for the
    /// slide.
    SetVariable {
        scene: SceneId,
        owner: Option<ElementId>,
        name: String,
        var: Option<Variable>,
    },
    /// Replaces the keys of a keyed variable, as `SetTrack` does for a property.
    SetVariableTrack {
        scene: SceneId,
        owner: Option<ElementId>,
        name: String,
        track: Track,
    },
    /// Replaces a component's stored output: the only op that changes anything inside one.
    SetComponentOutput {
        scene: SceneId,
        id: ElementId,
        children: Vec<Element>,
        ports: Vec<Port>,
        bake: Option<ComponentBake>,
    },
    /// Replaces an element's kind. Its appearance fields are ignored: they follow from the
    /// element's style link.
    SetElementKind {
        scene: SceneId,
        id: ElementId,
        kind: ElementKind,
    },
    /// Replaces an element's style link: the style it names and the properties set on it.
    SetElementStyle {
        scene: SceneId,
        id: ElementId,
        style: Option<String>,
        own: StyleProps,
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
    #[error("no style \"{0}\"")]
    UnknownStyle(String),
    /// A style cannot take a name another style has.
    #[error("a style already has the name \"{0}\"")]
    StyleInUse(String),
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
    #[error("heads: a path with arrow heads needs a stroke")]
    HeadsNeedStroke,
    /// A value a member cannot take; the message starts with the member's name, whichever entry
    /// point the edit came from (feature 024, FR-011).
    #[error("{member}: {reason}")]
    InvalidValue {
        member: &'static str,
        reason: String,
    },
    #[error("a scene with ID {0} already exists")]
    DuplicateScene(String),
    #[error("expressions depend on each other in a cycle: {0}")]
    ReferenceCycle(String),
    #[error("{0}")]
    InvalidMarkup(MarkupError),
    #[error("no variable called \"{0}\"")]
    UnknownVariable(String),
    #[error("{0}")]
    InvalidBinding(String),
    #[error("a {0} cannot contain other elements")]
    CannotHaveChildren(String),
    #[error("the inside of component `{0}` changes only through its parameters")]
    InsideComponent(String),
    #[error("a component cannot contain another component")]
    NestedComponent,
    #[error("a row or column positions its children, so a child cannot be placed")]
    PlacementInStack,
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

/// Something a command removed that its author did not name, because the thing it belonged to
/// changed (feature 024, FR-017a). The editor offers Undo exactly when a command has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SideEffect {
    /// An expression binding of `element`'s `member` was dropped.
    BindingDropped { element: ElementId, member: String },
}

impl OpError {
    /// A member that must have a value was given none: `None` for a text or code style field.
    pub fn missing_value(member: &'static str) -> OpError {
        OpError::InvalidValue {
            member,
            reason: "a value is needed".to_string(),
        }
    }

    /// A size set to automatic on a kind whose size cannot be.
    pub fn automatic_size(member: &'static str, kind: &str) -> OpError {
        OpError::InvalidValue {
            member,
            reason: format!("a {kind}'s size cannot be automatic"),
        }
    }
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
            | Op::SetExpression { scene, .. }
            | Op::SetVariable { scene, .. }
            | Op::SetVariableTrack { scene, .. }
            | Op::SetComponentOutput { scene, .. }
            | Op::SetElementKind { scene, .. }
            | Op::SetElementStyle { scene, .. }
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

    /// Whether this op changes the elements, variables or segments of one scene, which
    /// `Document::preview_scene` can apply (as opposed to the scene's own name, background or
    /// place in the project).
    pub fn is_element_op(&self) -> bool {
        matches!(
            self,
            Op::InsertElement { .. }
                | Op::RemoveElement { .. }
                | Op::ReparentElement { .. }
                | Op::SetPlacement { .. }
                | Op::RenameElement { .. }
                | Op::SetExpression { .. }
                | Op::SetVariable { .. }
                | Op::SetVariableTrack { .. }
                | Op::SetComponentOutput { .. }
                | Op::SetElementKind { .. }
                | Op::SetElementStyle { .. }
                | Op::SetTransform { .. }
                | Op::SetLifetime { .. }
                | Op::SetTrack { .. }
                | Op::InsertSegment { .. }
                | Op::RemoveSegment { .. }
                | Op::RenameCue { .. }
                | Op::SetSegmentLength { .. }
        )
    }

    /// Whether this op changes the content of a scene file.
    pub fn changes_scene_content(&self) -> bool {
        // The element ops, plus the two that replace a scene's content or background (feature
        // 024: derived from `is_element_op` instead of a second list).
        self.is_element_op()
            || matches!(
                self,
                Op::ReplaceScene { .. } | Op::SetSceneBackground { .. }
            )
    }
}

/// The parent and index of `id`.
fn position_of(scene: &Scene, id: &ElementId) -> Result<(Option<ElementId>, usize), OpError> {
    scene
        .locate(id)
        .map(|(parent, index)| (parent.map(|p| p.id), index))
        .ok_or_else(|| OpError::UnknownElement(id.to_string()))
}

fn in_stack(scene: &Scene, parent: Option<&ElementId>) -> bool {
    parent
        .and_then(|id| scene.element(id))
        .is_some_and(|p| p.kind.lays_out())
}

fn element_using_segment(scene: &Scene, id: &SegmentId) -> Option<ElementId> {
    let mut user = None;
    scene.walk(&mut |e| {
        let in_lifetime =
            e.lifetime.from.as_ref() == Some(id) || e.lifetime.to.as_ref() == Some(id);
        if in_lifetime || e.tracks.values().flatten().any(|k| &k.seg == id) {
            user = Some(e.id);
        }
    });
    user
}

/// The name of the component that `id` is inside of (`include_self`: or is), if any.
/// What part of a scene an op can have given a new color name. Color names are read from
/// element kinds and tracks (`model::color_names`).
enum ColorCheck {
    Nothing,
    /// The element, and with `true` everything inside it.
    Element(ElementId, bool),
    Scene,
}

fn color_check(op: &Op) -> ColorCheck {
    match op {
        Op::InsertElement { element, .. } => ColorCheck::Element(*element.id(), true),
        Op::SetComponentOutput { id, .. } => ColorCheck::Element(*id, true),
        Op::SetElementKind { id, .. }
        | Op::SetElementStyle { id, .. }
        | Op::SetTrack { id, .. } => ColorCheck::Element(*id, false),
        Op::RemoveElement { .. }
        | Op::ReparentElement { .. }
        | Op::SetPlacement { .. }
        | Op::RenameElement { .. }
        | Op::SetExpression { .. }
        | Op::SetVariable { .. }
        | Op::SetVariableTrack { .. }
        | Op::SetTransform { .. }
        | Op::SetLifetime { .. }
        | Op::InsertSegment { .. }
        | Op::RemoveSegment { .. }
        | Op::RenameCue { .. }
        | Op::SetSegmentLength { .. } => ColorCheck::Nothing,
        _ => ColorCheck::Scene,
    }
}

fn unknown_color_in(
    element: &crate::model::Element,
    subtree: bool,
    settings: &Settings,
) -> Option<String> {
    let mut found = None;
    let mut check = |e: &crate::model::Element| {
        crate::model::color_names(e, |name| {
            if found.is_none() && !settings.defines(&ColorRef::Named(name.to_string())) {
                found = Some(name.to_string());
            }
        });
    };
    if subtree {
        element.walk(&mut check);
    } else {
        check(element);
    }
    found
}

impl From<crate::coord::CoordError> for OpError {
    /// A coordinate out of range is invalid geometry.
    fn from(_: crate::coord::CoordError) -> OpError {
        OpError::InvalidGeometry
    }
}

pub fn component_above(scene: &Scene, id: &ElementId, include_self: bool) -> Option<String> {
    let mut found = None;
    let mut at = *id;
    if include_self
        && let Some(element) = scene.element(&at)
        && matches!(element.kind, ElementKind::Component(_))
    {
        found = Some(element.label().to_string());
    }
    while let Some((Some(parent), _)) = scene.locate(&at) {
        if matches!(parent.kind, ElementKind::Component(_)) {
            found = Some(parent.label().to_string());
        }
        at = parent.id;
    }
    found
}

/// Refuses an op aimed inside a component (research R-02). Only `SetComponentOutput` may change
/// the inside, and the op layer is the one place that holds this rule.
fn check_lock(scene: &Scene, op: &Op) -> Result<(), OpError> {
    // The element the op changes, and the parent it adds to or removes from.
    let (target, container): (Option<&ElementId>, Option<&ElementId>) = match op {
        Op::RemoveElement { id, .. }
        | Op::RenameElement { id, .. }
        | Op::SetPlacement { id, .. }
        | Op::SetElementKind { id, .. }
        | Op::SetElementStyle { id, .. }
        | Op::SetTransform { id, .. }
        | Op::SetLifetime { id, .. }
        | Op::SetTrack { id, .. } => (Some(id), None),
        Op::SetExpression { element, .. } => (Some(element), None),
        Op::SetVariable { owner, .. } | Op::SetVariableTrack { owner, .. } => {
            (owner.as_ref(), None)
        }
        Op::InsertElement { parent, .. } => (None, parent.as_ref()),
        Op::ReparentElement { id, parent, .. } => (Some(id), parent.as_ref()),
        _ => return Ok(()),
    };
    if let Some(id) = target
        && let Some(name) = component_above(scene, id, false)
    {
        return Err(OpError::InsideComponent(name));
    }
    if let Some(id) = container
        && let Some(name) = component_above(scene, id, true)
    {
        return Err(OpError::InsideComponent(name));
    }
    Ok(())
}

/// Applies an op on one scene's elements. `settings` give the appearance of the elements the op
/// puts in place or restyles.
pub(crate) fn apply_element_op(
    scene: &mut Scene,
    op: Op,
    settings: &Settings,
) -> Result<Op, OpError> {
    check_lock(scene, &op)?;
    let scene_id = scene.id.clone();
    match op {
        Op::SetComponentOutput {
            id,
            mut children,
            ports,
            bake,
            ..
        } => {
            for child in &mut children {
                materialize_tree(settings, child);
            }
            let mut after = scene.clone();
            let element = after.element_mut(&id)?;
            let ElementKind::Component(component) = &mut element.kind else {
                return Err(OpError::InvalidBinding(format!(
                    "{} is not a component",
                    element.label()
                )));
            };
            let previous_ports = std::mem::replace(&mut component.ports, ports);
            let previous_bake = std::mem::replace(&mut component.bake, bake);
            let previous_children = std::mem::replace(&mut element.children, children);
            after.validate()?;
            *scene = after;
            Ok(Op::SetComponentOutput {
                scene: scene_id,
                id,
                children: previous_children,
                ports: previous_ports,
                bake: previous_bake,
            })
        }
        Op::InsertElement {
            parent,
            index,
            mut element,
            ..
        } => {
            materialize_tree(settings, &mut element);
            // Inserted in place and taken out again if the scene is then invalid, rather than
            // validating a copy (feature 024).
            let siblings = scene.children_mut(parent.as_ref())?;
            if index > siblings.len() {
                return Err(OpError::IndexOutOfRange);
            }
            let id = element.id;
            siblings.insert(index, element);
            if let Err(error) = scene.validate() {
                scene
                    .children_mut(parent.as_ref())
                    .expect("the parent was just found")
                    .remove(index);
                return Err(error);
            }
            Ok(Op::RemoveElement {
                scene: scene_id,
                id,
            })
        }
        Op::RemoveElement { id, .. } => {
            let (parent, index) = position_of(scene, &id)?;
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
            let mut previous = std::mem::replace(&mut scene.element_mut(&id)?.placement, placement);
            // An automatic placement makes a position depend on the element's size, which can
            // close a cycle through expressions inside it.
            let checked = scene
                .element_mut(&id)?
                .validate_own()
                .and_then(|()| scene.validate_relations());
            if let Err(error) = checked {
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
            if let Some(name) = &name {
                if !is_valid_element_name(name) {
                    return Err(OpError::InvalidName(name.clone()));
                }
                let (parent, _) = position_of(scene, &id)?;
                if scene.name_taken(parent.as_ref(), name, Some(&id)) {
                    return Err(OpError::NameCollision(name.clone()));
                }
            }
            let mut previous = std::mem::replace(&mut scene.element_mut(&id)?.name, name);
            // A new name can make an expression read its own element: `path.end = rect1.center`
            // on the path renamed `rect1`.
            if let Err(error) = scene.validate_relations() {
                std::mem::swap(&mut scene.element_mut(&id)?.name, &mut previous);
                return Err(error);
            }
            Ok(Op::RenameElement {
                scene: scene_id,
                id,
                name: previous,
            })
        }
        Op::SetExpression {
            element, key, expr, ..
        } => {
            let (parent, _) = position_of(scene, &element)?;
            if expr.is_some()
                && matches!(key, PropKey::X | PropKey::Y | PropKey::Pos)
                && in_stack(scene, parent.as_ref())
            {
                return Err(OpError::PlacementInStack);
            }
            let mut previous = {
                let target = scene.element_mut(&element)?;
                match expr {
                    Some(expr) => target.exprs.insert(key, expr),
                    None => target.exprs.remove(&key),
                }
            };
            let checked = scene
                .element_mut(&element)?
                .validate_own()
                .and_then(|()| scene.validate_relations());
            if let Err(error) = checked {
                let target = scene.element_mut(&element)?;
                match previous.take() {
                    Some(old) => target.exprs.insert(key, old),
                    None => target.exprs.remove(&key),
                };
                return Err(error);
            }
            Ok(Op::SetExpression {
                scene: scene_id,
                element,
                key,
                expr: previous,
            })
        }
        Op::SetVariable {
            owner, name, var, ..
        } => {
            if !is_valid_element_name(&name) {
                return Err(OpError::InvalidName(name));
            }
            let mut previous = {
                let vars = scene.vars_mut(owner.as_ref())?;
                match var {
                    Some(var) => vars.insert(name.clone(), var),
                    None => vars.remove(&name),
                }
            };
            let mut checked = scene.validate_scope_names(owner.as_ref());
            if checked.is_ok() {
                checked = scene.validate();
            }
            if let Err(error) = checked {
                let vars = scene.vars_mut(owner.as_ref())?;
                match previous.take() {
                    Some(old) => vars.insert(name, old),
                    None => vars.remove(&name),
                };
                return Err(error);
            }
            Ok(Op::SetVariable {
                scene: scene_id,
                owner,
                name,
                var: previous,
            })
        }
        Op::SetVariableTrack {
            owner, name, track, ..
        } => {
            let vars = scene.vars_mut(owner.as_ref())?;
            let Some(variable) = vars.get_mut(&name) else {
                return Err(OpError::UnknownVariable(name));
            };
            let previous = match &variable.value {
                VarValue::Keys(keys) => keys.clone(),
                _ => return Err(OpError::InvalidBinding(format!("{name} has no keys"))),
            };
            variable.value = VarValue::Keys(track);
            if let Err(error) = scene.validate() {
                if let Ok(vars) = scene.vars_mut(owner.as_ref())
                    && let Some(variable) = vars.get_mut(&name)
                {
                    variable.value = VarValue::Keys(previous);
                }
                return Err(error);
            }
            Ok(Op::SetVariableTrack {
                scene: scene_id,
                owner,
                name,
                track: previous,
            })
        }
        Op::SetElementKind { id, kind, .. } => {
            kind.validate()?;
            let element = scene.element_mut(&id)?;
            if !element.children.is_empty() && !kind.can_have_children() {
                return Err(OpError::CannotHaveChildren(kind.name().to_string()));
            }
            let mut previous = std::mem::replace(&mut element.kind, kind);
            materialize_element(settings, element);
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
        Op::SetElementStyle { id, style, own, .. } => {
            let element = scene.element_mut(&id)?;
            if !element.has_style() {
                return Err(OpError::PropertyNotOnKind(
                    "style".to_string(),
                    element.kind.name().to_string(),
                ));
            }
            own.validate_own(&element.kind)?;
            // Naming the built-in style of the kind is the same as naming none.
            let style = style.filter(|s| Some(s.as_str()) != builtin_style_for(&element.kind));
            let previous_style = std::mem::replace(&mut element.style, style);
            let previous_own = std::mem::replace(&mut element.own, own);
            materialize_element(settings, element);
            Ok(Op::SetElementStyle {
                scene: scene_id,
                id,
                style: previous_style,
                own: previous_own,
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
            let id = segment.id;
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

impl Document {
    /// Applies `op` and returns its inverse. On error the document is unchanged.
    ///
    /// Every color name in the changed scene (or, for new settings, anywhere) must be a color
    /// constant afterwards (feature 015, R-08), and a newly chosen style must exist. Colors
    /// named by styles are not checked: an unknown one is drawn in the unknown color.
    pub fn apply(&mut self, op: Op) -> Result<Op, OpError> {
        if let Op::SetElementStyle {
            scene,
            id,
            style: Some(name),
            ..
        } = &op
            && self.settings.style(name).is_none()
            // A built-in style removed from the project still stands for the built-in values.
            && !is_builtin(name)
            && let Some(element) = self.scene(scene).and_then(|s| s.element(id))
            && element.style() != Some(name)
        {
            return Err(OpError::UnknownStyle(name.clone()));
        }
        let touched = match &op {
            Op::SetProjectSettings { .. } => None,
            other => Some(other.scene().cloned()),
        };
        let op_target = color_check(&op);
        // A background that already named no color, as a file may, does not block other changes.
        let changed_background = matches!(
            &op,
            Op::SetProjectSettings { settings } if settings.background != self.settings.background
        );
        let inverse = self.apply_unchecked(op)?;
        let unknown = match touched {
            // Only what the op can have changed is checked, not the whole scene (FR-009b).
            Some(Some(id)) => match &op_target {
                ColorCheck::Nothing => None,
                ColorCheck::Element(element, subtree) => self
                    .scene(&id)
                    .and_then(|scene| scene.element(element))
                    .and_then(|e| unknown_color_in(e, *subtree, &self.settings)),
                ColorCheck::Scene => self
                    .scene(&id)
                    .and_then(|scene| scene.unknown_color(&self.settings.constants)),
            },
            Some(None) => None,
            None => changed_background
                .then(|| self.settings.unknown_color())
                .flatten()
                .or_else(|| {
                    self.scenes
                        .iter()
                        .find_map(|scene| scene.unknown_color(&self.settings.constants))
                }),
        };
        if let Some(name) = unknown {
            self.apply_unchecked(inverse)
                .expect("an op's inverse always applies");
            return Err(OpError::UnknownColor(name));
        }
        Ok(inverse)
    }

    /// Applies the inverse of an op that was applied, without the checks of references: it
    /// restores a state the document was in, which may name a style or a color that is not
    /// defined.
    pub fn revert(&mut self, op: Op) -> Result<Op, OpError> {
        self.apply_unchecked(op)
    }

    fn apply_unchecked(&mut self, op: Op) -> Result<Op, OpError> {
        match op {
            Op::InsertElement { .. }
            | Op::RemoveElement { .. }
            | Op::ReparentElement { .. }
            | Op::SetPlacement { .. }
            | Op::RenameElement { .. }
            | Op::SetExpression { .. }
            | Op::SetVariable { .. }
            | Op::SetVariableTrack { .. }
            | Op::SetComponentOutput { .. }
            | Op::SetElementKind { .. }
            | Op::SetElementStyle { .. }
            | Op::SetTransform { .. }
            | Op::SetLifetime { .. }
            | Op::SetTrack { .. }
            | Op::InsertSegment { .. }
            | Op::RemoveSegment { .. }
            | Op::RenameCue { .. }
            | Op::SetSegmentLength { .. } => {
                let index = self.scene_index(op.scene().expect("element ops name a scene"))?;
                apply_element_op(&mut self.scenes[index], op, &self.settings)
            }
            Op::InsertScene { index, mut scene } => {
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
                scene.materialize(&self.settings);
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
            Op::ReplaceScene { mut scene } => {
                let index = self.scene_index(scene.id())?;
                scene.validate()?;
                if self
                    .scenes
                    .iter()
                    .any(|s| s.name == scene.name && s.id != scene.id)
                {
                    return Err(OpError::NameCollision(scene.name.clone()));
                }
                scene.materialize(&self.settings);
                let previous = std::mem::replace(&mut self.scenes[index], scene);
                Ok(Op::ReplaceScene { scene: previous })
            }
            Op::SetProjectSettings { settings } => {
                for scene in &mut self.scenes {
                    scene.materialize(&settings);
                }
                let previous = std::mem::replace(&mut self.settings, std::sync::Arc::new(settings));
                Ok(Op::SetProjectSettings {
                    settings: std::sync::Arc::unwrap_or_clone(previous),
                })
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
            apply_element_op(&mut preview, op.clone(), &self.settings)?;
        }
        Ok(preview)
    }
}
