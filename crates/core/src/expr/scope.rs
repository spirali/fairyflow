//! Names in expressions, from the scene's point of view: checking an expression when it is
//! set, and writing references to elements as the shortest name that reaches them.

use super::types::{Ty, TypeEnv, check as check_types};
use super::{Expr, Problem};
use crate::ids::{ElementId, IDS};
use crate::model::{ConstValue, Element, ElementKind, Scene, Settings, VarType};

fn is_component(element: &Element) -> bool {
    matches!(element.kind(), ElementKind::Component(_))
}
use crate::track::PropKey;

/// Why an expression was refused when it was set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckError {
    /// The byte range of the text the problem is about.
    pub start: usize,
    pub end: usize,
    pub message: String,
    /// A name that does not resolve, as opposed to a syntax or type problem.
    pub unknown_name: bool,
}

impl std::fmt::Display for CheckError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (at {})", self.message, self.start)
    }
}

fn var_type(ty: VarType) -> Ty {
    match ty {
        VarType::Number => Ty::Number,
        VarType::Color => Ty::Color,
        VarType::Bool => Ty::Bool,
        VarType::Str => Ty::Str,
        VarType::Point => Ty::Point,
    }
}

fn constant_type(value: &ConstValue) -> Ty {
    match value {
        ConstValue::Number(_) => Ty::Number,
        ConstValue::Color(_) => Ty::Color,
        ConstValue::Bool(_) => Ty::Bool,
        ConstValue::Str(_) => Ty::Str,
        ConstValue::Point(..) => Ty::Point,
        ConstValue::Dash(_) => Ty::Any,
    }
}

/// What the checker knows about the scene's names, from inside one group (`None` is the slide).
struct SceneTypes<'a> {
    scene: &'a Scene,
    settings: &'a Settings,
    scope: Option<ElementId>,
    /// Whether a name is a registered external function (feature 021).
    functions: &'a dyn Fn(&str) -> bool,
}

fn no_functions(_: &str) -> bool {
    false
}

impl SceneTypes<'_> {
    fn parent_of(&self, id: &ElementId) -> Option<ElementId> {
        self.scene
            .locate(id)
            .and_then(|(parent, _)| parent.map(|p| *p.id()))
    }
}

/// The member names that read a number, a point or a color, for the type of `a.member`.
fn member_type(base: Ty, member: &str, args: &[Ty]) -> Option<Ty> {
    let _ = args;
    Some(match member {
        "x" | "y" | "w" | "h" | "left" | "right" | "top" | "bottom" | "center_x" | "center_y"
        | "rotation" | "scale_x" | "scale_y" | "opacity" | "stroke_width" | "dash_offset"
        | "clip_left" | "clip_top" | "clip_right" | "clip_bottom" | "baseline" | "ascent"
        | "zoom" => Ty::Number,
        "pos" | "start" | "end" | "at" | "tangent" | "edge_toward" | "point" | "top_left"
        | "top_center" | "top_right" | "left_center" | "center" | "right_center"
        | "bottom_left" | "bottom_center" | "bottom_right" | "focus" => Ty::Point,
        "fill" | "stroke_color" => Ty::Color,
        "tag" | "line" | "lines" => Ty::Part,
        "content" => Ty::Element,
        "vars" | "params" | "ports" | "outputs" | "previous" | "at_end" => Ty::Any,
        // A child of a group; its kind is not known here.
        _ if base == Ty::Element => Ty::Element,
        _ => return None,
    })
}

impl TypeEnv for SceneTypes<'_> {
    fn name(&self, name: &str) -> Option<Ty> {
        if matches!(name, "self" | "parent" | "slide") {
            return Some(Ty::Element);
        }
        if name == IDS {
            return Some(Ty::Ids);
        }
        if matches!(name, "scene" | "deck") {
            return Some(Ty::Progress);
        }
        let mut scope = self.scope;
        if name == "params" {
            let mut at = scope;
            while let Some(id) = at {
                let element = self.scene.element(&id)?;
                if matches!(element.kind(), ElementKind::Component(_)) {
                    return Some(Ty::Any);
                }
                at = self.parent_of(&id);
            }
        }
        loop {
            let (vars, children): (_, &[Element]) = match &scope {
                Some(id) => {
                    let group = self.scene.element(id)?;
                    (group.vars(), group.children())
                }
                None => (self.scene.vars(), self.scene.elements()),
            };
            if let Some(variable) = vars.get(name) {
                return Some(var_type(variable.ty));
            }
            if children.iter().any(|c| c.name() == Some(name)) {
                return Some(Ty::Element);
            }
            match scope {
                None => break,
                // Names stop at a component: its inside does not see the slide around it.
                Some(id) if self.scene.element(&id).is_some_and(is_component) => break,
                Some(id) => scope = self.parent_of(&id),
            }
        }
        if let Some((_, constant)) = self.settings.constants.iter().find(|(n, _)| n == name) {
            return Some(constant_type(constant));
        }
        None
    }

    fn member(&self, base: Ty, member: &str, args: &[Ty]) -> Option<Ty> {
        if base == Ty::Ids {
            let id = ElementId::parse(member).ok()?;
            return self.scene.element(&id).map(|_| Ty::Element);
        }
        member_type(base, member, args)
    }

    fn function(&self, name: &str) -> bool {
        (self.functions)(name)
    }
}

/// Parses and checks `text` as the expression of `key` on `element`. Names that do not resolve
/// are refused (R-11); the types of what it reads are checked as far as they are known.
pub fn check(
    scene: &Scene,
    settings: &Settings,
    element: &ElementId,
    key: PropKey,
    text: &str,
) -> Result<Expr, CheckError> {
    check_with_functions(scene, settings, element, key, text, &no_functions)
}

/// Like `check`, but calls to names for which `functions` is true are accepted (typed `any`).
pub fn check_with_functions(
    scene: &Scene,
    settings: &Settings,
    element: &ElementId,
    key: PropKey,
    text: &str,
    functions: &dyn Fn(&str) -> bool,
) -> Result<Expr, CheckError> {
    let expr = Expr::parse(text, key).map_err(|e| CheckError {
        start: e.position,
        end: (e.position + 1).min(text.len()),
        message: format!("expected {}", e.expected),
        unknown_name: false,
    })?;
    let scope = scene
        .locate(element)
        .and_then(|(parent, _)| parent.map(|p| *p.id()));
    let env = SceneTypes {
        scene,
        settings,
        scope,
        functions,
    };
    let found = check_types(expr.ast(), &env, Some(key)).map_err(|e| CheckError {
        start: e.span.start,
        end: e.span.end,
        unknown_name: matches!(e.problem, Problem::Unresolved(_)),
        message: e.problem.to_string(),
    })?;
    let wanted: Ty = key.value_type().into();
    if found != wanted && found != Ty::Any {
        return Err(CheckError {
            start: 0,
            end: text.len(),
            message: format!(
                "{} is a {}, but this is a {}",
                key.name(),
                wanted.name(),
                found.name()
            ),
            unknown_name: false,
        });
    }
    Ok(expr)
}

/// Checks a variable's expression: a type of its own, names resolved from the group (or slide).
pub fn check_variable(
    scene: &Scene,
    settings: &Settings,
    owner: Option<&ElementId>,
    ty: VarType,
    text: &str,
) -> Result<Expr, CheckError> {
    check_variable_with_functions(scene, settings, owner, ty, text, &no_functions)
}

/// Like `check_variable`, accepting calls to registered functions.
pub fn check_variable_with_functions(
    scene: &Scene,
    settings: &Settings,
    owner: Option<&ElementId>,
    ty: VarType,
    text: &str,
    functions: &dyn Fn(&str) -> bool,
) -> Result<Expr, CheckError> {
    let expr = Expr::parse_for_variable(text, ty.zero()).map_err(|e| CheckError {
        start: e.position,
        end: (e.position + 1).min(text.len()),
        message: format!("expected {}", e.expected),
        unknown_name: false,
    })?;
    let env = SceneTypes {
        scene,
        settings,
        scope: owner.cloned(),
        functions,
    };
    let found = check_types(expr.ast(), &env, None).map_err(|e| CheckError {
        start: e.span.start,
        end: e.span.end,
        unknown_name: matches!(e.problem, Problem::Unresolved(_)),
        message: e.problem.to_string(),
    })?;
    let wanted = var_type(ty);
    if found != wanted && found != Ty::Any {
        return Err(CheckError {
            start: 0,
            end: text.len(),
            message: format!(
                "this is a {}, but the variable is a {}",
                found.name(),
                wanted.name()
            ),
            unknown_name: false,
        });
    }
    Ok(expr)
}

// ----- References as text -----

/// The element a name reaches from inside `scope` (`None` is the slide), if a child of some
/// enclosing group has it and no variable of a nearer scope hides it.
pub(crate) fn resolve_first<'a>(
    scene: &'a Scene,
    scope: Option<&ElementId>,
    name: &str,
) -> Option<&'a Element> {
    let mut scope = scope.cloned();
    loop {
        let (vars, children): (_, &[Element]) = match &scope {
            Some(id) => {
                let group = scene.element(id)?;
                (group.vars(), group.children())
            }
            None => (scene.vars(), scene.elements()),
        };
        if vars.contains_key(name) {
            return None;
        }
        if let Some(found) = children.iter().find(|c| c.name() == Some(name)) {
            return Some(found);
        }
        let id = scope?;
        if scene.element(&id).is_some_and(is_component) {
            return None;
        }
        scope = scene
            .locate(&id)
            .and_then(|(parent, _)| parent.map(|p| *p.id()));
    }
}

/// The names from the top level down to `id`, outermost first. An element nobody named has none.
fn path_names(scene: &Scene, id: &ElementId) -> Option<Vec<Option<String>>> {
    let mut names = Vec::new();
    let mut cursor = *id;
    loop {
        let element = scene.element(&cursor)?;
        names.push(element.name().map(str::to_string));
        match scene.locate(&cursor)? {
            (Some(parent), _) => cursor = *parent.id(),
            (None, _) => break,
        }
    }
    names.reverse();
    Some(names)
}

/// The shortest name or dotted path that reaches `target` from `reader`'s scope. Names are
/// lexical (FR-034), so a shorter form is used only where it reaches the same element. An
/// element that no run of names reaches is reached by its ID: `ids.rect4`.
pub fn reference_text(scene: &Scene, reader: &ElementId, target: &ElementId) -> Option<String> {
    let names = path_names(scene, target)?;
    let scope = scene
        .locate(reader)
        .and_then(|(parent, _)| parent.map(|p| *p.id()));
    for take in 1..=names.len() {
        let Some(tail) = names[names.len() - take..]
            .iter()
            .cloned()
            .collect::<Option<Vec<String>>>()
        else {
            continue;
        };
        let Some(first) = resolve_first(scene, scope.as_ref(), &tail[0]) else {
            continue;
        };
        // Follow the rest of the names down the children.
        let mut at = first;
        let mut ok = true;
        for name in &tail[1..] {
            match at
                .children()
                .iter()
                .find(|c| c.name() == Some(name.as_str()))
            {
                Some(next) => at = next,
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if ok && at.id() == target {
            return Some(tail.join("."));
        }
    }
    Some(format!("{IDS}.{target}"))
}

/// Replaces the internal tokens `⟨id⟩` in `text` by names the reader can use, and checks that
/// each one reaches the element it stands for (R-16).
pub fn relativize(scene: &Scene, reader: &ElementId, text: &str) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('⟨') {
        out.push_str(&rest[..open]);
        let after = &rest[open + '⟨'.len_utf8()..];
        let Some(close) = after.find('⟩') else {
            return Err("an unfinished element reference".to_string());
        };
        let id = ElementId::parse(&after[..close])
            .map_err(|_| format!("{} is not an element", &after[..close]))?;
        let name = reference_text(scene, reader, &id)
            .ok_or_else(|| format!("{id} is not in this scene"))?;
        out.push_str(&name);
        rest = &after[close + '⟩'.len_utf8()..];
    }
    out.push_str(rest);
    Ok(out)
}

/// The elements an element's expressions read, with the property that reads them: the deepest
/// element each dotted reference reaches (`card.title.y` reads `title`). Names that do not
/// resolve, and `self`, `parent` and `slide`, read nothing.
pub fn references(scene: &Scene, element: &ElementId) -> Vec<(PropKey, ElementId)> {
    let Some(owner) = scene.element(element) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for (key, expr) in owner.exprs() {
        let mut here: Vec<ElementId> = Vec::new();
        for (id, _) in reads(scene, element, expr.ast()) {
            if !here.contains(&id) {
                here.push(id);
            }
        }
        found.extend(here.into_iter().map(|id| (*key, id)));
    }
    found
}

/// The members that say where an element is on the slide, or lead to a part that does.
const PLACES: &[&str] = &[
    "x",
    "y",
    "left",
    "right",
    "top",
    "bottom",
    "center_x",
    "center_y",
    "baseline",
    "pos",
    "start",
    "end",
    "at",
    "edge_toward",
    "point",
    "top_left",
    "top_center",
    "top_right",
    "left_center",
    "center",
    "right_center",
    "bottom_left",
    "bottom_center",
    "bottom_right",
    "tag",
    "line",
    "lines",
    "content",
];

/// The elements whose place on the slide the expression of `element`'s `key` reads. Reading a
/// size, a style or a variable reads no place.
pub(crate) fn positions_read(scene: &Scene, element: &ElementId, key: PropKey) -> Vec<ElementId> {
    let Some(expr) = scene.element(element).and_then(|e| e.expr(key)) else {
        return Vec::new();
    };
    reads(scene, element, expr.ast())
        .into_iter()
        .filter(|(_, member)| member.as_deref().is_none_or(|m| PLACES.contains(&m)))
        .map(|(id, _)| id)
        .collect()
}

/// Every element reference in `ast`, read from `reader`'s scope, with the member read of it.
fn reads(
    scene: &Scene,
    reader: &ElementId,
    ast: &super::ast::Ast,
) -> Vec<(ElementId, Option<String>)> {
    use super::ast::Node;
    // A member chain is handled from its outermost member, so each chain counts once.
    fn visit(
        ast: &super::ast::Ast,
        scene: &Scene,
        scope: Option<&ElementId>,
        found: &mut Vec<(ElementId, Option<String>)>,
    ) {
        // Peel members off to the base name, remembering them from the inside out.
        let mut chain: Vec<&str> = Vec::new();
        let mut base = ast;
        while let Node::Member(inner, name, _) = &base.node {
            chain.push(name);
            base = inner;
        }
        chain.reverse();
        match &base.node {
            Node::Name(name) => {
                let (first, chain) = if name == IDS {
                    match chain.split_first() {
                        Some((id, rest)) => (
                            ElementId::parse(id).ok().and_then(|id| scene.element(&id)),
                            rest.to_vec(),
                        ),
                        None => (None, Vec::new()),
                    }
                } else {
                    (resolve_first(scene, scope, name), chain)
                };
                if let Some(mut at) = first {
                    let mut members = chain.into_iter();
                    let mut read = None;
                    for member in members.by_ref() {
                        match at.children().iter().find(|c| c.name() == Some(member)) {
                            Some(next) => at = next,
                            None => {
                                read = Some(member.to_string());
                                break;
                            }
                        }
                    }
                    found.push((*at.id(), read));
                }
            }
            Node::Point(a, b) | Node::Binary(_, a, b) => {
                visit(a, scene, scope, found);
                visit(b, scene, scope, found);
            }
            Node::Unary(_, a) => visit(a, scene, scope, found),
            Node::Call(callee, args) => {
                visit(callee, scene, scope, found);
                for arg in args {
                    visit(arg, scene, scope, found);
                }
            }
            _ => {}
        }
    }
    let scope = scene
        .locate(reader)
        .and_then(|(parent, _)| parent.map(|p| *p.id()));
    let mut found = Vec::new();
    visit(ast, scene, scope.as_ref(), &mut found);
    found
}
