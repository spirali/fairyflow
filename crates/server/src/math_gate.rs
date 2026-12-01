//! Refuses edits that would add a formula which does not typeset (feature 031, research R-10).
//! The core cannot typeset, so the places that commit changes ask first: the editor's two
//! commit paths and the console's document, op by op. Files that load or reload are not
//! checked; a formula that fails there is drawn as a placeholder.

use crate::session::Session;
use fairyflow_core::model::{ElementKind, bake_formulas};
use fairyflow_core::{Document, Op, OpError};
use fairyflow_raster::{MathError, RenderContext};

/// Visits the source of every formula `op` brings with it.
fn formulas_of(op: &Op, visit: &mut impl FnMut(&str)) {
    match op {
        Op::InsertElement { element, .. } => element.walk_formulas(visit),
        Op::SetElementKind {
            kind: ElementKind::Math(math),
            ..
        } => visit(&math.source),
        Op::SetComponentOutput { children, bake, .. } => {
            for child in children {
                child.walk_formulas(visit);
            }
            if let Some(bake) = bake {
                bake_formulas(bake, visit);
            }
        }
        Op::InsertScene { scene, .. } | Op::ReplaceScene { scene } => {
            for element in scene.elements() {
                element.walk_formulas(visit);
            }
        }
        _ => {}
    }
}

/// Whether some element of `document` already has the formula `source`.
fn holds(document: &Document, source: &str) -> bool {
    let mut found = false;
    for scene in document.scenes() {
        for element in scene.elements() {
            element.walk_formulas(&mut |held| found |= held == source);
        }
    }
    found
}

/// The first op of `ops` that adds a formula which does not typeset, and why. A formula that
/// one of the `held` documents has already is let through, so an element whose formula fails
/// can still be copied, duplicated and moved.
pub fn first_failure<'a>(
    context: &RenderContext,
    held: &[&Document],
    ops: &'a [Op],
) -> Option<(&'a Op, MathError)> {
    ops.iter().find_map(|op| {
        let mut failure = None;
        formulas_of(op, &mut |source| {
            if failure.is_none()
                && let Err(error) = &*context.formula(source)
                && !held.iter().any(|document| holds(document, source))
            {
                failure = Some(error.clone());
            }
        });
        failure.map(|error| (op, error))
    })
}

impl Session {
    /// Refuses `ops` when a formula they add does not typeset.
    pub(crate) fn check_math(&self, ops: &[Op]) -> Result<(), OpError> {
        match first_failure(&self.context, &[&self.document], ops) {
            Some((_, error)) => Err(OpError::from(&error)),
            None => Ok(()),
        }
    }
}
