//! Baking for Play and Present in the editor (feature 021, research R-12).
//!
//! Pressing Play (or Next, Back, or Present) on a scene whose bindings call Python functions
//! first bakes the scene on a worker thread. Playback then evaluates with `BakedCalls`, so no
//! Python runs while it plays. The bake is kept until the scene, the settings or the registry
//! change, so playing again starts at once. A bake that records failures does not start
//! playback; its failures are listed instead.

use crate::playback::Timeline;
use crate::protocol::Problem as ProblemRow;
use fairyflow_core::bake::{BakeReport, BakedCalls, BakedScene, bake_scene, has_calls};
use fairyflow_core::expr::{EvalValue, Problem};
use fairyflow_core::{CallSite, Calls, Moment, NoCalls, Place, Reader, Scene, SceneId, Settings};
use fairyflow_raster::RenderContext;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// What waits for the bakes.
#[derive(Clone, Copy)]
pub(crate) enum Intent {
    Playback(fn(&mut Timeline, &Scene, f64)),
    Present(crate::present_protocol::PresentStart),
}

struct CachedBake {
    scene: Scene,
    place: Place,
    settings: Settings,
    generation: u64,
    baked: Arc<BakedScene>,
}

/// A bake to run on a thread of its own. Running it needs no access to the session.
pub struct BakeJob {
    scene: Scene,
    place: Place,
    settings: Settings,
    context: Arc<RenderContext>,
    calls: Arc<dyn Calls + Send + Sync>,
}

/// The outcome of a `BakeJob`.
pub struct BakeDone {
    scene: Scene,
    place: Place,
    settings: Settings,
    generation: u64,
    baked: BakedScene,
    report: BakeReport,
}

impl BakeJob {
    pub fn run(self) -> BakeDone {
        let generation = self.calls.generation();
        self.calls.bake_scope(true);
        let (baked, report) = bake_scene(
            &self.scene,
            &self.settings,
            &*self.context,
            &*self.calls,
            &self.place,
            &mut |_, _| {},
        );
        self.calls.bake_scope(false);
        BakeDone {
            scene: self.scene,
            place: self.place,
            settings: self.settings,
            generation,
            baked,
            report,
        }
    }
}

#[derive(Default)]
pub(crate) struct Baking {
    cache: HashMap<SceneId, CachedBake>,
    jobs: Vec<BakeJob>,
    /// Bakes started and not finished.
    waiting: HashSet<SceneId>,
    intent: Option<Intent>,
    /// The failures of the last bake that had any, for the problem list.
    pub(crate) failures: Vec<ProblemRow>,
}

impl Baking {
    pub(crate) fn preparing(&self) -> bool {
        self.intent.is_some() && !self.waiting.is_empty()
    }

    pub(crate) fn forget(&mut self) {
        self.cache.clear();
    }

    fn valid(&self, scene: &Scene, place: &Place, settings: &Settings, generation: u64) -> bool {
        self.cache.get(scene.id()).is_some_and(|c| {
            c.generation == generation
                && c.scene == *scene
                && c.place == *place
                && c.settings == *settings
        })
    }

    /// Starts a bake for each of `scenes` that calls functions and has no valid bake. Returns
    /// whether every one is ready now.
    pub(crate) fn ensure(
        &mut self,
        scenes: &[(&Scene, Place)],
        settings: &Settings,
        context: &Arc<RenderContext>,
        calls: &Arc<dyn Calls + Send + Sync>,
    ) -> bool {
        let generation = calls.generation();
        let mut ready = true;
        for (scene, place) in scenes {
            if !has_calls(scene) || self.valid(scene, place, settings, generation) {
                continue;
            }
            ready = false;
            if self.waiting.insert(scene.id().clone()) {
                self.jobs.push(BakeJob {
                    scene: (*scene).clone(),
                    place: *place,
                    settings: settings.clone(),
                    context: context.clone(),
                    calls: calls.clone(),
                });
            }
        }
        ready
    }

    pub(crate) fn set_intent(&mut self, intent: Intent) {
        self.intent = Some(intent);
    }

    pub(crate) fn take_intent(&mut self) -> Option<Intent> {
        self.intent.take()
    }

    pub(crate) fn take_jobs(&mut self) -> Vec<BakeJob> {
        std::mem::take(&mut self.jobs)
    }

    pub(crate) fn nothing_waiting(&self) -> bool {
        self.waiting.is_empty()
    }

    /// Records a finished bake. Returns its failures, as lines for the log, when it had any.
    pub(crate) fn finished(
        &mut self,
        done: BakeDone,
        scene_name: &str,
    ) -> Vec<(ProblemRow, String)> {
        self.waiting.remove(done.scene.id());
        if done.report.failures.is_empty() {
            let mut baked = done.baked;
            baked.revision = 0;
            self.cache.insert(
                done.scene.id().clone(),
                CachedBake {
                    scene: done.scene,
                    place: done.place,
                    settings: done.settings,
                    generation: done.generation,
                    baked: Arc::new(baked),
                },
            );
            return Vec::new();
        }
        let scene_id = done.scene.id().to_string();
        done.report
            .failures
            .iter()
            .map(|f| {
                let at = format!(
                    "{scene_name}, segment {}, {} ms",
                    f.segment + 1,
                    f.ms.round()
                );
                let place = if f.element_path.is_empty() {
                    f.property.clone()
                } else {
                    format!("{}.{}", f.element_path, f.property)
                };
                let text = format!("{at}, {place}: {}", f.problem);
                (
                    ProblemRow {
                        location: crate::code_reload::location_in(&text),
                        text: text.clone(),
                        element: None,
                        scene: Some(scene_id.clone()),
                    },
                    text,
                )
            })
            .collect()
    }

    /// The calls to use for `scene` while playing or presenting: its bake, never Python.
    pub(crate) fn playing(&self, scene: &SceneId) -> CallsNow<'_> {
        match self.cache.get(scene) {
            Some(c) => CallsNow::Baked(BakedCalls { baked: &c.baked }),
            None => CallsNow::Nothing,
        }
    }
}

/// The host an evaluation uses: live Python, a bake, or no functions at all.
pub enum CallsNow<'a> {
    Live(&'a dyn Calls),
    Baked(BakedCalls<'a>),
    Nothing,
}

impl Calls for CallsNow<'_> {
    fn call(
        &self,
        site: &CallSite,
        name: &str,
        args: &[EvalValue],
        moment: Moment,
        reader: &mut dyn Reader,
    ) -> Result<EvalValue, Problem> {
        match self {
            CallsNow::Live(calls) => calls.call(site, name, args, moment, reader),
            CallsNow::Baked(calls) => calls.call(site, name, args, moment, reader),
            CallsNow::Nothing => NoCalls.call(site, name, args, moment, reader),
        }
    }

    fn has(&self, name: &str) -> bool {
        match self {
            CallsNow::Live(calls) => calls.has(name),
            CallsNow::Baked(calls) => calls.has(name),
            CallsNow::Nothing => false,
        }
    }
}

use crate::protocol::NoticeLevel;
use crate::session::Session;

impl Session {
    /// The calls an evaluation of `scene` uses. Playing never runs Python: it answers from the
    /// scene's bake. Otherwise the live functions answer.
    pub(crate) fn calls_for(&self, scene: &SceneId) -> CallsNow<'_> {
        if self.timeline.is_playing() {
            self.baking.playing(scene)
        } else {
            CallsNow::Live(&*self.calls)
        }
    }

    /// Makes sure the scenes have valid bakes. Returns true when they all do. Otherwise it
    /// starts what is missing and keeps `intent` to run when the bakes are done.
    pub(crate) fn bake_before(&mut self, intent: Intent, scenes: &[SceneId]) -> bool {
        if !self.baking.failures.is_empty() {
            self.baking.failures.clear();
            self.publish_problems();
        }
        let document = &self.document;
        let found: Vec<(&Scene, Place)> = scenes
            .iter()
            .filter_map(|id| document.scene(id))
            .map(|scene| (scene, document.place_for(scene)))
            .collect();
        let settings = document.settings().clone();
        let ready = self
            .baking
            .ensure(&found, &settings, &self.context, &self.calls);
        if !ready {
            self.baking.set_intent(intent);
            self.request_frame();
        }
        ready
    }

    /// The bakes to run on threads of their own.
    pub fn take_bake_jobs(&mut self) -> Vec<BakeJob> {
        self.baking.take_jobs()
    }

    /// A bake finished. Runs the Play or Present that waited for it, or says why it cannot.
    pub fn bake_finished(&mut self, done: BakeDone) {
        self.eval_cache.invalidate();
        let name = self
            .document
            .scene(done.scene.id())
            .map_or_else(|| done.scene.name().to_string(), |s| s.name().to_string());
        let failures = self.baking.finished(done, &name);
        if !failures.is_empty() {
            self.baking.take_intent();
            for (row, text) in failures {
                let locations = row.location.clone().into_iter().collect();
                self.baking.failures.push(row);
                self.console_line_at(crate::protocol::ConsoleLineKind::Error, text, locations);
            }
            self.notice(
                NoticeLevel::Warning,
                "Cannot play: a Python function failed while preparing. The problem list has the details",
                None,
            );
            self.publish_problems();
        }
        if self.baking.nothing_waiting()
            && let Some(intent) = self.baking.take_intent()
        {
            self.run_intent(intent);
        }
        self.request_frame();
        self.try_start_code_reload();
    }

    pub(crate) fn run_intent(&mut self, intent: Intent) {
        match intent {
            Intent::Playback(command) => {
                let scene = self.current_scene.clone();
                if self.bake_before(intent, &[scene]) {
                    self.playback_now(command);
                }
            }
            Intent::Present(from) => {
                let scenes: Vec<SceneId> = self
                    .document
                    .scenes()
                    .iter()
                    .map(|s| s.id().clone())
                    .collect();
                if self.bake_before(intent, &scenes) {
                    self.start_present(from);
                }
            }
        }
    }

    /// Whether Play, or Present, is waiting for a bake (the "Preparing…" state).
    pub(crate) fn preparing(&self) -> bool {
        self.baking.preparing()
    }

    /// The registry or the scene changed: the old bakes are not to be trusted (they are also
    /// checked against the scene, so this only frees them).
    pub(crate) fn forget_bakes(&mut self) {
        self.baking.forget();
        self.eval_cache.invalidate();
    }
}
