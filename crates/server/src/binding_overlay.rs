//! Expressions as lines on the canvas, and the check of expression text typed in a field
//! (feature 017).

use crate::protocol::{ExpressionError, OverlayRelation, ServerMessage};
use crate::session::Session;
use fairyflow_core::expr::scope::{check_with_functions, references};
use fairyflow_core::{ElementId, PropKey, ResolvedScene, Scene};

/// One reference an expression makes: the element that reads, the property, the element read
/// and the expression's text.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Reference {
    reader: ElementId,
    key: PropKey,
    target: ElementId,
    text: String,
}

/// Every reference the expressions of `scene` make. It depends on the scene alone, so the
/// session keeps it until the scene changes.
pub(crate) fn scene_references(scene: &Scene) -> Vec<Reference> {
    let mut found = Vec::new();
    scene.walk(&mut |e| {
        if e.exprs().is_empty() {
            return;
        }
        for (key, target) in references(scene, e.id()) {
            if let Some(expr) = e.expr(key) {
                found.push(Reference {
                    reader: *e.id(),
                    key,
                    target,
                    text: expr.text().to_string(),
                });
            }
        }
    });
    found
}

/// The lines for what the selection reads, and for what reads the selection: from the middle of
/// the element read to the middle of the element that reads it, labelled with the expression.
pub(crate) fn relations(
    references: &[Reference],
    resolved: &ResolvedScene,
    selection: &[ElementId],
) -> Vec<OverlayRelation> {
    let mut lines = Vec::new();
    for Reference {
        reader: id,
        key,
        target,
        text,
    } in references
    {
        let selected = selection.contains(id);
        let reads_selection = selection.contains(target);
        if !selected && !reads_selection {
            continue;
        }
        let (Some(reader), Some(read)) = (resolved.bounds_of(id), resolved.bounds_of(target))
        else {
            continue;
        };
        let center = |b: fairyflow_core::Bounds| [b.x + b.w / 2.0, b.y + b.h / 2.0];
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
    lines
}

impl Session {
    /// Answers whether `text` fits the property, for the field that is being typed in, and what
    /// it would give at the playhead (feature 019). `others` are the further targets of a
    /// multi-selection: the first error among all targets is reported, and the value is `mixed`
    /// when they would differ.
    pub(crate) fn check_expression(
        &mut self,
        request: u32,
        id: &str,
        key: &str,
        text: &str,
        others: &[String],
    ) {
        let targets: Vec<&str> = std::iter::once(id)
            .chain(others.iter().map(String::as_str))
            .collect();
        let error = targets
            .iter()
            .find_map(|target| self.expression_error(target, key, text));
        let value = if error.is_some() {
            None
        } else {
            let values: Vec<Option<String>> = targets
                .iter()
                .map(|target| self.expression_value(target, key, text))
                .collect();
            match values.split_first() {
                Some((first, rest)) if rest.iter().all(|v| v == first) => first.clone(),
                Some(_) => Some("mixed".to_string()),
                None => None,
            }
        };
        self.send(ServerMessage::ExpressionChecked {
            request,
            error,
            value,
        });
    }

    /// What `text` would give for `key` of `id` at the playhead, worked out by the evaluator on a
    /// copy of the document that is then dropped, so the real document is not touched.
    fn expression_value(&self, id: &str, key: &str, text: &str) -> Option<String> {
        use fairyflow_core::track::Value;
        let element = ElementId::parse(id).ok()?;
        let key = PropKey::from_name(key)?;
        let scene_id = self.current_scene.clone();
        let scene = self.document.scene(&scene_id)?;
        let expr = check_with_functions(
            scene,
            self.document.settings(),
            &element,
            key,
            text,
            &|name| self.calls.has(name),
        )
        .ok()?;
        let ops =
            fairyflow_core::expr::edit::set_expression_ops(scene, &element, key, expr).ok()?;
        // Only this scene is copied (FR-006); an unknown color name is refused as a commit would.
        let copy = self.document.preview_scene(&scene_id, &ops).ok()?;
        if copy
            .unknown_color(&self.document.settings().constants)
            .is_some()
        {
            return None;
        }
        let value = fairyflow_core::eval::evaluate_binding_with(
            &copy,
            self.document.settings(),
            self.timeline.index(),
            self.timeline.ms(),
            &*self.context,
            &self.calls_for(&scene_id),
            &self.document.place_for(&copy),
            &element,
            key,
        )?;
        Some(match value {
            Value::Number(n) => crate::panel::number(n.to_f64()),
            Value::Color(color) => crate::panel::color_ref_text(&color),
            Value::Point(x, y) => format!(
                "({}, {})",
                crate::panel::number(x.to_f64()),
                crate::panel::number(y.to_f64())
            ),
            _ => return None,
        })
    }

    fn expression_error(&self, id: &str, key: &str, text: &str) -> Option<ExpressionError> {
        let Ok(element) = ElementId::parse(id) else {
            return Some(plain_error("no such element"));
        };
        let Some(key) = PropKey::from_name(key) else {
            return Some(plain_error(&format!("{key} cannot be bound")));
        };
        let scene = self.document.scene(&self.current_scene)?;
        match check_with_functions(
            scene,
            self.document.settings(),
            &element,
            key,
            text,
            &|name| self.calls.has(name),
        ) {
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
