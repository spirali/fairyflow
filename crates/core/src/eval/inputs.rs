//! Single values read from an evaluation: a variable's (feature 017), and the inputs a
//! component's generator reads at a moment (feature 023, R-06).

use super::bindings::to_value;
use super::{Measurer, Resolver};
use crate::model::ElementKind;
use crate::track::Value;

/// The value of a variable at a moment; `owner` is the group that holds it, `None` the slide.
pub fn evaluate_variable<M: Measurer>(
    scene: &crate::model::Scene,
    settings: &crate::model::Settings,
    segment: usize,
    t: f64,
    measurer: &M,
    owner: Option<&crate::ids::ElementId>,
    name: &str,
) -> Option<Value> {
    evaluate_variable_with(
        scene,
        settings,
        segment,
        t,
        measurer,
        &super::NoCalls,
        &super::Place::alone(scene),
        owner,
        name,
    )
}

/// `evaluate_variable` with the functions expressions may call.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_variable_with<M: Measurer>(
    scene: &crate::model::Scene,
    settings: &crate::model::Settings,
    segment: usize,
    t: f64,
    measurer: &M,
    calls: &dyn super::Calls,
    place: &super::Place,
    owner: Option<&crate::ids::ElementId>,
    name: &str,
) -> Option<Value> {
    let moment = super::Moment {
        segment: segment.min(scene.segments().len() - 1),
        t,
    };
    let materialized = crate::component::materialize_scene(scene, moment.segment, moment.t);
    let scene: &crate::model::Scene = &materialized;
    let mut resolver = Resolver::new(scene, settings, measurer, calls, moment, *place);
    let owner = match owner {
        Some(id) => Some(*resolver.by_id.get(id)?),
        None => None,
    };
    if !resolver.vars_of(owner).contains_key(name) {
        return None;
    }
    to_value(resolver.var_value(owner, name))
}

/// The inputs a component's generator reads at a moment (feature 023, R-06): each parameter's
/// value (constant, keyed or bound) and the box's resolved size. `None` when `id` is not a
/// component of the scene.
#[allow(clippy::too_many_arguments)]
pub fn component_inputs<M: Measurer>(
    scene: &crate::model::Scene,
    settings: &crate::model::Settings,
    segment: usize,
    t: f64,
    measurer: &M,
    calls: &dyn super::Calls,
    place: &super::Place,
    id: &crate::ids::ElementId,
) -> Option<crate::component::Inputs> {
    use crate::component::ParamArg;
    let moment = super::Moment {
        segment: segment.min(scene.segments().len() - 1),
        t,
    };
    let materialized = crate::component::materialize_scene(scene, moment.segment, moment.t);
    let scene: &crate::model::Scene = &materialized;
    let mut resolver = Resolver::new(scene, settings, measurer, calls, moment, *place);
    let node = *resolver.by_id.get(id)?;
    let ElementKind::Component(component) = resolver.nodes[node].element.kind() else {
        return None;
    };
    let params: Vec<(String, ParamArg)> = component
        .params
        .iter()
        .map(|param| {
            let arg = match &param.value {
                crate::model::ParamValue::List(values) => ParamArg::List(values.clone()),
                crate::model::ParamValue::Scalar(_) => {
                    let carried = param
                        .carry
                        .as_ref()
                        .zip(param.ty.scalar())
                        .and_then(|(expr, ty)| resolver.carry_value(node, &param.name, ty, expr));
                    let value = super::bindings::to_value(carried.unwrap_or_else(|| {
                        resolver.var_value(Some(node), &format!("params.{}", param.name))
                    }))
                    .or_else(|| param.ty.scalar().map(|ty| ty.zero()))
                    .expect("a scalar parameter has a type");
                    ParamArg::Scalar(value)
                }
            };
            (param.name.clone(), arg)
        })
        .collect();
    let size = resolver.size(node);
    Some(crate::component::Inputs {
        w: size.w,
        h: size.h,
        params,
    })
}
