//! The panel view of a component: its generator, stale mark, parameters and outputs.

use super::{PanelInput, key_source};
use crate::protocol::RowSource;
use fairyflow_core::model::ElementKind;
use fairyflow_core::{Element, VarValue};

/// The generator of a component, whether it is there, and its stale mark.
pub(super) fn component_view(
    ctx: &PanelInput<'_>,
    element: &Element,
) -> Option<crate::protocol::ComponentView> {
    use crate::stale::StaleReason;
    let ElementKind::Component(component) = element.kind() else {
        return None;
    };
    let available = ctx.generators.has(&component.generator);
    let label = element.label().to_string();
    let note = (!available).then(|| {
        format!(
            "generator '{}' is not registered; the parameters and size of {label} are locked",
            component.generator
        )
    });
    let key = (ctx.scene.id().clone(), *element.id());
    let stale = ctx.stale.get(&key).map(|reason| {
        let (code, text, error) = match reason {
            StaleReason::CodeChanged => (
                "code_changed",
                "The generator's current code makes other children than the stored ones."
                    .to_string(),
                None,
            ),
            StaleReason::Impure => (
                "impure",
                "The generator does not appear to be pure: two runs with the same inputs gave different children.".to_string(),
                None,
            ),
            StaleReason::ChoiceNotAllowed(value) => (
                "choice_not_allowed",
                format!("A stored value is no longer among the generator's choices: {value}."),
                None,
            ),
            StaleReason::Failed(error) => (
                "failed",
                "The generator failed; the stored children stay in use.".to_string(),
                Some(error.clone()),
            ),
        };
        let location = error.as_deref().and_then(crate::code_reload::location_in);
        crate::protocol::StaleView {
            reason: code.to_string(),
            text,
            error,
            location,
        }
    });
    let signature = if available {
        ctx.generators.signature(&component.generator)
    } else {
        None
    };
    let params = component
        .params
        .iter()
        .map(|param| {
            use fairyflow_core::model::{ParamType, ParamValue};
            let ty = match param.ty {
                ParamType::List(item) => format!("list:{}", item.name()),
                other => other
                    .scalar()
                    .map(|t| t.name().to_string())
                    .unwrap_or_default(),
            };
            let (kind, text, keys) = match &param.value {
                ParamValue::List(_) | ParamValue::Scalar(VarValue::Const(_)) => ("const", None, 0),
                ParamValue::Scalar(VarValue::Keys(keys)) => ("keys", None, keys.len() as u32),
                ParamValue::Scalar(VarValue::Expr(expr)) => {
                    ("expr", Some(expr.text().to_string()), 0)
                }
            };
            let now = ctx
                .component_inputs
                .and_then(|inputs| inputs.params.iter().find(|(n, _)| n == &param.name))
                .map(|(_, arg)| arg.clone());
            let value = match (now, &param.value) {
                (Some(fairyflow_core::component::ParamArg::Scalar(v)), _) => {
                    serde_json::to_string(&v)
                }
                (Some(fairyflow_core::component::ParamArg::List(v)), _) => {
                    serde_json::to_string(&v)
                }
                (None, ParamValue::List(v)) => serde_json::to_string(v),
                (None, ParamValue::Scalar(VarValue::Const(v))) => serde_json::to_string(v),
                (None, ParamValue::Scalar(VarValue::Keys(k))) => {
                    serde_json::to_string(&k.first().map(|k| k.v.clone()))
                }
                (None, ParamValue::Scalar(VarValue::Expr(e))) => {
                    serde_json::to_string(e.fallback())
                }
            }
            .unwrap_or_default();
            let range = signature
                .as_ref()
                .and_then(|s| s.iter().find(|p| p.name == param.name))
                .and_then(|p| p.range);
            let source = match &param.value {
                ParamValue::List(_) | ParamValue::Scalar(VarValue::Const(_)) => RowSource::Static,
                ParamValue::Scalar(VarValue::Expr(_)) => RowSource::Bound,
                ParamValue::Scalar(VarValue::Keys(track)) => key_source(ctx, track),
            };
            crate::protocol::ParamView {
                name: param.name.clone(),
                ty,
                kind: kind.to_string(),
                value,
                text,
                keys,
                min: range.map(|r| r.0),
                max: range.map(|r| r.1),
                editable: available && !ctx.playing,
                source,
                choices: param.choices.clone(),
                carry: param.carry.as_ref().map(|c| c.text().to_string()),
                carry_available: component.outputs.iter().any(|o| o.name == param.name)
                    || component.bake.as_ref().is_some_and(|b| {
                        b.outputs()
                            .iter()
                            .any(|o| o.values.iter().any(|v| v.name == param.name))
                    }),
                invalid_choice: matches!(
                    ctx.stale.get(&key),
                    Some(StaleReason::ChoiceNotAllowed(v)) if v.starts_with(&format!("{} = ", param.name))
                ),
            }
        })
        .collect();
    let code = ctx
        .generators
        .source(&component.generator)
        .map(|(file, line)| crate::protocol::CodeLocation { file, line });
    let code_unavailable = match (&code, available) {
        (Some(_), _) => None,
        // The same reason the parameters are locked.
        (None, false) => note.clone(),
        (None, true) => Some(format!(
            "generator '{}' is not defined in one of the project's files",
            component.generator
        )),
    };
    Some(crate::protocol::ComponentView {
        code,
        code_unavailable,
        generator: component.generator.clone(),
        available,
        note,
        stale,
        console_name: label,
        params,
        outputs: output_views(ctx, element, component),
    })
}

/// The values the generator reported, as they are at the playhead.
fn output_views(
    ctx: &PanelInput<'_>,
    element: &Element,
    component: &fairyflow_core::model::Component,
) -> Vec<crate::protocol::OutputView> {
    use fairyflow_core::Value;
    let (segment, ms) = ctx.playhead;
    let values = match fairyflow_core::component::materialize_output(element, segment, ms) {
        Some(output) => output.into_owned().values,
        None => component.outputs.clone(),
    };
    values
        .into_iter()
        .map(|v| crate::protocol::OutputView {
            name: v.name,
            value: match &v.value {
                Value::Number(n) => {
                    let n = n.to_f64();
                    if n.fract() == 0.0 {
                        format!("{n:.0}")
                    } else {
                        format!("{n:.4}").trim_end_matches('0').to_string()
                    }
                }
                Value::Bool(b) => b.to_string(),
                Value::Str(s) => s.clone(),
                other => serde_json::to_string(other).unwrap_or_default(),
            },
        })
        .collect()
}
