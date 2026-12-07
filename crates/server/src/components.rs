//! Programmable components in the editor (feature 023). Generators run only here, at the two
//! commit points: the edit's own transaction gets the `SetComponentOutput` ops that bring each
//! affected component's stored output up to date, so undo restores both together (Principle II).
//! Nothing here runs when a scene is opened, played or exported.

use crate::generator_worker::{GenerateJob, Generated};
use crate::session::Session;
use fairyflow_core::component::{
    GenerateError, Inputs, Output, ParamArg, RefTarget, Reference, assign_ids, references_in,
};
use fairyflow_core::model::{Component, ParamValue, VarValue};
use fairyflow_core::{
    Element, ElementId, ElementKind, IdAllocator, Op, OpError, Scene, SceneId, Settings,
};
use fairyflow_raster::RenderContext;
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
    outputs: std::collections::HashMap<ElementId, LiveOutput>,
    /// The latest failure, kept for the drag's end.
    error: Option<GenerateError>,
    jobs: Vec<GenerateJob>,
    /// Warnings of the last regeneration, shown once its edit is committed (US5-8).
    pub(crate) warnings: Vec<String>,
}

/// The children, ports and reported values a drag last generated for a component.
type LiveOutput = (
    Vec<Element>,
    Vec<fairyflow_core::Port>,
    Vec<fairyflow_core::OutputValue>,
);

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

/// What a component's generator reads: one input for a constant component, or one per point of
/// each segment for an animated one (R-06).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Sampled {
    Constant(Inputs),
    Animated(Vec<SegmentInputs>),
}

/// The inputs at each grid frame (and step-key time) of one segment.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SegmentInputs {
    pub points: Vec<fairyflow_core::bake::TimePoint>,
    pub inputs: Vec<Inputs>,
}

/// Whether a component's output changes over time (R-06): a parameter or its box is keyed or
/// bound, or its parent lays it out.
pub(crate) fn is_animated(scene: &Scene, element: &Element) -> bool {
    use fairyflow_core::track::{PropKey, Property};
    let ElementKind::Component(component) = element.kind() else {
        return false;
    };
    let params = component.params.iter().any(|p| {
        p.carry.is_some()
            || matches!(
                p.value,
                ParamValue::Scalar(VarValue::Keys(_) | VarValue::Expr(_))
            )
    });
    let size = element.track(Property::W).is_some()
        || element.track(Property::H).is_some()
        || element.expr(PropKey::W).is_some()
        || element.expr(PropKey::H).is_some();
    let laid_out = scene
        .locate(element.id())
        .and_then(|(parent, _)| parent)
        .is_some_and(|parent| parent.kind().lays_out());
    params || size || laid_out
}

/// What the evaluator needs to read inputs over time.
pub(crate) struct SampleEnv<'a> {
    pub settings: &'a Settings,
    pub measurer: &'a RenderContext,
    pub calls: &'a dyn fairyflow_core::Calls,
    pub place: fairyflow_core::eval::Place,
}

/// Samples what `element`'s generator reads, evaluating `scene` where it must (R-06).
pub(crate) fn sample(scene: &Scene, element: &Element, env: &SampleEnv<'_>) -> Sampled {
    sample_noting(scene, element, env, &mut Vec::new())
}

/// The choice parameters of `inputs` whose value is not among the choices: `(name, value)`.
fn unlisted_choice(component: &Component, inputs: &Inputs) -> Option<(String, String)> {
    component.params.iter().find_map(|param| {
        if param.choices.is_empty() {
            return None;
        }
        let (_, arg) = inputs.params.iter().find(|(n, _)| *n == param.name)?;
        match arg {
            ParamArg::Scalar(fairyflow_core::Value::Str(text)) if !param.choices.contains(text) => {
                Some((param.name.clone(), text.clone()))
            }
            _ => None,
        }
    })
}

/// `sample`, with a warning for each choice value that is not allowed, once per parameter and
/// value. The previous point's inputs stand in for such a point, so its output is the last valid
/// one (R-03).
pub(crate) fn sample_noting(
    scene: &Scene,
    element: &Element,
    env: &SampleEnv<'_>,
    warnings: &mut Vec<String>,
) -> Sampled {
    let ElementKind::Component(component) = element.kind() else {
        return Sampled::Constant(Inputs {
            w: 0.0,
            h: 0.0,
            params: Vec::new(),
        });
    };
    if !is_animated(scene, element) {
        return Sampled::Constant(base_inputs(component));
    }
    let durations = scene.durations();
    let fallback = base_inputs(component);
    let mut last_valid = fallback.clone();
    Sampled::Animated(
        (0..scene.segments().len())
            .map(|segment| {
                let steps = fairyflow_core::bake::step_times(scene, segment);
                let points = fairyflow_core::bake::segment_points(durations[segment], &steps);
                let inputs = points
                    .iter()
                    .map(|point| {
                        let found = fairyflow_core::eval::component_inputs(
                            scene,
                            env.settings,
                            segment,
                            point.ms(),
                            env.measurer,
                            env.calls,
                            &env.place,
                            element.id(),
                        )
                        .unwrap_or_else(|| fallback.clone());
                        if let Some((name, value)) = unlisted_choice(component, &found) {
                            let text = format!(
                                "{}: parameter {name} = '{value}' at segment {}, {:.2} s is not a choice; the last valid output is kept",
                                element.label(),
                                segment + 1,
                                point.ms() / 1000.0
                            );
                            let seen = format!("{}: parameter {name} = '{value}'", element.label());
                            if !warnings.iter().any(|w| w.starts_with(&seen)) {
                                warnings.push(text);
                            }
                            last_valid.clone()
                        } else {
                            last_valid = found.clone();
                            found
                        }
                    })
                    .collect();
                SegmentInputs { points, inputs }
            })
            .collect(),
    )
}

/// The first stored constant or key value of a choice parameter that the generator's current
/// signature no longer allows, as `axis = 'h'`.
pub fn disallowed_choice(
    generators: &dyn fairyflow_core::component::Generators,
    component: &Component,
) -> Option<String> {
    let signature = generators.signature(&component.generator)?;
    for spec in &signature {
        if spec.default.choices.is_empty() {
            continue;
        }
        let Some(param) = component.param(&spec.name) else {
            continue;
        };
        let ParamValue::Scalar(var) = &param.value else {
            continue;
        };
        let values: Vec<&fairyflow_core::Value> = match var {
            VarValue::Const(v) => vec![v],
            VarValue::Keys(keys) => keys.iter().map(|k| &k.v).collect(),
            VarValue::Expr(_) => Vec::new(),
        };
        for value in values {
            if let fairyflow_core::Value::Str(text) = value
                && !spec.default.choices.contains(text)
            {
                return Some(format!("{} = '{text}'", spec.name));
            }
        }
    }
    None
}

/// What one regeneration made, with document IDs.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Produced {
    pub children: Vec<Element>,
    pub ports: Vec<fairyflow_core::Port>,
    pub values: Vec<fairyflow_core::OutputValue>,
    pub bake: Option<fairyflow_core::component::ComponentBake>,
}

/// Every output a component stores: its base output and each baked one.
pub(crate) fn stored_outputs(element: &Element) -> Vec<Output> {
    let mut outputs = vec![Output {
        children: element.children().to_vec(),
        ports: match element.kind() {
            ElementKind::Component(c) => c.ports.clone(),
            _ => Vec::new(),
        },
        values: match element.kind() {
            ElementKind::Component(c) => c.outputs.clone(),
            _ => Vec::new(),
        },
    }];
    if let ElementKind::Component(component) = element.kind()
        && let Some(bake) = &component.bake
    {
        outputs.extend(bake.outputs());
    }
    outputs
}

/// Runs `element`'s generator for every distinct sampled input and gives the outputs document
/// IDs, one per name path across all of them (R-04). `fresh` runs it even where the host
/// remembers a result (the purity check of the stale check).
pub(crate) fn produce(
    generators: &dyn fairyflow_core::component::Generators,
    scene: &Scene,
    element: &Element,
    sampled: &Sampled,
    env: &GenerateEnv,
    alloc: &mut IdAllocator,
    fresh: bool,
) -> Result<Produced, GenerateError> {
    let ElementKind::Component(component) = element.kind() else {
        return Ok(Produced {
            children: Vec::new(),
            ports: Vec::new(),
            values: Vec::new(),
            bake: None,
        });
    };
    let name = &component.generator;
    let run = |inputs: &Inputs| {
        if fresh {
            generators.generate_fresh(name, inputs, env)
        } else {
            generators.generate(name, inputs, env)
        }
    };
    let stored = stored_outputs(element);
    let mut known: Vec<Vec<Element>> = stored.iter().map(|o| o.children.clone()).collect();
    let mut assign = |output: &mut Output, known: &mut Vec<Vec<Element>>| {
        let lists: Vec<&[Element]> = known.iter().map(Vec::as_slice).collect();
        assign_ids(&lists, &mut output.children, alloc, scene);
        known.push(output.children.clone());
    };
    match sampled {
        Sampled::Constant(inputs) => {
            let mut output = run(inputs)?;
            assign(&mut output, &mut known);
            Ok(Produced {
                children: output.children,
                ports: output.ports,
                values: output.values,
                bake: None,
            })
        }
        Sampled::Animated(segments) => {
            // One run per distinct input, in the order first met.
            let mut distinct: Vec<(&Inputs, Output)> = Vec::new();
            let mut index: Vec<Vec<usize>> = Vec::new();
            for segment in segments {
                let mut at = Vec::with_capacity(segment.inputs.len());
                for inputs in &segment.inputs {
                    let found = distinct.iter().position(|(seen, _)| *seen == inputs);
                    let i = match found {
                        Some(i) => i,
                        None => {
                            let mut output = run(inputs)?;
                            assign(&mut output, &mut known);
                            distinct.push((inputs, output));
                            distinct.len() - 1
                        }
                    };
                    at.push(i);
                }
                index.push(at);
            }
            let outputs: Vec<&Output> = distinct.iter().map(|(_, o)| o).collect();
            let per_segment: Vec<Vec<&Output>> = index
                .iter()
                .map(|at| at.iter().map(|&i| outputs[i]).collect())
                .collect();
            let samples: Vec<fairyflow_core::component::bake::SegmentSamples<'_>> = segments
                .iter()
                .zip(&per_segment)
                .map(
                    |(segment, outputs)| fairyflow_core::component::bake::SegmentSamples {
                        points: &segment.points,
                        outputs,
                    },
                )
                .collect();
            let bake = fairyflow_core::component::bake::build_bake(&samples);
            let base = per_segment
                .first()
                .and_then(|o| o.first())
                .map(|o| (*o).clone())
                .unwrap_or_default();
            Ok(Produced {
                children: base.children,
                ports: base.ports,
                values: base.values,
                bake: Some(bake),
            })
        }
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
                            RefTarget::Output(name) => format!("outputs.{name}"),
                            RefTarget::EarlierOutput(name) => format!("outputs.previous.{name}"),
                        };
                        format!(
                            "scene \"{}\" {owner}.{} -> {component}.{target}",
                            r.scene_name, r.site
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

/// The input expressions of a component: its bound parameters and carries, with the parameter
/// they belong to.
fn input_exprs(component: &Component) -> Vec<(&str, &fairyflow_core::Expr)> {
    let mut found = Vec::new();
    for param in &component.params {
        if let ParamValue::Scalar(VarValue::Expr(expr)) = &param.value {
            found.push((param.name.as_str(), expr));
        }
        if let Some(carry) = &param.carry {
            found.push((param.name.as_str(), carry));
        }
    }
    found
}

/// The segments (from 0) a component reads of its own outputs with `at_end(..)` in its inputs,
/// by parameter name.
fn own_at_end_reads(
    scene: &Scene,
    element: &Element,
    component: &Component,
) -> Vec<(String, usize)> {
    use fairyflow_core::expr::ast::Node;
    let mut found = Vec::new();
    for (param, expr) in input_exprs(component) {
        expr.ast().walk(&mut |node| {
            let Node::Call(callee, args) = &node.node else {
                return;
            };
            let Node::Member(receiver, method, _) = &callee.node else {
                return;
            };
            let Node::Member(base, outputs, _) = &receiver.node else {
                return;
            };
            let own = matches!(&base.node, Node::Name(n) if n == "self" || Some(n.as_str()) == element.name());
            if method != "at_end" || outputs != "outputs" || !own {
                return;
            }
            let at = match args.first().map(|a| &a.node) {
                Some(Node::Number(n)) if *n >= 1.0 => Some(*n as usize - 1),
                Some(Node::Str(cue)) => scene
                    .segments()
                    .iter()
                    .position(|s| s.cue() == Some(cue.as_str())),
                _ => None,
            };
            if let Some(at) = at {
                found.push((param.to_string(), at));
            }
        });
    }
    found
}

/// Refuses inputs that would make a component's output depend on itself at the same moment:
/// a parameter or box bound to its own children, outputs or ports, or components that read each
/// other's (FR-024, R-09). Reading an earlier segment is fine, unless it reads a segment the
/// component is itself alive in.
fn check_cycles(scene: &Scene) -> Result<(), Refusal> {
    let ids = components_of(scene);
    // Same-moment edges: reader -> read.
    let mut edges: Vec<(ElementId, ElementId, String)> = Vec::new();
    for id in &ids {
        let Some(element) = scene.element(id) else {
            continue;
        };
        for reference in references_in(scene, id) {
            let input = reference.site.starts_with("params.")
                || matches!(reference.site.as_str(), "w" | "h");
            if reference.owner == Some(*id)
                && input
                && matches!(reference.target, RefTarget::Child(_))
            {
                return Err(Refusal::Op(OpError::InvalidBinding(format!(
                    "{}.{} = {} would depend on itself (cycle): it reads the component's own children",
                    element.label(),
                    reference.site,
                    reference.text
                ))));
            }
            let same_moment = matches!(
                reference.target,
                RefTarget::Child(_) | RefTarget::Port(_) | RefTarget::Output(_)
            );
            if input
                && same_moment
                && let Some(owner) = reference.owner
                && ids.contains(&owner)
            {
                if owner == *id {
                    return Err(Refusal::Op(OpError::InvalidBinding(format!(
                        "{}.{} = {} would depend on itself (cycle)",
                        element.label(),
                        reference.site,
                        reference.text
                    ))));
                }
                edges.push((owner, *id, reference.text.clone()));
            }
        }
    }
    // A cycle among components: walk the readers' edges.
    for (start, _, _) in &edges {
        let mut path = vec![*start];
        if let Some(cycle) = find_cycle(&edges, &mut path) {
            let names: Vec<String> = cycle
                .iter()
                .map(|id| {
                    scene
                        .element(id)
                        .map_or_else(|| id.to_string(), |e| e.label().to_string())
                })
                .collect();
            return Err(Refusal::Op(OpError::InvalidBinding(format!(
                "these components would depend on each other (cycle): {}",
                names.join(" -> ")
            ))));
        }
    }
    // A component that reads the end of a segment it is alive in reads what it is making.
    for id in &ids {
        let Some(element) = scene.element(id) else {
            continue;
        };
        let ElementKind::Component(component) = element.kind() else {
            continue;
        };
        let (first, last) = scene.lifetime_range(element.lifetime());
        for (param, at) in own_at_end_reads(scene, element, component) {
            if (first..=last).contains(&at) {
                return Err(Refusal::Op(OpError::InvalidBinding(format!(
                    "{}.params.{param} reads its own outputs at the end of segment {}, which it is alive in: it would depend on itself (cycle)",
                    element.label(),
                    at + 1
                ))));
            }
        }
    }
    Ok(())
}

/// A cycle that starts at `path[0]`, following reader -> read edges.
fn find_cycle(
    edges: &[(ElementId, ElementId, String)],
    path: &mut Vec<ElementId>,
) -> Option<Vec<ElementId>> {
    let last = *path.last()?;
    for (reader, read, _) in edges {
        if *reader != last {
            continue;
        }
        if *read == path[0] {
            let mut cycle = path.clone();
            cycle.push(*read);
            return Some(cycle);
        }
        if !path.contains(read) {
            path.push(*read);
            if let Some(found) = find_cycle(edges, path) {
                return Some(found);
            }
            path.pop();
        }
    }
    None
}

/// The components of `scene` in the order they must be regenerated: one that reads another's
/// children, ports or outputs (at the same moment) comes after it. Otherwise document order.
fn dependency_order(scene: &Scene) -> Vec<ElementId> {
    let ids = components_of(scene);
    let mut needs: Vec<Vec<ElementId>> = vec![Vec::new(); ids.len()];
    for (at, id) in ids.iter().enumerate() {
        for reference in references_in(scene, id) {
            let same_moment = matches!(
                reference.target,
                RefTarget::Child(_) | RefTarget::Port(_) | RefTarget::Output(_)
            );
            if let Some(owner) = reference.owner
                && owner != *id
                && same_moment
                && let Some(reader) = ids.iter().position(|other| *other == owner)
            {
                needs[reader].push(ids[at]);
            }
        }
    }
    let mut done: Vec<ElementId> = Vec::new();
    while done.len() < ids.len() {
        let next = ids
            .iter()
            .enumerate()
            .find(|(at, id)| !done.contains(id) && needs[*at].iter().all(|n| done.contains(n)));
        match next {
            Some((_, id)) => done.push(*id),
            // A cycle: the rest keep their order (cycles are refused by `check_cycles`).
            None => done.extend(
                ids.iter()
                    .filter(|id| !done.contains(id))
                    .copied()
                    .collect::<Vec<_>>(),
            ),
        }
    }
    done
}

/// The components that read an earlier segment's outputs, through a carry or an expression, and
/// the components they read: the ones whose output depends on its own past.
fn chain_members(scene: &Scene) -> Vec<ElementId> {
    let mut members: Vec<ElementId> = Vec::new();
    for id in components_of(scene) {
        if let Some(ElementKind::Component(c)) = scene.element(&id).map(Element::kind)
            && c.params.iter().any(|p| p.carry.is_some())
            && !members.contains(&id)
        {
            members.push(id);
        }
        for reference in references_in(scene, &id) {
            if matches!(reference.target, RefTarget::EarlierOutput(_)) {
                if !members.contains(&id) {
                    members.push(id);
                }
                if let Some(owner) = reference.owner
                    && components_of(scene).contains(&owner)
                    && !members.contains(&owner)
                {
                    members.push(owner);
                }
            }
        }
    }
    members
}

/// `members` in the order of `dependency_order`.
fn order_of(scene: &Scene, members: &[ElementId]) -> Vec<ElementId> {
    dependency_order(scene)
        .into_iter()
        .filter(|id| members.contains(id))
        .collect()
}

/// The references into animated components whose target exists at some moments and not at
/// others (R-11), as messages.
fn partial_references(scene: &Scene) -> Vec<String> {
    let mut found = Vec::new();
    for id in components_of(scene) {
        let Some(element) = scene.element(&id) else {
            continue;
        };
        let ElementKind::Component(component) = element.kind() else {
            continue;
        };
        if component.bake.is_none() {
            continue;
        }
        let outputs = stored_outputs(element);
        let per_output: Vec<Vec<Vec<String>>> = outputs
            .iter()
            .map(|o| {
                let mut all = Vec::new();
                paths(&o.children, &mut Vec::new(), &mut all);
                all
            })
            .collect();
        for reference in references_in(scene, &id) {
            if let RefTarget::Child(path) = &reference.target {
                let present = per_output.iter().filter(|p| p.contains(path)).count();
                if present > 0 && present < per_output.len() {
                    found.push(format!(
                        "{}.{} -> {}.{} is missing at some times; {} is not drawn then",
                        reference.owner_name,
                        reference.site,
                        element.label(),
                        path.join("."),
                        reference.owner_name
                    ));
                }
            }
        }
    }
    found
}

/// A console command as it runs when the author accepted breaking references: a parameter
/// assignment becomes `params.update(..., force=True)`, anything else is preceded by
/// `ff.allow_break()`.
pub(crate) fn forced_command(command: &str) -> String {
    let single = !command.contains('\n');
    if single
        && let Some((left, value)) = command.split_once(" = ")
        && let Some((target, name)) = left.rsplit_once(".params.")
        && fairyflow_core::ids::is_valid_member_name(name)
    {
        return format!("{target}.params.update({name}={value}, force=True)");
    }
    format!("ff.allow_break()\n{command}")
}

/// Whether a component's parameters or box are bound to expressions that call functions.
fn calls_functions(element: &Element) -> bool {
    use fairyflow_core::track::PropKey;
    let ElementKind::Component(component) = element.kind() else {
        return false;
    };
    let calls = |expr: &fairyflow_core::Expr| {
        let mut found = false;
        expr.ast().walk(&mut |node| {
            if let fairyflow_core::expr::Node::Call(callee, _) = &node.node
                && fairyflow_core::expr::interp::is_external_call(callee).is_some()
            {
                found = true;
            }
        });
        found
    };
    component.params.iter().any(|p| match &p.value {
        ParamValue::Scalar(VarValue::Expr(expr)) => calls(expr),
        _ => false,
    }) || [PropKey::W, PropKey::H]
        .into_iter()
        .any(|key| element.expr(key).is_some_and(calls))
}

fn components_of(scene: &Scene) -> Vec<ElementId> {
    let mut found = Vec::new();
    scene.walk(&mut |e| {
        if matches!(e.kind(), ElementKind::Component(_)) {
            found.push(*e.id());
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
        self.refresh_components_with(ops, alloc, force, &[])
    }

    /// `refresh_components`, also running the generators of `regenerate` with the current code
    /// even where their inputs are unchanged (`s.regenerate()`, `ff.update_stale()`).
    pub(crate) fn refresh_components_with(
        &self,
        ops: &mut Vec<Op>,
        alloc: &mut IdAllocator,
        force: bool,
        regenerate: &[(SceneId, ElementId)],
    ) -> Result<(), Refusal> {
        self.live.borrow_mut().warnings.clear();
        let mut scenes: Vec<SceneId> = regenerate
            .iter()
            .filter(|(scene, _)| self.document.scene(scene).is_some())
            .map(|(scene, _)| scene.clone())
            .collect();
        scenes.dedup();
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
            let mut after = self
                .document
                .preview_scene(&scene_id, &scene_ops)
                .map_err(Refusal::from)?;
            check_cycles(&after)?;
            let before = self.document.scene(&scene_id);
            let start = added.len();
            // A component that reads another's children, ports or outputs comes after it, and
            // reads what that one has just made (R-10).
            let order = dependency_order(&after);
            for id in order {
                let Some(element) = after.element(&id).cloned() else {
                    continue;
                };
                let element = &element;
                let ElementKind::Component(component) = element.kind() else {
                    continue;
                };
                let previous_element = before.and_then(|scene| scene.element(element.id()));
                let previous = previous_element.and_then(|e| match e.kind() {
                    ElementKind::Component(c) => Some(c),
                    _ => None,
                });
                let is_new = previous.is_none();
                let asked = regenerate.contains(&(scene_id.clone(), id));
                let mut noted = Vec::new();
                let sampled = sample_noting(&after, element, &self.sample_env(&after), &mut noted);
                self.live.borrow_mut().warnings.extend(noted);
                // Its own parameters, box, keys or bindings changed, as opposed to something
                // its bound inputs read.
                let own = previous_element.is_some_and(|p| {
                    p.kind() != element.kind()
                        || p.tracks() != element.tracks()
                        || p.exprs() != element.exprs()
                });
                let changed = asked
                    || match (previous, previous_element, before) {
                        (Some(p), Some(pe), Some(before)) => {
                            p.generator != component.generator
                                || sample(before, pe, &self.sample_env(before)) != sampled
                        }
                        _ => false,
                    };
                // A pasted component brings its output; only a new empty one is generated.
                let needs = changed || (is_new && element.children().is_empty());
                if !needs {
                    continue;
                }
                if let Some(value) = disallowed_choice(&*self.generators, component) {
                    return Err(Refusal::Op(OpError::InvalidKey(format!(
                        "{}: choice no longer allowed: {value}",
                        element.label()
                    ))));
                }
                if !self.generators.has(&component.generator) {
                    if changed && (own || asked) {
                        return Err(locked(component, &element.label()).into());
                    }
                    if changed {
                        return Err(Refusal::Op(OpError::InvalidBinding(format!(
                            "{} reads this element through its parameters and its generator '{}' is missing",
                            element.label(),
                            component.generator
                        ))));
                    }
                    continue;
                }
                let mut run = Run {
                    env: &env,
                    alloc,
                    force,
                };
                let made = self.regenerate(&after, element, &sampled, &mut run)?;
                if made.is_some() {
                    added.extend(made);
                    // What the next components read is this output, not the old one.
                    let mut so_far = scene_ops.clone();
                    so_far.extend(added[start..].iter().cloned());
                    if let Ok(next) = self.document.preview_scene(&scene_id, &so_far) {
                        after = next;
                    }
                }
            }
            // Components linked through earlier segments are made segment by segment: each round
            // reads the ends the last one wrote, so the chain settles within as many rounds as
            // there are segments (R-10). Nothing changed, nothing to settle.
            if added.len() > start {
                let chain = chain_members(&after);
                let rounds = after.segments().len();
                for _ in 0..rounds {
                    let mut moved = false;
                    for id in order_of(&after, &chain) {
                        let Some(element) = after.element(&id).cloned() else {
                            continue;
                        };
                        if !self.generators.has(&match element.kind() {
                            ElementKind::Component(c) => c.generator.clone(),
                            _ => continue,
                        }) {
                            continue;
                        }
                        let mut noted = Vec::new();
                        let sampled =
                            sample_noting(&after, &element, &self.sample_env(&after), &mut noted);
                        let mut run = Run {
                            env: &env,
                            alloc,
                            force: true,
                        };
                        let Some(made) = self.regenerate(&after, &element, &sampled, &mut run)?
                        else {
                            continue;
                        };
                        moved = true;
                        // One output per component in the edit: the last round's replaces the
                        // one before.
                        added.retain(|op| {
                            !matches!(op, Op::SetComponentOutput { scene, id: made_id, .. }
                                if *scene == scene_id && *made_id == id)
                        });
                        added.push(made);
                        let mut so_far = scene_ops.clone();
                        so_far.extend(added[start..].iter().cloned());
                        if let Ok(next) = self.document.preview_scene(&scene_id, &so_far) {
                            after = next;
                        }
                    }
                    if !moved {
                        break;
                    }
                }
            }
            // References to parts that the new outputs have only at some moments (US5-8).
            let mut all_ops = scene_ops.clone();
            all_ops.extend(added[start..].iter().cloned());
            if let Ok(last) = self.document.preview_scene(&scene_id, &all_ops) {
                let earlier = before.map(partial_references).unwrap_or_default();
                let mut live = self.live.borrow_mut();
                live.warnings.extend(
                    partial_references(&last)
                        .into_iter()
                        .filter(|w| !earlier.contains(w)),
                );
            }
        }
        ops.extend(added);
        Ok(())
    }

    /// The ops that bring the components of `scene` that `outdated` names up to date. A
    /// component whose generator fails, or whose update would break references, keeps its
    /// output; the others still update, and the reasons come back with the ops.
    fn scene_refresh_ops(
        &self,
        scene: &Scene,
        outdated: &[ElementId],
        force: bool,
    ) -> (Vec<Op>, Vec<String>) {
        let env = self.generate_env();
        let mut allocator = self.id_allocator.clone();
        let mut ops = Vec::new();
        let mut problems = Vec::new();
        for id in outdated {
            let Some(element) = scene.element(id) else {
                continue;
            };
            let ElementKind::Component(component) = element.kind() else {
                continue;
            };
            if !self.generators.has(&component.generator) {
                continue;
            }
            let sampled = sample(scene, element, &self.sample_env(scene));
            let mut run = Run {
                env: &env,
                alloc: &mut allocator,
                force,
            };
            match self.regenerate(scene, element, &sampled, &mut run) {
                Ok(op) => ops.extend(op),
                Err(refusal) => problems.push(refusal.to_string()),
            }
        }
        (ops, problems)
    }

    /// The components of `scene` whose output came from an older version of their generator's
    /// code in this session. Components never compared with the code are not among them: the
    /// stale check offers those, and never applies them (FR-019).
    fn outdated_components(&self, scene: &Scene) -> Vec<ElementId> {
        components_of(scene)
            .into_iter()
            .filter(|id| {
                let Some(ElementKind::Component(component)) = scene.element(id).map(|e| e.kind())
                else {
                    return false;
                };
                if !self.generators.has(&component.generator) {
                    return false;
                }
                let generation = self.generators.generation(&component.generator);
                self.stale
                    .checked
                    .get(&(scene.id().clone(), *id))
                    .is_some_and(|seen| *seen != generation)
            })
            .collect()
    }

    /// Reloading code (or registering a generator) updates the open scene's components in one
    /// step, and marks the other scenes to be updated when they are opened (FR-018). A generator
    /// seen for the first time in this session starts the stale check instead.
    pub(crate) fn poll_generator_changes(&mut self) {
        // As for functions: not while the console thread runs Python.
        if self.console_stuck() {
            return;
        }
        let changes = self.generators.changes();
        if changes == self.generator_changes {
            return;
        }
        self.generator_changes = changes;
        let outdated: Vec<SceneId> = self
            .document
            .scenes()
            .iter()
            .filter(|scene| !self.outdated_components(scene).is_empty())
            .map(|scene| scene.id().clone())
            .collect();
        self.outdated_scenes.extend(outdated);
        let current = self.current_scene.clone();
        self.update_components_of(&current);
        self.schedule_stale_check();
        self.publish_properties();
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
        let mut outdated = self.outdated_components(&found);
        // Components whose bound inputs call a function that was registered again (R-12).
        let called: Vec<ElementId> = self
            .function_outdated
            .iter()
            .filter(|(s, _)| s == scene)
            .map(|(_, id)| *id)
            .collect();
        for id in called {
            self.function_outdated.remove(&(scene.clone(), id));
            if !outdated.contains(&id) {
                outdated.push(id);
            }
        }
        let (ops, problems) = self.scene_refresh_ops(&found, &outdated, false);
        if !ops.is_empty()
            && let Err(refusal) = self.commit_forced(ops, false)
        {
            self.component_notice(&refusal.to_string());
        }
        // Each was compared with the current code, whether it changed, failed or not.
        for id in outdated {
            if let Some(ElementKind::Component(component)) = found.element(&id).map(|e| e.kind()) {
                let generation = self.generators.generation(&component.generator);
                self.stale.checked.insert((scene.clone(), id), generation);
            }
        }
        for problem in problems {
            self.component_notice(&problem);
        }
    }

    /// A function was registered again: components whose bound inputs call functions are
    /// generated again, the open scene's now and the others when opened (R-12, T060).
    pub(crate) fn functions_changed_for_components(&mut self) {
        let mut found = Vec::new();
        for scene in self.document.scenes() {
            for id in components_of(scene) {
                if scene.element(&id).is_some_and(calls_functions) {
                    found.push((scene.id().clone(), id));
                }
            }
        }
        if found.is_empty() {
            return;
        }
        for (scene, id) in found {
            self.outdated_scenes.insert(scene.clone());
            self.function_outdated.insert((scene, id));
        }
        let current = self.current_scene.clone();
        self.update_components_of(&current);
    }

    /// Asks the author whether to break the references `refusal` lists; accepting runs
    /// `command` with `force=True` (FR-012, T032).
    pub(crate) fn offer_break(&mut self, refusal: &str, command: &str) {
        let references = refusal
            .split_once("reference: ")
            .or_else(|| refusal.split_once("references: "))
            .map(|(_, rest)| rest.split("; pass force=True").next().unwrap_or(rest))
            .map(|list| list.split(", ").map(str::to_string).collect())
            .unwrap_or_default();
        self.send(crate::protocol::ServerMessage::ConfirmBreak {
            text: refusal.lines().next().unwrap_or(refusal).to_string(),
            references,
            command: forced_command(command),
        });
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
                        id,
                        generator: component.generator.clone(),
                        inputs,
                        env: env(),
                        generators: self.generators.clone(),
                    });
                }
                if let Some((children, ports, outputs)) =
                    self.live.borrow().outputs.get(&id).cloned()
                {
                    let mut children = children;
                    assign_ids(&[element.children()], &mut children, &mut allocator, &after);
                    // A drag shows the base output; the commit bakes again.
                    shown.push(Op::SetComponentOutput {
                        scene: scene_id.clone(),
                        id,
                        children,
                        ports,
                        outputs,
                        bake: None,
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
                        .insert(done.id, (output.children, output.ports, output.values));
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
        sampled: &Sampled,
        run: &mut Run<'_>,
    ) -> Result<Option<Op>, Refusal> {
        let ElementKind::Component(component) = element.kind() else {
            return Ok(None);
        };
        let (env, alloc, force) = (run.env, &mut *run.alloc, run.force);
        let produced = produce(
            &*self.generators,
            scene,
            element,
            sampled,
            env,
            alloc,
            false,
        )
        .map_err(|error| failure(&element.label(), &error))?;
        if !force {
            let broken = broken_references(scene, element, &produced);
            if !broken.is_empty() {
                return Err(Refusal::WouldBreak {
                    component: element.label().to_string(),
                    references: broken,
                });
            }
        }
        if produced.children == element.children()
            && produced.ports == component.ports
            && produced.values == component.outputs
            && produced.bake == component.bake
        {
            return Ok(None);
        }
        Ok(Some(Op::SetComponentOutput {
            scene: scene.id().clone(),
            id: *element.id(),
            children: produced.children,
            ports: produced.ports,
            outputs: produced.values,
            bake: produced.bake,
        }))
    }

    /// What sampling inputs reads from the session.
    pub(crate) fn sample_env<'a>(&'a self, scene: &Scene) -> SampleEnv<'a> {
        SampleEnv {
            settings: self.document.settings(),
            measurer: &self.context,
            calls: &*self.calls,
            place: self.document.place_for(scene),
        }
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

/// The references that name a child or port that some stored output has and no new one has
/// (R-10): a part present at only some moments does not break (R-11).
fn broken_references(scene: &Scene, element: &Element, produced: &Produced) -> Vec<Reference> {
    let before_outputs = stored_outputs(element);
    let mut after_outputs = vec![Output {
        children: produced.children.clone(),
        ports: produced.ports.clone(),
        values: produced.values.clone(),
    }];
    if let Some(bake) = &produced.bake {
        after_outputs.extend(bake.outputs());
    }
    let collect = |outputs: &[Output]| {
        let mut found = Vec::new();
        let mut ports = Vec::new();
        let mut values = Vec::new();
        for output in outputs {
            paths(&output.children, &mut Vec::new(), &mut found);
            ports.extend(output.ports.iter().map(|p| p.name.clone()));
            values.extend(output.values.iter().map(|v| v.name.clone()));
        }
        (found, ports, values)
    };
    let (before, before_ports, before_values) = collect(&before_outputs);
    let (after, after_ports, after_values) = collect(&after_outputs);
    references_in(scene, element.id())
        .into_iter()
        .filter(|reference| match &reference.target {
            RefTarget::Child(path) => before.contains(path) && !after.contains(path),
            RefTarget::Port(name) => before_ports.contains(name) && !after_ports.contains(name),
            RefTarget::Param(_) => false,
            RefTarget::Output(name) | RefTarget::EarlierOutput(name) => {
                before_values.contains(name) && !after_values.contains(name)
            }
        })
        .collect()
}
