//! Baking every scene that calls Python functions (feature 014, R-21), as feature 021 defines.

use crate::BakeProblem;
use fairyflow_core::bake::{BakedScene, bake_scene, has_calls};
use fairyflow_core::expr::{EvalValue, Problem};
use fairyflow_core::{CallSite, Calls, Document, Moment, Reader, SceneId};
use fairyflow_raster::RenderContext;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

/// Names the function in its failures, and stops calling it once the export is interrupted.
struct Named<'a> {
    inner: &'a dyn Calls,
    stopped: &'a Cell<bool>,
}

impl Calls for Named<'_> {
    fn call(
        &self,
        site: &CallSite,
        name: &str,
        args: &[EvalValue],
        moment: Moment,
        reader: &mut dyn Reader,
    ) -> Result<EvalValue, Problem> {
        if self.stopped.get() {
            return Err(Problem::Function("interrupted".to_string()));
        }
        self.inner
            .call(site, name, args, moment, reader)
            .map_err(|problem| match problem {
                Problem::Function(error) => Problem::Function(format!("{name}() raised {error}")),
                Problem::Type(error) => Problem::Type(format!("{name}(): {error}")),
                other => other,
            })
    }

    fn has(&self, name: &str) -> bool {
        self.inner.has(name)
    }

    fn generation(&self) -> u64 {
        self.inner.generation()
    }
}

/// The bakes of every scene that calls functions, and what went wrong.
pub(crate) struct Bakes {
    pub scenes: BTreeMap<SceneId, BakedScene>,
    /// By scene in the talk's order, then by time.
    pub problems: Vec<BakeProblem>,
    /// How many calls reached the host.
    pub calls: usize,
}

/// Bakes the whole talk, going on past failures so that all of them are reported. Components are
/// taken from their stored output: no generator runs.
pub(crate) fn bake_all(
    document: &Document,
    context: &RenderContext,
    calls: &dyn Calls,
    interrupted: &dyn Fn() -> bool,
) -> Bakes {
    let mut out = Bakes {
        scenes: BTreeMap::new(),
        problems: Vec::new(),
        calls: 0,
    };
    let stopped = Cell::new(false);
    let host = Named {
        inner: calls,
        stopped: &stopped,
    };
    for scene in document.scenes() {
        if !has_calls(scene) {
            continue;
        }
        if interrupted() {
            break;
        }
        calls.bake_scope(true);
        let (baked, report) = bake_scene(
            scene,
            document.settings(),
            context,
            &host,
            &document.place_for(scene),
            &mut |_, _| {
                if !stopped.get() && interrupted() {
                    stopped.set(true);
                }
            },
        );
        calls.bake_scope(false);
        if stopped.get() {
            break;
        }
        out.calls += report.calls;

        let durations = scene.durations();
        let place = |path: &str, property: &str| {
            if path.is_empty() {
                property.to_string()
            } else {
                format!("{path}.{property}")
            }
        };
        // A missing function is one problem, listing everything that uses it. Another failure is
        // listed once for each property and segment, at its first moment.
        let mut missing: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut seen = BTreeSet::new();
        let mut failed = Vec::new();
        for failure in report.failures {
            let at = place(&failure.element_path, &failure.property);
            match failure.problem {
                Problem::MissingFunction(name) => {
                    missing.entry(name).or_default().insert(at);
                }
                problem => {
                    if seen.insert((failure.segment, at.clone())) {
                        let before: u32 = durations[..failure.segment].iter().sum();
                        failed.push((f64::from(before) + failure.ms, at, problem.to_string()));
                    }
                }
            }
        }
        failed.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        out.problems
            .extend(
                missing
                    .into_iter()
                    .map(|(function, used_by)| BakeProblem::MissingFunction {
                        scene: scene.name().to_string(),
                        function,
                        used_by: used_by.into_iter().collect(),
                    }),
            );
        out.problems.extend(
            failed
                .into_iter()
                .map(|(ms, at, problem)| BakeProblem::Failure {
                    scene: scene.name().to_string(),
                    seconds: ms / 1000.0,
                    at,
                    problem,
                }),
        );
        out.scenes.insert(scene.id().clone(), baked);
    }
    out
}
