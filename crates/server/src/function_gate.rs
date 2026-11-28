//! The bind-time gate of feature 021 (research R-09): a change that binds an expression to a
//! Python function is checked at the playhead before it is committed, because a cycle through
//! a function's element reads, or an error the function raises, can only be found by running
//! it. Core's op validation can't call Python, so the two commit points of the server run this
//! first. A refusal changes nothing and leaves no undo step.

use crate::session::Session;
use fairyflow_core::eval::check_entries;
use fairyflow_core::model::VarValue;
use fairyflow_core::{ElementId, Moment, Op, OpError, SceneId, SiteOwner};
use std::collections::BTreeMap;

/// The bindings the ops add or change that call functions, by scene.
fn changed_entries(ops: &[Op]) -> BTreeMap<SceneId, Vec<SiteOwner>> {
    let mut found: BTreeMap<SceneId, Vec<SiteOwner>> = BTreeMap::new();
    for op in ops {
        match op {
            Op::SetExpression {
                scene,
                element,
                key,
                expr: Some(expr),
            } if expr.has_external_calls() => {
                found
                    .entry(scene.clone())
                    .or_default()
                    .push(SiteOwner::Prop(*element, *key));
            }
            Op::SetVariable {
                scene,
                owner,
                name,
                var: Some(var),
            } if matches!(&var.value, VarValue::Expr(e) if e.has_external_calls()) => {
                found
                    .entry(scene.clone())
                    .or_default()
                    .push(SiteOwner::Var(*owner, name.clone()));
            }
            Op::InsertElement { scene, element, .. } => {
                element.walk(&mut |e| {
                    let id: &ElementId = e.id();
                    for (key, expr) in e.exprs() {
                        if expr.has_external_calls() {
                            found
                                .entry(scene.clone())
                                .or_default()
                                .push(SiteOwner::Prop(*id, *key));
                        }
                    }
                    for (name, var) in e.vars() {
                        if matches!(&var.value, VarValue::Expr(x) if x.has_external_calls()) {
                            found
                                .entry(scene.clone())
                                .or_default()
                                .push(SiteOwner::Var(Some(*id), name.clone()));
                        }
                    }
                });
            }
            _ => {}
        }
    }
    found
}

impl Session {
    /// Evaluates again when functions were registered, replaced or removed (FR-005, FR-021).
    pub(crate) fn poll_function_changes(&mut self) {
        // While the console thread runs Python, what it registers is not complete, and
        // regenerating would wait for it. Its finish asks again.
        if self.console_stuck() {
            return;
        }
        let generation = self.calls.generation();
        if generation == self.calls_generation {
            return;
        }
        self.calls_generation = generation;
        self.functions_changed_for_components();
        self.eval_cache.invalidate();
        self.diagnostics_dirty = true;
        self.thumbnails_changed();
        self.publish_state();
        self.force_full_frame();
        self.present.force_full();
    }

    /// Refuses `ops` when a binding they add or change that calls a function fails, or closes
    /// a cycle, at the playhead.
    pub(crate) fn check_function_bindings(&self, ops: &[Op]) -> Result<(), OpError> {
        let entries = changed_entries(ops);
        for (scene, owners) in entries {
            let scene_ops: Vec<Op> = ops
                .iter()
                .filter(|op| op.scene().is_some_and(|s| *s == scene))
                .cloned()
                .collect();
            let preview = self.document.preview_scene(&scene, &scene_ops)?;
            let moment = if scene == self.current_scene {
                Moment {
                    segment: self.timeline.index(),
                    t: self.timeline.ms(),
                }
            } else {
                Moment { segment: 0, t: 0.0 }
            };
            let problems = check_entries(
                &preview,
                self.document.settings(),
                &*self.context,
                &*self.calls,
                &self.document.place_for(&preview),
                moment,
                &owners,
            );
            if let Some((owner, problem)) = problems.first() {
                let name = self.owner_name(&preview, owner);
                return Err(OpError::InvalidBinding(format!("{name}: {problem}")));
            }
        }
        Ok(())
    }

    /// `element.property` with the element's name, for a message.
    fn owner_name(&self, scene: &fairyflow_core::Scene, owner: &SiteOwner) -> String {
        let named = |id: &ElementId| {
            scene
                .element(id)
                .map_or_else(|| id.to_string(), |e| e.label().to_string())
        };
        match owner {
            SiteOwner::Prop(id, key) => format!("{}.{}", named(id), key.name()),
            SiteOwner::Var(Some(id), name) => format!("{}.vars.{name}", named(id)),
            SiteOwner::Var(None, name) => format!("vars.{name}"),
        }
    }
}
