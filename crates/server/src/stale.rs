//! Stale components (feature 023, R-12): code that changed while the editor was closed.
//!
//! A scene opened in a session where its components have not been checked yet is compared with
//! the generators in the background: each component whose generator is registered is generated
//! again and compared with what is stored. Opening never waits for it, and nothing is applied:
//! components that differ get a mark in session memory, and the author decides (FR-019). A
//! generator that gives a different output on a second run with the same inputs is reported as
//! not pure (FR-020).

use crate::components::{GenerateEnv, Produced, SampleEnv, produce, sample};
use crate::protocol::{NoticeAction, NoticeLevel};
use crate::session::Session;
use fairyflow_core::component::{GenerateError, Generators};
use fairyflow_core::{Element, ElementId, ElementKind, IdAllocator, Scene, SceneId};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Why a component is marked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StaleReason {
    /// The generator's code gives another output than the one stored.
    CodeChanged,
    /// Two runs with the same inputs gave different outputs.
    Impure,
    /// The generator failed; the stored output stays in use.
    Failed(String),
    /// A stored value is no longer among the generator's choices: `axis = 'h'`.
    ChoiceNotAllowed(String),
}

impl StaleReason {
    /// As the console prints it (`s.stale`).
    pub fn text(&self) -> &'static str {
        match self {
            StaleReason::CodeChanged => "code changed",
            StaleReason::Impure => "not pure",
            StaleReason::Failed(_) => "failed",
            StaleReason::ChoiceNotAllowed(_) => "choice no longer allowed",
        }
    }

    /// The full reason, as `s.stale` prints it.
    pub fn message(&self) -> String {
        match self {
            StaleReason::ChoiceNotAllowed(value) => format!("choice no longer allowed: {value}"),
            other => other.text().to_string(),
        }
    }
}

/// The marks of a session, by scene and component.
pub type StaleMarks = BTreeMap<(SceneId, ElementId), StaleReason>;

/// What the session knows about its components and the code of their generators.
#[derive(Default)]
pub(crate) struct StaleState {
    /// The generation each component's stored output was last compared with, or produced by.
    pub checked: std::collections::HashMap<(SceneId, ElementId), u64>,
    pub marks: StaleMarks,
    /// Scenes being checked now.
    in_flight: std::collections::HashSet<SceneId>,
    jobs: Vec<StaleJob>,
}

/// One scene to compare with the generators, off the session's thread.
pub struct StaleJob {
    scene: Scene,
    items: Vec<ElementId>,
    allocator: IdAllocator,
    env: GenerateEnv,
    generators: Arc<dyn Generators + Send + Sync>,
    /// For the inputs of animated components, read over time with the live functions.
    calls: Arc<dyn fairyflow_core::Calls + Send + Sync>,
    place: fairyflow_core::eval::Place,
}

/// The outcome of one component's check.
pub struct StaleResult {
    pub id: ElementId,
    /// The generation the check ran with.
    pub generation: u64,
    pub outcome: Result<Option<StaleReason>, GenerateError>,
}

/// The outcome of a `StaleJob`.
pub struct StaleChecked {
    /// The scene as it was checked: a result whose component changed since is dropped.
    scene: Scene,
    pub results: Vec<StaleResult>,
}

/// What the generator makes now for the component's inputs, with the IDs the component would
/// give it, or the error.
fn regenerated(job: &StaleJob, element: &Element, fresh: bool) -> Result<Produced, GenerateError> {
    let env = SampleEnv {
        settings: &job.env.settings,
        measurer: &job.env.context,
        calls: &*job.calls,
        place: job.place,
    };
    let sampled = sample(&job.scene, element, &env);
    let mut allocator = job.allocator.clone();
    produce(
        &*job.generators,
        &job.scene,
        element,
        &sampled,
        &job.env,
        &mut allocator,
        fresh,
    )
}

fn stored(element: &Element) -> Produced {
    let (ports, values, bake) = match element.kind() {
        ElementKind::Component(component) => (
            component.ports.clone(),
            component.outputs.clone(),
            component.bake.clone(),
        ),
        _ => (Vec::new(), Vec::new(), None),
    };
    Produced {
        children: element.children().to_vec(),
        ports,
        values,
        bake,
    }
}

impl StaleJob {
    /// Generates every component of the job and compares the output with the stored one.
    pub fn run(self) -> StaleChecked {
        let mut results = Vec::new();
        for id in &self.items {
            let Some(element) = self.scene.element(id) else {
                continue;
            };
            let ElementKind::Component(component) = element.kind() else {
                continue;
            };
            let generation = self.generators.generation(&component.generator);
            let check = || -> Result<Option<StaleReason>, GenerateError> {
                if let Some(value) =
                    crate::components::disallowed_choice(&*self.generators, component)
                {
                    return Ok(Some(StaleReason::ChoiceNotAllowed(value)));
                }
                let first = regenerated(&self, element, false)?;
                if first == stored(element) {
                    return Ok(None);
                }
                let second = regenerated(&self, element, true)?;
                Ok(Some(if first == second {
                    StaleReason::CodeChanged
                } else {
                    StaleReason::Impure
                }))
            };
            // A panic in a generator host is a failed check, not a dead thread.
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(check))
                .unwrap_or_else(|_| {
                    Err(GenerateError {
                        generator: component.generator.clone(),
                        message: "the generator stopped unexpectedly".to_string(),
                        file: None,
                        line: None,
                    })
                });
            results.push(StaleResult {
                id: *id,
                generation,
                outcome,
            });
        }
        StaleChecked {
            scene: self.scene,
            results,
        }
    }
}

/// What a component's check depends on: its inputs and its stored output.
fn same_component(a: &Element, b: &Element) -> bool {
    a.kind() == b.kind() && a.children() == b.children()
}

impl Session {
    /// Asks for the current scene's unchecked components to be compared with their generators,
    /// if any can be. Opening never waits for the answer.
    pub(crate) fn schedule_stale_check(&mut self) {
        let scene_id = self.current_scene.clone();
        if self.stale.in_flight.contains(&scene_id) {
            return;
        }
        let Some(scene) = self.document.scene(&scene_id) else {
            return;
        };
        let mut items = Vec::new();
        scene.walk(&mut |e| {
            if let ElementKind::Component(component) = e.kind()
                && !self
                    .stale
                    .checked
                    .contains_key(&(scene_id.clone(), *e.id()))
                && self.generators.has(&component.generator)
            {
                items.push(*e.id());
            }
        });
        if items.is_empty() {
            return;
        }
        let job = StaleJob {
            scene: scene.clone(),
            items,
            allocator: self.id_allocator.clone(),
            env: GenerateEnv {
                settings: self.document.settings().clone(),
                context: self.context.clone(),
            },
            generators: self.generators.clone(),
            calls: self.calls.clone(),
            place: self.document.place_for(scene),
        };
        self.stale.in_flight.insert(scene_id);
        self.stale.jobs.push(job);
    }

    /// The checks to run off the session's thread.
    pub fn take_stale_jobs(&mut self) -> Vec<StaleJob> {
        std::mem::take(&mut self.stale.jobs)
    }

    /// A check finished: mark the components whose code changed, and say so once per scene.
    pub fn stale_checked(&mut self, done: StaleChecked) {
        let scene_id = done.scene.id().clone();
        self.stale.in_flight.remove(&scene_id);
        let Some(scene) = self.document.scene(&scene_id).cloned() else {
            return self.try_start_code_reload();
        };
        let mut found = 0;
        for result in done.results {
            let (Some(now), Some(then)) =
                (scene.element(&result.id), done.scene.element(&result.id))
            else {
                continue;
            };
            // Edited while it was checked: the next check looks again.
            if !same_component(now, then) {
                continue;
            }
            let key = (scene_id.clone(), result.id);
            self.stale.checked.insert(key.clone(), result.generation);
            let mark = match result.outcome {
                Ok(None) => None,
                Ok(Some(reason)) => Some(reason),
                Err(error) => Some(StaleReason::Failed(error.to_string())),
            };
            match mark {
                Some(reason) => {
                    if !matches!(reason, StaleReason::Failed(_)) {
                        found += 1;
                    }
                    self.stale.marks.insert(key, reason);
                }
                None => {
                    self.stale.marks.remove(&key);
                }
            }
        }
        if found > 0 && scene_id == self.current_scene {
            let text = if found == 1 {
                "1 component in this scene differs from its generator's current code".to_string()
            } else {
                format!(
                    "{found} components in this scene differ from their generators' current code"
                )
            };
            self.notice(NoticeLevel::Warning, &text, Some(NoticeAction::UpdateStale));
        }
        self.publish_properties();
        self.try_start_code_reload();
    }

    /// Whether a scene is being compared with its generators now.
    pub(crate) fn stale_check_running(&self) -> bool {
        !self.stale.in_flight.is_empty()
    }

    /// The components marked stale, in every scene.
    pub fn stale_marks(&self) -> &StaleMarks {
        &self.stale.marks
    }

    /// Keeps a component's stored output: its mark goes, and it is not checked again in this
    /// session unless its code changes (FR-019).
    pub(crate) fn keep_stale(&mut self, id: &ElementId) {
        let key = (self.current_scene.clone(), *id);
        if self.stale.marks.remove(&key).is_some() {
            self.publish_properties();
        }
    }

    /// A transaction regenerated these components: their output is the current code's.
    pub(crate) fn components_regenerated(&mut self, transaction: &fairyflow_core::Transaction) {
        for op in &transaction.ops {
            if let fairyflow_core::Op::SetComponentOutput { scene, id, .. } = op {
                let generator = self
                    .document
                    .scene(scene)
                    .and_then(|s| s.element(id))
                    .and_then(|e| match e.kind() {
                        ElementKind::Component(c) => Some(c.generator.clone()),
                        _ => None,
                    });
                let key = (scene.clone(), *id);
                self.stale.marks.remove(&key);
                if let Some(generator) = generator {
                    let generation = self.generators.generation(&generator);
                    self.stale.checked.insert(key, generation);
                }
            }
        }
    }

    /// Components generated again on request: whatever came out, their marks go.
    pub(crate) fn regenerated_unchanged(&mut self, components: &[(SceneId, ElementId)]) {
        let mut changed = false;
        for key in components {
            changed |= self.stale.marks.remove(key).is_some();
        }
        if changed {
            self.publish_properties();
        }
    }

    /// The marked components of the open scene, for `ff.update_stale()` and the panel.
    pub(crate) fn stale_in_current(&self) -> Vec<ElementId> {
        self.stale
            .marks
            .iter()
            .filter(|((scene, _), reason)| {
                scene == &self.current_scene && !matches!(reason, StaleReason::Failed(_))
            })
            .map(|((_, id), _)| *id)
            .collect()
    }
}
