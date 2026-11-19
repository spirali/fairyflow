//! Expressions as lines on the canvas, and the check of expression text typed in a field
//! (feature 017).

use crate::protocol::{ExpressionError, OverlayRelation, ServerMessage};
use crate::session::Session;
use ff2_core::expr::scope::{check, references};
use ff2_core::{ElementId, PropKey, ResolvedScene, Scene};

/// The lines for what the selection reads, and for what reads the selection: from the middle of
/// the element read to the middle of the element that reads it, labelled with the expression.
pub fn bindings(
    scene: &Scene,
    resolved: &ResolvedScene,
    selection: &[ElementId],
) -> Vec<OverlayRelation> {
    if selection.is_empty() {
        return Vec::new();
    }
    let mut lines = Vec::new();
    let mut elements: Vec<ElementId> = Vec::new();
    scene.walk(&mut |e| {
        if !e.exprs().is_empty() {
            elements.push(e.id().clone());
        }
    });
    for id in elements {
        let selected = selection.contains(&id);
        for (key, target) in references(scene, &id) {
            let reads_selection = selection.contains(&target);
            if !selected && !reads_selection {
                continue;
            }
            let (Some(reader), Some(read)) = (resolved.bounds_of(&id), resolved.bounds_of(&target))
            else {
                continue;
            };
            let Some(text) = scene
                .element(&id)
                .and_then(|e| e.expr(key))
                .map(|e| e.text().to_string())
            else {
                continue;
            };
            let center = |b: ff2_core::Bounds| [b.x + b.w / 2.0, b.y + b.h / 2.0];
            lines.push(OverlayRelation {
                id: id.to_string(),
                end: None,
                from: center(read),
                to: center(reader),
                target: Some(crate::protocol::ElementBounds {
                    id: target.to_string(),
                    x: read.x,
                    y: read.y,
                    w: read.w,
                    h: read.h,
                }),
                label: format!("{}: {text}", key.name()),
                follower: !selected,
            });
        }
    }
    lines
}

impl Session {
    /// Answers whether `text` fits the property, for the field that is being typed in.
    pub(crate) fn check_expression(&mut self, request: u32, id: &str, key: &str, text: &str) {
        let error = self.expression_error(id, key, text);
        self.send(ServerMessage::ExpressionChecked { request, error });
    }

    fn expression_error(&self, id: &str, key: &str, text: &str) -> Option<ExpressionError> {
        let Ok(element) = ElementId::parse(id) else {
            return Some(plain_error("no such element"));
        };
        let Some(key) = PropKey::ALL.into_iter().find(|k| k.name() == key) else {
            return Some(plain_error(&format!("{key} cannot be bound")));
        };
        let scene = self.document.scene(&self.current_scene)?;
        match check(scene, self.document.settings(), &element, key, text) {
            Ok(_) => None,
            Err(error) => Some(ExpressionError {
                start: u32::try_from(error.start).unwrap_or(0),
                end: u32::try_from(error.end).unwrap_or(0),
                message: error.message,
                unknown_name: error.unknown_name,
            }),
        }
    }
}

fn plain_error(message: &str) -> ExpressionError {
    ExpressionError {
        start: 0,
        end: 0,
        message: message.to_string(),
        unknown_name: false,
    }
}
