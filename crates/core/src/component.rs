//! Programmable components (feature 023): an element whose children a generator produces from
//! parameters and a box. The output is stored, so everything here is pure data; generators run
//! in the host (`Generators`), never in the evaluator.

pub mod bake;

use crate::ids::{ElementId, SceneId};
use crate::model::{
    Document, Element, ElementKind, OutputValue, Param, ParamType, Port, Scene, VarValue,
};
use crate::op::OpError;
use crate::track::Value;
use std::collections::HashSet;

pub use bake::ComponentBake;

/// What a generator produced: the children and the ports, with scratch IDs.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Output {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Element>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<Port>,
    /// The values reported with the output, sorted by name (feature 035).
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        with = "crate::model::output_values"
    )]
    pub values: Vec<OutputValue>,
}

/// The children and ports of a component at a moment, from stored data only (R-08): the base
/// output without a bake, else the bake's output there. Never calls a generator.
pub fn materialize_output(
    element: &Element,
    segment: usize,
    t: f64,
) -> Option<std::borrow::Cow<'_, Output>> {
    let ElementKind::Component(component) = element.kind() else {
        return None;
    };
    component.bake.as_ref()?.output_at(segment, t)
}

/// The component's children at a moment (R-08).
pub fn materialize(element: &Element, segment: usize, t: f64) -> std::borrow::Cow<'_, [Element]> {
    use std::borrow::Cow;
    match materialize_output(element, segment, t) {
        Some(Cow::Borrowed(output)) => Cow::Borrowed(&output.children),
        Some(Cow::Owned(output)) => Cow::Owned(output.children),
        None => Cow::Borrowed(element.children()),
    }
}

/// `scene` with every animated component's children and ports as they are at the moment, or the
/// scene itself when it has none. The evaluator reads this, so the editor, Play, Present and the
/// player all draw the same stored output (SC-006).
pub fn materialize_scene(scene: &Scene, segment: usize, t: f64) -> std::borrow::Cow<'_, Scene> {
    use std::borrow::Cow;
    fn animated(elements: &[Element]) -> bool {
        elements.iter().any(|e| {
            matches!(e.kind(), ElementKind::Component(c) if c.bake.is_some())
                || animated(e.children())
        })
    }
    // Copies the elements with each animated component's output in place of its children,
    // without copying the children it replaces.
    fn materialized(elements: &[Element], segment: usize, t: f64) -> Vec<Element> {
        elements
            .iter()
            .map(|element| {
                if let Some(output) = materialize_output(element, segment, t) {
                    let output = output.into_owned();
                    let mut copy = element.with_children_replaced(output.children);
                    if let ElementKind::Component(component) = &mut copy.kind {
                        component.ports = output.ports;
                        component.outputs = output.values;
                    }
                    copy
                } else if animated(element.children()) {
                    element.with_children_replaced(materialized(element.children(), segment, t))
                } else {
                    element.clone()
                }
            })
            .collect()
    }
    if !animated(scene.elements()) {
        return Cow::Borrowed(scene);
    }
    Cow::Owned(Scene {
        id: scene.id.clone(),
        name: scene.name.clone(),
        elements: materialized(scene.elements(), segment, t),
        segments: scene.segments.clone(),
        background: scene.background.clone(),
        vars: scene.vars.clone(),
        camera: scene.camera.clone(),
    })
}

/// One parameter's value at the moment being generated.
#[derive(Debug, Clone, PartialEq)]
pub enum ParamArg {
    Scalar(Value),
    List(Vec<Value>),
}

/// The values one generation reads: the box and the parameters in declaration order.
#[derive(Debug, Clone, PartialEq)]
pub struct Inputs {
    pub w: f64,
    pub h: f64,
    pub params: Vec<(String, ParamArg)>,
}

/// A parameter as the registered signature declares it.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamSpec {
    pub name: String,
    pub ty: ParamType,
    pub default: Param,
    pub range: Option<(f64, f64)>,
}

/// Why a generation failed (FR-011).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerateError {
    pub generator: String,
    pub message: String,
    pub file: Option<String>,
    pub line: Option<u32>,
}

impl std::fmt::Display for GenerateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "generator '{}': {}", self.generator, self.message)?;
        match (&self.file, self.line) {
            (Some(file), Some(line)) => write!(f, " ({file}:{line})"),
            (Some(file), None) => write!(f, " ({file})"),
            _ => Ok(()),
        }
    }
}

impl std::error::Error for GenerateError {}

/// The host that runs generators. Core only declares it, so it stays free of Python and threads.
pub trait Generators {
    /// Where `name` is defined: a project file and a line, when the host knows.
    fn source(&self, _name: &str) -> Option<(String, u32)> {
        None
    }

    /// Whether `name` is registered and usable now.
    fn has(&self, name: &str) -> bool;
    /// The declared parameters of `name`.
    fn signature(&self, name: &str) -> Option<Vec<ParamSpec>>;
    /// Runs `name`. Equal inputs give equal outputs (FR-020). `env` is what the host needs from
    /// the editor to run it (project settings, fonts); core never looks inside.
    fn generate(
        &self,
        name: &str,
        inputs: &Inputs,
        env: &dyn std::any::Any,
    ) -> Result<Output, GenerateError>;
    /// `generate`, run again even when the host remembers a result for these inputs. The stale
    /// check uses it to tell whether a generator gives the same output twice (FR-020).
    fn generate_fresh(
        &self,
        name: &str,
        inputs: &Inputs,
        env: &dyn std::any::Any,
    ) -> Result<Output, GenerateError> {
        self.generate(name, inputs, env)
    }
    /// Bumped whenever `name` is registered again or removed.
    fn generation(&self, name: &str) -> u64;
    /// The registered generators, for the palette.
    fn names(&self) -> Vec<String> {
        Vec::new()
    }
    /// Counts every registration and removal, so a session can tell that code changed.
    fn changes(&self) -> u64 {
        0
    }
}

/// A host with no generators: every generation fails and stored output stays in use.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoGenerators;

impl Generators for NoGenerators {
    fn has(&self, _name: &str) -> bool {
        false
    }
    fn signature(&self, _name: &str) -> Option<Vec<ParamSpec>> {
        None
    }
    fn generate(
        &self,
        name: &str,
        _inputs: &Inputs,
        _env: &dyn std::any::Any,
    ) -> Result<Output, GenerateError> {
        Err(GenerateError {
            generator: name.to_string(),
            message: "not registered".to_string(),
            file: None,
            line: None,
        })
    }
    fn generation(&self, _name: &str) -> u64 {
        0
    }
}

/// Every name an expression reads as the base of a reference, except call targets.
fn base_names(ast: &crate::expr::ast::Ast, out: &mut Vec<String>) {
    use crate::expr::ast::Node;
    match &ast.node {
        Node::Name(name) => out.push(name.clone()),
        Node::Member(inner, _, _) | Node::Unary(_, inner) => base_names(inner, out),
        Node::Point(a, b) | Node::Binary(_, a, b) => {
            base_names(a, out);
            base_names(b, out);
        }
        Node::Call(callee, args) => {
            if !matches!(callee.node, Node::Name(_)) {
                base_names(callee, out);
            }
            for arg in args {
                base_names(arg, out);
            }
        }
        _ => {}
    }
}

/// Expressions inside a component refer only to names inside it, `params`, `parent` and `self`
/// (data-model.md, "Validation"): a name that belongs to a scope outside is refused.
pub(crate) fn validate_scopes(scene: &Scene) -> Result<(), OpError> {
    let mut problem = Ok(());
    scene.walk(&mut |e| {
        if problem.is_err() || !matches!(e.kind(), ElementKind::Component(_)) {
            return;
        }
        let mut inside = HashSet::new();
        for child in e.children() {
            child.walk(&mut |d| {
                if let Some(name) = d.name() {
                    inside.insert(name.to_string());
                }
            });
        }
        let outside = |name: &str| {
            let mut scope = scene.locate(e.id()).map(|(parent, _)| parent);
            loop {
                let Some(parent) = scope else {
                    return false;
                };
                let (siblings, vars) = match parent {
                    Some(group) => (group.children(), group.vars()),
                    None => (scene.elements(), scene.vars()),
                };
                if vars.contains_key(name) || siblings.iter().any(|c| c.name() == Some(name)) {
                    return true;
                }
                let Some(group) = parent else {
                    return false;
                };
                scope = scene.locate(group.id()).map(|(next, _)| next);
            }
        };
        for child in e.children() {
            child.walk(&mut |d| {
                for expr in d.exprs().values() {
                    let mut names = Vec::new();
                    base_names(expr.ast(), &mut names);
                    for name in names {
                        let own = matches!(name.as_str(), "params" | "parent" | "self")
                            || inside.contains(&name);
                        if !own && outside(&name) && problem.is_ok() {
                            problem = Err(OpError::InvalidBinding(
                                "Expressions on descendants refer only to names inside the component, `params`, and `parent` up to the component".to_string(),
                            ));
                        }
                    }
                }
            });
        }
    });
    problem
}

/// Gives generated children the IDs of the previous output where the name path is the same, and
/// fresh ones where it is new (research R-04). `previous` lists every output the component has
/// stored: its base children and, when animated, each baked output.
pub fn assign_ids(
    previous: &[&[Element]],
    children: &mut [Element],
    alloc: &mut crate::ids::IdAllocator,
    scene: &Scene,
) {
    fn collect(
        elements: &[Element],
        path: &mut Vec<String>,
        out: &mut std::collections::HashMap<Vec<String>, ElementId>,
    ) {
        for element in elements {
            path.push(element.label().to_string());
            out.entry(path.clone()).or_insert_with(|| *element.id());
            collect(element.children(), path, out);
            path.pop();
        }
    }
    fn assign(
        elements: &mut [Element],
        path: &mut Vec<String>,
        known: &std::collections::HashMap<Vec<String>, ElementId>,
        alloc: &mut crate::ids::IdAllocator,
        scene: &Scene,
        renamed: &mut std::collections::HashMap<ElementId, ElementId>,
    ) {
        for element in elements {
            path.push(element.label().to_string());
            let id = match known.get(path.as_slice()) {
                Some(id) => *id,
                None => alloc.peek(scene, element.kind().id_prefix()),
            };
            alloc.remember(scene.id(), &id);
            renamed.insert(element.id, id);
            element.id = id;
            assign(&mut element.children, path, known, alloc, scene, renamed);
            path.pop();
        }
    }
    let mut known = std::collections::HashMap::new();
    for output in previous {
        collect(output, &mut Vec::new(), &mut known);
    }
    let mut renamed = std::collections::HashMap::new();
    assign(
        children,
        &mut Vec::new(),
        &known,
        alloc,
        scene,
        &mut renamed,
    );
    // `ids.rect1` among the children reads the element that had that ID before.
    for child in children {
        crate::copy::remap_ids(child, &renamed);
    }
}

/// What a reference into a component names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefTarget {
    /// A child, by its name path.
    Child(Vec<String>),
    Port(String),
    Param(String),
    /// A value the generator reports, read at the same moment: `outputs.theta`.
    Output(String),
    /// A value read at the end of an earlier segment: `outputs.previous.theta`, or
    /// `outputs.at_end(2)...` (the name is empty there, as the chain stops at the call).
    EarlierOutput(String),
}

/// An expression that resolves into a component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub scene: SceneId,
    /// The scene's name, for messages.
    pub scene_name: String,
    /// The element that owns the expression, or the group or component a variable or parameter
    /// belongs to. `None` is a slide variable.
    pub owner: Option<ElementId>,
    /// The owner's name, for messages.
    pub owner_name: String,
    /// What the expression is bound to: a property name, `vars.name` or `params.name`.
    pub site: String,
    pub text: String,
    pub target: RefTarget,
}

/// Expressions in any scene that resolve into `component` (in scene `scene`) and the targets
/// they name. Only the project's scenes are read, never generator code.
pub fn references_into(doc: &Document, scene: &SceneId, component: &ElementId) -> Vec<Reference> {
    doc.scene(scene)
        .map(|home| references_in(home, component))
        .unwrap_or_default()
}

/// `references_into` for a scene value, such as the result of previewing an edit.
pub fn references_in(home: &Scene, component: &ElementId) -> Vec<Reference> {
    let scene = home.id();
    let Some(target) = home.element(component) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    // Names reach a component through the scene they belong to only: other scenes have their
    // own elements.
    let mut scan =
        |scope: Option<&ElementId>, owner: Option<&Element>, site: String, text: &str| {
            let Ok(ast) = crate::expr::parse_ast(text) else {
                return;
            };
            let mut chains = Vec::new();
            reference_chains(&ast, &mut chains);
            for chain in chains {
                if let Some(hit) = reach(home, scope, &chain, target) {
                    found.push(Reference {
                        scene: scene.clone(),
                        scene_name: home.name().to_string(),
                        owner: owner.map(|e| *e.id()),
                        owner_name: owner
                            .map_or_else(|| "slide".to_string(), |e| e.label().to_string()),
                        site: site.clone(),
                        text: text.to_string(),
                        target: hit,
                    });
                }
            }
        };
    for (name, variable) in home.vars() {
        if let VarValue::Expr(expr) = &variable.value {
            scan(None, None, format!("vars.{name}"), expr.text());
        }
    }
    home.walk(&mut |e| {
        let scope = home
            .locate(e.id())
            .and_then(|(parent, _)| parent.map(|p| *p.id()));
        for (key, expr) in e.exprs() {
            scan(scope.as_ref(), Some(e), key.name().to_string(), expr.text());
        }
        for (name, variable) in e.vars() {
            if let VarValue::Expr(expr) = &variable.value {
                scan(Some(e.id()), Some(e), format!("vars.{name}"), expr.text());
            }
        }
        if let ElementKind::Component(component) = e.kind() {
            for param in &component.params {
                if let crate::model::ParamValue::Scalar(VarValue::Expr(expr)) = &param.value {
                    scan(
                        scope.as_ref(),
                        Some(e),
                        format!("params.{}", param.name),
                        expr.text(),
                    );
                }
                if let Some(carry) = &param.carry {
                    scan(
                        scope.as_ref(),
                        Some(e),
                        format!("params.{}", param.name),
                        carry.text(),
                    );
                }
            }
        }
    });
    found
}

/// The member chains an expression reads, each starting with its base name.
fn reference_chains(ast: &crate::expr::ast::Ast, out: &mut Vec<Vec<String>>) {
    use crate::expr::ast::Node;
    let mut chain: Vec<String> = Vec::new();
    let mut base = ast;
    while let Node::Member(inner, name, _) = &base.node {
        chain.push(name.clone());
        base = inner;
    }
    chain.reverse();
    match &base.node {
        Node::Name(name) => {
            let mut full = vec![name.clone()];
            full.extend(chain);
            out.push(full);
        }
        Node::Point(a, b) | Node::Binary(_, a, b) => {
            reference_chains(a, out);
            reference_chains(b, out);
        }
        Node::Unary(_, a) => reference_chains(a, out),
        Node::Call(callee, args) => {
            if !matches!(callee.node, Node::Name(_)) {
                reference_chains(callee, out);
            }
            for arg in args {
                reference_chains(arg, out);
            }
        }
        _ => {}
    }
}

/// Follows `chain` from `scope`; when it passes through `target`, what it names there.
fn reach(
    scene: &Scene,
    scope: Option<&ElementId>,
    chain: &[String],
    target: &Element,
) -> Option<RefTarget> {
    let (first, rest) = chain.split_first()?;
    let mut at = crate::expr::scope::resolve_first(scene, scope, first)?;
    let mut rest = rest;
    while at.id() != target.id() {
        let (next, tail) = rest.split_first()?;
        at = at
            .children()
            .iter()
            .find(|c| c.name() == Some(next.as_str()))?;
        rest = tail;
    }
    let (next, tail) = rest.split_first()?;
    match next.as_str() {
        "params" => tail.first().map(|name| RefTarget::Param(name.clone())),
        "ports" => tail.first().map(|name| RefTarget::Port(name.clone())),
        "outputs" => match tail.first().map(String::as_str) {
            Some("previous") => Some(RefTarget::EarlierOutput(
                tail.get(1).cloned().unwrap_or_default(),
            )),
            Some("at_end") => Some(RefTarget::EarlierOutput(String::new())),
            Some(name) => Some(RefTarget::Output(name.to_string())),
            None => None,
        },
        _ => {
            let mut path = vec![next.clone()];
            // The base output, then what an animated component has at other moments (R-11).
            let baked: Vec<Output> = match target.kind() {
                ElementKind::Component(c) => {
                    c.bake.as_ref().map(|b| b.outputs()).unwrap_or_default()
                }
                _ => Vec::new(),
            };
            let mut level = target
                .children()
                .iter()
                .chain(baked.iter().flat_map(|o| o.children.iter()))
                .find(|c| c.name() == Some(next.as_str()))?;
            for step in tail {
                match level
                    .children()
                    .iter()
                    .find(|c| c.name() == Some(step.as_str()))
                {
                    Some(deeper) => {
                        path.push(step.clone());
                        level = deeper;
                    }
                    None => break,
                }
            }
            Some(RefTarget::Child(path))
        }
    }
}
