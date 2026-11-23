//! Programmable components in the editor (feature 023). Generators run only here, at the two
//! commit points: the edit's own transaction gets the `SetComponentOutput` ops that bring each
//! affected component's stored output up to date, so undo restores both together (Principle II).
//! Nothing here runs when a scene is opened, played or exported.

use crate::generator_worker::{GenerateJob, Generated};
use crate::session::Session;
use ff2_core::component::{
    GenerateError, Inputs, Output, ParamArg, RefTarget, Reference, assign_ids, references_in,
};
use ff2_core::model::{Component, ParamValue, VarValue};
use ff2_core::{
    Element, ElementId, ElementKind, IdAllocator, Op, OpError, Scene, SceneId, Settings,
};
use ff2_raster::RenderContext;
use std::sync::Arc;

/// What a generator host needs from the editor: the project's settings and its fonts.
pub struct GenerateEnv {
    pub settings: Settings,
    pub context: Arc<RenderContext>,
}

/// What a drag shows of the components it changes (feature 024, FR-013): the last output that
/// succeeded, and the generations still wanted. Cleared when the drag ends.
#[derive(Default)]
pub(crate) struct Live {
    /// The current drag, `0` when none; a result for another drag is ignored.
    drag: u64,
    counter: u64,
    outputs: std::collections::HashMap<ElementId, (Vec<Element>, Vec<ff2_core::Port>)>,
    /// The latest failure, kept for the drag's end.
    error: Option<GenerateError>,
    jobs: Vec<GenerateJob>,
}

/// The values a component's generator reads, for the base output: constants as they are, and
/// keyed or bound parameters at their first value. Sampling over time comes with animation.
pub(crate) fn base_inputs(component: &Component) -> Inputs {
    let params = component
        .params
        .iter()
        .map(|param| {
            let arg = match &param.value {
                ParamValue::List(values) => ParamArg::List(values.clone()),
                ParamValue::Scalar(VarValue::Const(value)) => ParamArg::Scalar(value.clone()),
                ParamValue::Scalar(VarValue::Keys(keys)) => ParamArg::Scalar(
                    keys.first()
                        .map(|key| key.v.clone())
                        .or_else(|| param.ty.scalar().map(|ty| ty.zero()))
                        .expect("a scalar parameter has a type"),
                ),
                ParamValue::Scalar(VarValue::Expr(expr)) => {
                    ParamArg::Scalar(expr.fallback().clone())
                }
            };
            (param.name.clone(), arg)
        })
        .collect();
    Inputs {
        w: component.w.to_f64(),
        h: component.h.to_f64(),
        params,
    }
}

/// What one pass of regeneration works with.
struct Run<'a> {
    env: &'a GenerateEnv,
    alloc: &'a mut IdAllocator,
    force: bool,
}

/// Why regenerating was refused.
#[derive(Debug, Clone, PartialEq)]
pub enum Refusal {
    Op(OpError),
    /// Expressions that name children or ports the new output no longer has.
    WouldBreak {
        component: String,
        references: Vec<Reference>,
    },
}

impl From<OpError> for Refusal {
    fn from(error: OpError) -> Refusal {
        Refusal::Op(error)
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::Op(error) => write!(f, "{error}"),
            Refusal::WouldBreak {
                component,
                references,
            } => {
                let n = references.len();
                let list: Vec<String> = references
                    .iter()
                    .map(|r| {
                        let owner = &r.owner_name;
                        let target = match &r.target {
                            RefTarget::Child(path) => path.join("."),
                            RefTarget::Port(name) => format!("ports.{name}"),
                            RefTarget::Param(name) => format!("params.{name}"),
                        };
                        format!(
                            "scene \"{}\" {owner}.{} -> {component}.{target}",
                            r.scene, r.site
                        )
                    })
                    .collect();
                write!(
                    f,
                    "this would break {n} reference{}: {}; pass force=True to apply",
                    if n == 1 { "" } else { "s" },
                    list.join(", ")
                )
            }
        }
    }
}

fn failure(name: &str, error: &GenerateError) -> OpError {
    OpError::InvalidBinding(format!(
        "regenerating `{name}` failed; nothing changed\n{error}"
    ))
}

fn locked(component: &Component, name: &str) -> OpError {
    OpError::InvalidBinding(format!(
        "generator '{}' is not registered; the parameters and size of {name} are locked",
        component.generator
    ))
}

/// Whether an op puts a component into its scene.
fn adds_component(op: &Op) -> bool {
    fn has_component(element: &Element) -> bool {
        matches!(element.kind(), ElementKind::Component(_))
            || element.children().iter().any(has_component)
    }
    match op {
        Op::InsertElement { element, .. } => has_component(element),
        Op::SetElementKind { kind, .. } => matches!(kind, ElementKind::Component(_)),
        Op::ReplaceScene { .. } => true,
        _ => false,
    }
}

fn components_of(scene: &Scene) -> Vec<ElementId> {
    let mut found = Vec::new();
    scene.walk(&mut |e| {
        if matches!(e.kind(), ElementKind::Component(_)) {
            found.push(e.id().clone());
        }
    });
    found
}

impl Session {
    /// The environment generators run in.
    fn generate_env(&self) -> GenerateEnv {
        GenerateEnv {
            settings: self.document.settings().clone(),
            context: self.context.clone(),
        }
    }

    /// Appends to `ops` what brings every component the edit changes up to date: one
    /// `SetComponentOutput` for each whose generator output differs from what is stored. Refuses
    /// when a generator is missing for a changed component or fails, changing nothing.
    pub(crate) fn refresh_components(
        &self,
        ops: &mut Vec<Op>,
        alloc: &mut IdAllocator,
        force: bool,
    ) -> Result<(), Refusal> {
        let mut scenes: Vec<SceneId> = Vec::new();
        for op in ops.iter() {
            // A scene the same edit creates has no stored output to refresh yet.
            if let Some(scene) = op.scene()
                && !scenes.contains(scene)
                && op.is_element_op()
                && self.document.scene(scene).is_some()
            {
                scenes.push(scene.clone());
            }
        }
        // A scene with no components, where the edit adds none, has nothing to regenerate
        // (feature 024, FR-009c).
        scenes.retain(|scene_id| {
            self.document
                .scene(scene_id)
                .is_some_and(|scene| !components_of(scene).is_empty())
                || ops
                    .iter()
                    .any(|op| op.scene() == Some(scene_id) && adds_component(op))
        });
        if scenes.is_empty() {
            return Ok(());
        }
        let env = self.generate_env();
        let mut added = Vec::new();
        for scene_id in scenes {
            let scene_ops: Vec<Op> = ops
                .iter()
                .filter(|op| op.scene() == Some(&scene_id) && op.is_element_op())
                .cloned()
                .collect();
            let after = self
                .document
                .preview_scene(&scene_id, &scene_ops)
                .map_err(Refusal::from)?;
            let before = self.document.scene(&scene_id);
            for id in components_of(&after) {
                let Some(element) = after.element(&id) else {
                    continue;
                };
                let ElementKind::Component(component) = element.kind() else {
                    continue;
                };
                let inputs = base_inputs(component);
                let previous = before
                    .and_then(|scene| scene.element(element.id()))
                    .and_then(|e| match e.kind() {
                        ElementKind::Component(c) => Some(c),
                        _ => None,
                    });
                let is_new = previous.is_none();
                let changed = previous.is_some_and(|p| {
                    base_inputs(p) != inputs || p.generator != component.generator
                });
                // A pasted component brings its output; only a new empty one is generated.
                let needs = changed || (is_new && element.children().is_empty());
                if !needs {
                    continue;
                }
                if !self.generators.has(&component.generator) {
                    if changed {
                        return Err(locked(component, element.label()).into());
                    }
                    continue;
                }
                let mut run = Run {
                    env: &env,
                    alloc,
                    force,
                };
                added.extend(self.regenerate(&after, element, &inputs, &mut run)?);
            }
        }
        ops.extend(added);
        Ok(())
    }

    /// The ops that bring every component of `scene` whose generator is registered up to date.
    /// A component whose generator fails, or whose update would break references, keeps its
    /// output; the others still update, and the reasons come back with the ops.
    fn scene_refresh_ops(&self, scene: &Scene, force: bool) -> (Vec<Op>, Vec<String>) {
        let env = self.generate_env();
        let mut allocator = self.id_allocator.clone();
        let mut ops = Vec::new();
        let mut problems = Vec::new();
        for id in components_of(scene) {
            let Some(element) = scene.element(&id) else {
                continue;
            };
            let ElementKind::Component(component) = element.kind() else {
                continue;
            };
            if !self.generators.has(&component.generator) {
                continue;
            }
            let inputs = base_inputs(component);
            let mut run = Run {
                env: &env,
                alloc: &mut allocator,
                force,
            };
            match self.regenerate(scene, element, &inputs, &mut run) {
                Ok(op) => ops.extend(op),
                Err(refusal) => problems.push(refusal.to_string()),
            }
        }
        (ops, problems)
    }

    /// Reloading code (or registering a generator) updates the open scene's components in one
    /// step, and marks the other scenes to be updated when they are opened (FR-018).
    pub(crate) fn poll_generator_changes(&mut self) {
        let changes = self.generators.changes();
        if changes == self.generator_changes {
            return;
        }
        self.generator_changes = changes;
        for scene in self.document.scenes() {
            if !components_of(scene).is_empty() {
                self.outdated_scenes.insert(scene.id().clone());
            }
        }
        let current = self.current_scene.clone();
        self.update_components_of(&current);
    }

    /// Brings `scene`'s components up to date with their generators as one undo step, if any
    /// differ. A generator that fails or a change that would break references leaves the
    /// scene as it is and says so.
    pub(crate) fn update_components_of(&mut self, scene: &SceneId) {
        // Only the open scene is updated now; the others wait until they are opened.
        if scene != &self.current_scene || !self.outdated_scenes.remove(scene) {
            return;
        }
        let Some(found) = self.document.scene(scene).cloned() else {
            return;
        };
        let (ops, problems) = self.scene_refresh_ops(&found, false);
        if !ops.is_empty()
            && let Err(refusal) = self.commit_forced(ops, false)
        {
            self.component_notice(&refusal.to_string());
        }
        for problem in problems {
            self.component_notice(&problem);
        }
    }

    fn component_notice(&mut self, text: &str) {
        self.notice(crate::protocol::NoticeLevel::Warning, text, None);
    }

    /// Starts a drag's live preview: results of earlier drags no longer count.
    pub(crate) fn begin_live_drag(&self) {
        let mut live = self.live.borrow_mut();
        live.counter += 1;
        live.drag = live.counter;
        live.outputs.clear();
        live.error = None;
        live.jobs.clear();
    }

    pub(crate) fn live_drag_active(&self) -> bool {
        self.live.borrow().drag != 0
    }

    /// Ends the live preview, and returns the last failure of its generator, if the last
    /// generation failed. The commit that follows regenerates from the final value itself.
    pub(crate) fn end_live_drag(&self) -> Option<GenerateError> {
        let mut live = self.live.borrow_mut();
        live.drag = 0;
        live.outputs.clear();
        live.jobs.clear();
        live.error.take()
    }

    /// `ops` with the output the components they change last had from the generator, for a
    /// gesture's preview copy, without waiting for the generator. When `submit`, the inputs the
    /// ops give are asked of the generator worker; the answer comes back as `generated`. A
    /// generator that has not answered, or failed, leaves the previous output showing.
    pub(crate) fn live_preview_ops(&self, ops: Vec<Op>, submit: bool) -> Vec<Op> {
        let drag = self.live.borrow().drag;
        if drag == 0 {
            return ops;
        }
        let mut shown = ops.clone();
        let mut scenes: Vec<SceneId> = Vec::new();
        for op in &ops {
            if let Some(scene) = op.scene()
                && op.is_element_op()
                && !scenes.contains(scene)
                && self.document.scene(scene).is_some()
            {
                scenes.push(scene.clone());
            }
        }
        let env = || self.generate_env();
        let mut allocator = self.id_allocator.clone();
        for scene_id in scenes {
            let scene_ops: Vec<Op> = ops
                .iter()
                .filter(|op| op.scene() == Some(&scene_id) && op.is_element_op())
                .cloned()
                .collect();
            let Ok(after) = self.document.preview_scene(&scene_id, &scene_ops) else {
                continue;
            };
            let before = self.document.scene(&scene_id);
            for id in components_of(&after) {
                let Some(element) = after.element(&id) else {
                    continue;
                };
                let ElementKind::Component(component) = element.kind() else {
                    continue;
                };
                let inputs = base_inputs(component);
                let unchanged =
                    before
                        .and_then(|scene| scene.element(&id))
                        .is_some_and(|e| match e.kind() {
                            ElementKind::Component(c) => {
                                base_inputs(c) == inputs && c.generator == component.generator
                            }
                            _ => false,
                        });
                if unchanged || !self.generators.has(&component.generator) {
                    continue;
                }
                if submit {
                    let mut live = self.live.borrow_mut();
                    live.jobs.retain(|job| job.id != id);
                    live.jobs.push(GenerateJob {
                        drag,
                        id: id.clone(),
                        generator: component.generator.clone(),
                        inputs,
                        env: env(),
                        generators: self.generators.clone(),
                    });
                }
                if let Some((children, ports)) = self.live.borrow().outputs.get(&id).cloned() {
                    let mut children = children;
                    assign_ids(&[element.children()], &mut children, &mut allocator, &after);
                    shown.push(Op::SetComponentOutput {
                        scene: scene_id.clone(),
                        id: id.clone(),
                        children,
                        ports,
                        bake: component.bake.clone(),
                    });
                }
            }
        }
        shown
    }

    /// Shows the outputs that just arrived: the previews of the gestures are made again from
    /// their own ops.
    fn rebuild_live_previews(&mut self) {
        let scene_id = self.current_scene.clone();
        if let Some(gesture) = &self.gesture
            && gesture.is_resize()
        {
            let shown = self.live_preview_ops(gesture.ops().to_vec(), false);
            let preview = self.document.preview_scene(&scene_id, &shown).ok();
            if let Some(gesture) = self.gesture.as_mut() {
                gesture.preview = preview;
            }
        }
        if let Some(gesture) = &self.panel_gesture {
            let shown = self.live_preview_ops(gesture.ops.clone(), false);
            let preview = self.document.preview_scene(&scene_id, &shown).ok();
            if let Some(gesture) = self.panel_gesture.as_mut()
                && preview.is_some()
            {
                gesture.preview = preview;
            }
        }
        self.eval_cache.preview_changed();
        self.request_frame();
    }

    /// The generations the last updates asked for, to hand to the worker.
    pub fn take_generator_jobs(&mut self) -> Vec<GenerateJob> {
        std::mem::take(&mut self.live.borrow_mut().jobs)
    }

    /// A generation finished. Its output is what the drag shows from now on; a result for a
    /// drag that is over is dropped. A failure leaves the last output showing.
    pub fn generated(&mut self, done: Generated) {
        {
            let mut live = self.live.borrow_mut();
            if live.drag == 0 || live.drag != done.drag {
                return;
            }
            match done.result {
                Ok(output) => {
                    live.error = None;
                    live.outputs
                        .insert(done.id, (output.children, output.ports));
                }
                Err(error) => live.error = Some(error),
            }
        }
        self.rebuild_live_previews();
    }

    /// The op that replaces `element`'s stored output with the generator's, if they differ.
    fn regenerate(
        &self,
        scene: &Scene,
        element: &Element,
        inputs: &Inputs,
        run: &mut Run<'_>,
    ) -> Result<Option<Op>, Refusal> {
        let ElementKind::Component(component) = element.kind() else {
            return Ok(None);
        };
        let (env, alloc, force) = (run.env, &mut *run.alloc, run.force);
        let mut output: Output = self
            .generators
            .generate(&component.generator, inputs, env)
            .map_err(|error| failure(element.label(), &error))?;
        assign_ids(&[element.children()], &mut output.children, alloc, scene);
        if !force {
            let broken = broken_references(scene, element, component, &output);
            if !broken.is_empty() {
                return Err(Refusal::WouldBreak {
                    component: element.label().to_string(),
                    references: broken,
                });
            }
        }
        if output.children == element.children() && output.ports == component.ports {
            return Ok(None);
        }
        Ok(Some(Op::SetComponentOutput {
            scene: scene.id().clone(),
            id: ElementId::clone(element.id()),
            children: output.children,
            ports: output.ports,
            bake: component.bake.clone(),
        }))
    }
}

/// The name paths of every element under `children`, as `a`, `a.b`.
fn paths(children: &[Element], prefix: &mut Vec<String>, out: &mut Vec<Vec<String>>) {
    for child in children {
        prefix.push(child.label().to_string());
        out.push(prefix.clone());
        paths(child.children(), prefix, out);
        prefix.pop();
    }
}

/// The references that name a child or port the new output lacks, though the stored one has it.
fn broken_references(
    scene: &Scene,
    element: &Element,
    component: &Component,
    output: &Output,
) -> Vec<Reference> {
    let mut before = Vec::new();
    paths(element.children(), &mut Vec::new(), &mut before);
    let mut after = Vec::new();
    paths(&output.children, &mut Vec::new(), &mut after);
    references_in(scene, element.id())
        .into_iter()
        .filter(|reference| match &reference.target {
            RefTarget::Child(path) => before.contains(path) && !after.contains(path),
            RefTarget::Port(name) => {
                component.ports.iter().any(|p| &p.name == name)
                    && !output.ports.iter().any(|p| &p.name == name)
            }
            RefTarget::Param(_) => false,
        })
        .collect()
}
