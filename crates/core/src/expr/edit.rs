//! Edits that bind and unbind properties, as lists of ops: the keys or other bindings that the
//! new one replaces go in the same list, so one command is one undo step.

use super::Expr;
use crate::coord::{Coord, Ratio};
use crate::ids::ElementId;
use crate::model::{Element, ElementKind, Placement, Scene};
use crate::op::{Op, OpError};
use crate::path_end::PathEnd;
use crate::track::{PropKey, Property, Value};

fn invalid(message: impl Into<String>) -> OpError {
    OpError::InvalidBinding(message.into())
}

fn clear_track(scene: &Scene, element: &Element, property: Property) -> Option<Op> {
    element.track(property).map(|_| Op::SetTrack {
        scene: scene.id().clone(),
        id: element.id().clone(),
        property,
        track: Vec::new(),
    })
}

fn set_expr(scene: &Scene, id: &ElementId, key: PropKey, expr: Option<Expr>) -> Op {
    Op::SetExpression {
        scene: scene.id().clone(),
        element: id.clone(),
        key,
        expr,
    }
}

/// The two axes a pair property drives, and the pair that drives them.
fn pair_axes(key: PropKey) -> Option<(PropKey, PropKey)> {
    match key {
        PropKey::Pos => Some((PropKey::X, PropKey::Y)),
        PropKey::End => Some((PropKey::EndX, PropKey::EndY)),
        _ => None,
    }
}

fn pair_of(key: PropKey) -> Option<(PropKey, bool)> {
    match key {
        PropKey::X => Some((PropKey::Pos, true)),
        PropKey::Y => Some((PropKey::Pos, false)),
        PropKey::EndX => Some((PropKey::End, true)),
        PropKey::EndY => Some((PropKey::End, false)),
        _ => None,
    }
}

/// The ops that bind `key` of `element` to `expr` (whose fallback the caller has set): they
/// drop what the binding replaces, and split a pair binding when one of its axes is bound
/// on its own (FR-025, FR-026).
pub fn set_expression_ops(
    scene: &Scene,
    element: &ElementId,
    key: PropKey,
    expr: Expr,
) -> Result<Vec<Op>, OpError> {
    let target = scene
        .element(element)
        .ok_or_else(|| OpError::UnknownElement(element.to_string()))?;
    if !key.applies_to(target.kind()) {
        return Err(OpError::PropertyNotOnKind(
            key.name().to_string(),
            target.kind().name().to_string(),
        ));
    }
    let mut ops = Vec::new();
    if let Some(property) = key.as_property() {
        ops.extend(clear_track(scene, target, property));
    }
    if let Some((x, y)) = pair_axes(key) {
        for axis in [x, y] {
            if let Some(property) = axis.as_property() {
                ops.extend(clear_track(scene, target, property));
            }
            if target.expr(axis).is_some() {
                ops.push(set_expr(scene, element, axis, None));
            }
        }
    }
    if let Some((pair, is_x)) = pair_of(key)
        && let Some(bound) = target.expr(pair)
    {
        // The other axis keeps its component of the former pair expression.
        let (other, other_is_x) = {
            let (x, y) = pair_axes(pair).expect("a pair has axes");
            if is_x { (y, false) } else { (x, true) }
        };
        let member = if other_is_x { "x" } else { "y" };
        let text = format!("({}).{member}", bound.text());
        let fallback = match bound.fallback() {
            Value::Point(px, py) => Value::Number(
                Ratio::from_f64(if other_is_x { px.to_f64() } else { py.to_f64() })
                    .map_err(|_| invalid("the position is out of range"))?,
            ),
            _ => Value::Number(Ratio::ZERO),
        };
        let split = Expr::parse(&text, other)
            .map_err(|e| invalid(e.to_string()))?
            .with_fallback(fallback);
        ops.push(set_expr(scene, element, pair, None));
        ops.push(set_expr(scene, element, other, Some(split)));
    }
    ops.push(set_expr(scene, element, key, Some(expr)));
    Ok(ops)
}

/// What an unbind needs to know about the element now.
pub struct Current {
    /// The value the binding gives at the playhead.
    pub value: Value,
    /// The position of the origin, in the parent's coordinates, so one bound axis of an
    /// automatically placed element can leave the other where it is.
    pub position: (f64, f64),
    /// The element's box in its own coordinates, `(x, y, w, h)`, for turning a pivot point back
    /// into fractions.
    pub bounds: (f64, f64, f64, f64),
}

fn number_of(value: &Value) -> Result<f64, OpError> {
    value
        .as_number()
        .ok_or_else(|| invalid("a number was expected"))
}

fn coord(value: f64) -> Result<Coord, OpError> {
    Coord::from_f64(value).map_err(OpError::from)
}

/// The ops that remove a binding and store its current value in its place.
pub fn unbind_ops(
    scene: &Scene,
    element: &ElementId,
    key: PropKey,
    current: &Current,
) -> Result<Vec<Op>, OpError> {
    let target = scene
        .element(element)
        .ok_or_else(|| OpError::UnknownElement(element.to_string()))?;
    if target.expr(key).is_none() {
        return Err(invalid(format!("{} is not bound", key.name())));
    }
    let mut ops = vec![set_expr(scene, element, key, None)];
    let sid = scene.id().clone();
    let id = element.clone();
    match key {
        PropKey::Pos => {
            let Value::Point(x, y) = &current.value else {
                return Err(invalid("a point was expected"));
            };
            ops.push(Op::SetPlacement {
                scene: sid,
                id,
                placement: Placement::at(*x, *y),
            });
        }
        PropKey::X | PropKey::Y => {
            let n = number_of(&current.value)?;
            let (x, y) = if key == PropKey::X {
                (n, current.position.1)
            } else {
                (current.position.0, n)
            };
            let placement = match target.placement() {
                Placement::Absolute { x: px, y: py } => {
                    if key == PropKey::X {
                        Placement::at(coord(x)?, *py)
                    } else {
                        Placement::at(*px, coord(y)?)
                    }
                }
                Placement::Auto { .. } => Placement::at(coord(x)?, coord(y)?),
            };
            ops.push(Op::SetPlacement {
                scene: sid,
                id,
                placement,
            });
        }
        PropKey::End | PropKey::EndX | PropKey::EndY => {
            let ElementKind::Path(path) = target.kind() else {
                return Err(invalid("only a path has an end"));
            };
            let old = path
                .end()
                .copied()
                .unwrap_or(PathEnd::at(Coord::ZERO, Coord::ZERO));
            let end = match (&current.value, key) {
                (Value::Point(x, y), PropKey::End) => PathEnd::at(*x, *y),
                (value, PropKey::EndX) => PathEnd::at(coord(number_of(value)?)?, old.y),
                (value, _) => PathEnd::at(old.x, coord(number_of(value)?)?),
            };
            let mut changed = path.clone();
            changed.set_end(Some(end));
            ops.push(Op::SetElementKind {
                scene: sid,
                id,
                kind: ElementKind::Path(changed),
            });
        }
        PropKey::Pivot => {
            let Value::Point(px, py) = &current.value else {
                return Err(invalid("a point was expected"));
            };
            let (bx, by, bw, bh) = current.bounds;
            if bw <= 0.0 || bh <= 0.0 {
                return Err(invalid("the element has no size to turn about"));
            }
            let fraction = |v: f64| Ratio::from_f64(v).map_err(|_| OpError::InvalidGeometry);
            let pivot = (
                fraction((px.to_f64() - bx) / bw)?,
                fraction((py.to_f64() - by) / bh)?,
            );
            ops.push(Op::SetTransform {
                scene: sid,
                id,
                transform: target.transform().with_pivot(pivot),
            });
        }
        PropKey::W | PropKey::H => {
            let n = coord(number_of(&current.value)?.max(0.01))?;
            let is_w = key == PropKey::W;
            let kind = match target.kind() {
                ElementKind::Rect(r) => {
                    let mut r = r.clone();
                    if is_w {
                        r.w = n
                    } else {
                        r.h = n
                    }
                    ElementKind::Rect(r)
                }
                ElementKind::Ellipse(e) => {
                    let mut e = e.clone();
                    if is_w {
                        e.w = n
                    } else {
                        e.h = n
                    }
                    ElementKind::Ellipse(e)
                }
                ElementKind::Image(i) => {
                    let mut i = i.clone();
                    if is_w {
                        i.w = Some(n)
                    } else {
                        i.h = Some(n)
                    }
                    ElementKind::Image(i)
                }
                ElementKind::Group(g) => {
                    let mut g = g.clone();
                    if is_w {
                        g.w = Some(n)
                    } else {
                        g.h = Some(n)
                    }
                    ElementKind::Group(g)
                }
                other => {
                    return Err(OpError::PropertyNotOnKind(
                        key.name().to_string(),
                        other.name().to_string(),
                    ));
                }
            };
            ops.push(Op::SetElementKind {
                scene: sid,
                id,
                kind,
            });
        }
        PropKey::Gap | PropKey::Padding => {
            let ElementKind::Group(group) = target.kind() else {
                return Err(OpError::PropertyNotOnKind(
                    key.name().to_string(),
                    target.kind().name().to_string(),
                ));
            };
            let n = coord(number_of(&current.value)?.max(0.0))?;
            let mut g = group.clone();
            if key == PropKey::Gap {
                g.gap = n;
            } else {
                g.padding = n;
            }
            ops.push(Op::SetElementKind {
                scene: sid,
                id,
                kind: ElementKind::Group(g),
            });
        }
        other => {
            let property = other
                .as_property()
                .ok_or_else(|| invalid(format!("{} cannot be unbound", other.name())))?;
            ops.push(crate::timeline::static_op(
                scene,
                target,
                property,
                current.value.clone(),
            )?);
        }
    }
    Ok(ops)
}

/// The ops that keep fallbacks honest after a command (R-11): an expression that fails in
/// `after` but worked in `before` takes the value it had then, so what it shows does not jump
/// when something it read is deleted or renamed away. Only fallbacks change.
pub fn refresh_fallbacks<M: crate::eval::Measurer>(
    before: &crate::model::Document,
    after: &crate::model::Document,
    scene: &crate::ids::SceneId,
    at: (usize, f64),
    measurer: &M,
) -> Vec<Op> {
    use crate::eval::evaluate_binding_with;
    use crate::eval::{Diagnostic, NoCalls, evaluate_with};
    let (Some(old), Some(new)) = (before.scene(scene), after.scene(scene)) else {
        return Vec::new();
    };
    let resolved = evaluate_with(
        new,
        after.settings(),
        at.0,
        at.1,
        measurer,
        &NoCalls,
        &after.place_for(new),
    );
    let mut ops = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for diagnostic in &resolved.diagnostics {
        let Diagnostic::Expression {
            element: Some(id),
            property,
            problem,
        } = diagnostic
        else {
            continue;
        };
        if matches!(problem, super::Problem::Clamped | super::Problem::Cycle) {
            continue;
        }
        let Some(key) = PropKey::from_name(property) else {
            continue;
        };
        if !seen.insert((id.clone(), key)) {
            continue;
        }
        let (Some(element), Some(previous)) = (new.element(id), old.element(id)) else {
            continue;
        };
        let (Some(expr), Some(was)) = (element.expr(key), previous.expr(key)) else {
            continue;
        };
        // Only an expression that was fine before had a value worth keeping.
        let failed_before = evaluate_with(
            old,
            before.settings(),
            at.0,
            at.1,
            measurer,
            &NoCalls,
            &before.place_for(old),
        )
        .diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::Expression { element: Some(e), property: p, .. } if e == id && p == property));
        if failed_before {
            continue;
        }
        let Some(value) = evaluate_binding_with(
            old,
            before.settings(),
            at.0,
            at.1,
            measurer,
            &NoCalls,
            &before.place_for(old),
            id,
            key,
        ) else {
            continue;
        };
        if &value != expr.fallback() && was.text() == expr.text() {
            ops.push(set_expr(
                new,
                id,
                key,
                Some(expr.clone().with_fallback(value)),
            ));
        }
    }
    ops
}

// ---- dragging an offset (feature 017, R-12) ---------------------------------------

/// What dragging a bound property does to its expression.
#[derive(Debug, Clone, PartialEq)]
pub enum DragOffset {
    /// The expression with its trailing offset moved (or added to a plain reference).
    Rewritten(Expr),
    /// Nothing in the expression can take an offset, so the axis is driven and stays put.
    Driven,
}

fn literal(ast: &super::ast::Ast) -> Option<f64> {
    use super::ast::{Node, UnOp};
    match &ast.node {
        Node::Number(n) => Some(*n),
        Node::Unary(UnOp::Neg, inner) => match &inner.node {
            Node::Number(n) => Some(-n),
            _ => None,
        },
        _ => None,
    }
}

fn shown(value: f64) -> String {
    crate::number::decimal(value, 2)
}

/// An expression that is only a reference: a name with members, such as `box.right_center`.
fn is_reference(ast: &super::ast::Ast) -> bool {
    use super::ast::Node;
    match &ast.node {
        Node::Name(_) => true,
        Node::Member(inner, _, _) => is_reference(inner),
        _ => false,
    }
}

/// `expr` after dragging by `delta` (`dx`, `dy`): a number key takes `dx` (pass the axis'
/// distance there); a pair takes both. A trailing `+ n`, `- n` or `+ (dx, dy)` is rewritten in
/// place, a plain reference gets one, and anything else is driven.
pub fn drag_offset(expr: &Expr, key: PropKey, delta: (f64, f64)) -> DragOffset {
    use super::ast::{BinOp, Node};
    let pair = matches!(key, PropKey::Pos | PropKey::End | PropKey::Pivot);
    let text = expr.text();
    let ast = expr.ast();
    let rewrite = |new_text: String| match super::parse_ast(&new_text) {
        Ok(_) => {
            let fallback = match expr.fallback() {
                Value::Number(n) => Ratio::from_f64(n.to_f64() + delta.0)
                    .ok()
                    .map(Value::Number),
                Value::Point(x, y) => match (
                    Coord::from_f64(x.to_f64() + delta.0),
                    Coord::from_f64(y.to_f64() + delta.1),
                ) {
                    (Ok(x), Ok(y)) => Some(Value::Point(x, y)),
                    _ => None,
                },
                other => Some(other.clone()),
            };
            match (Expr::parse(&new_text, key).ok(), fallback) {
                (Some(e), Some(f)) => DragOffset::Rewritten(e.with_fallback(f)),
                _ => DragOffset::Driven,
            }
        }
        Err(_) => DragOffset::Driven,
    };
    if let Node::Binary(op @ (BinOp::Add | BinOp::Sub), lhs, rhs) = &ast.node {
        let sign = if *op == BinOp::Add { 1.0 } else { -1.0 };
        if !pair && let Some(n) = literal(rhs) {
            let value = sign * n + delta.0;
            let gap = &text[lhs.span.end..rhs.span.start];
            let (at, _) = gap
                .char_indices()
                .rev()
                .find(|(_, c)| *c == '+' || *c == '-')
                .unwrap_or((0, '+'));
            let (op_at, tail) = (lhs.span.end + at, rhs.span.end);
            let new_text = format!(
                "{}{} {}{}",
                &text[..op_at],
                if value >= 0.0 { "+" } else { "-" },
                shown(value.abs()),
                &text[tail..]
            );
            return rewrite(new_text);
        }
        if pair
            && *op == BinOp::Add
            && let Node::Point(a, b) = &rhs.node
            && let (Some(x), Some(y)) = (literal(a), literal(b))
        {
            let new_text = format!(
                "{}({}, {}){}",
                &text[..rhs.span.start],
                shown(x + delta.0),
                shown(y + delta.1),
                &text[rhs.span.end..]
            );
            return rewrite(new_text);
        }
    }
    if is_reference(ast) {
        let new_text = if pair {
            format!("{text} + ({}, {})", shown(delta.0), shown(delta.1))
        } else {
            format!(
                "{text} {} {}",
                if delta.0 >= 0.0 { "+" } else { "-" },
                shown(delta.0.abs())
            )
        };
        return rewrite(new_text);
    }
    DragOffset::Driven
}

#[cfg(test)]
mod drag_tests {
    use super::*;

    fn dragged(text: &str, key: PropKey, pair: bool, delta: (f64, f64)) -> String {
        let fallback = if pair {
            Value::Point(Coord::ZERO, Coord::ZERO)
        } else {
            Value::Number(Ratio::ZERO)
        };
        let expr = Expr::parse(text, key).unwrap().with_fallback(fallback);
        match drag_offset(&expr, key, delta) {
            DragOffset::Rewritten(e) => e.text().to_string(),
            DragOffset::Driven => "driven".to_string(),
        }
    }

    #[test]
    fn a_trailing_number_is_rewritten_and_the_rest_kept() {
        assert_eq!(
            dragged("title.y + 50", PropKey::Y, false, (30.0, 0.0)),
            "title.y + 80"
        );
        assert_eq!(
            dragged("title.y - 20", PropKey::Y, false, (30.0, 0.0)),
            "title.y + 10"
        );
        assert_eq!(
            dragged("title.y + 5", PropKey::Y, false, (-30.0, 0.0)),
            "title.y - 25"
        );
        assert_eq!(
            dragged("title.y + -5", PropKey::Y, false, (2.0, 0.0)),
            "title.y - 3"
        );
        assert_eq!(
            dragged("(a.y * 2) + 5", PropKey::Y, false, (1.0, 0.0)),
            "(a.y * 2) + 6"
        );
        assert_eq!(
            dragged("fill - 40", PropKey::W, false, (10.0, 0.0)),
            "fill - 30"
        );
    }

    #[test]
    fn a_pair_offset_moves_both_components() {
        assert_eq!(
            dragged("box.top_right + (8, -8)", PropKey::Pos, true, (10.0, 0.0)),
            "box.top_right + (18, -8)"
        );
    }

    #[test]
    fn a_plain_reference_gets_an_offset_and_a_formula_is_driven() {
        assert_eq!(
            dragged("box.right", PropKey::X, false, (12.0, 0.0)),
            "box.right + 12"
        );
        assert_eq!(
            dragged("box.center", PropKey::Pos, true, (3.0, -4.0)),
            "box.center + (3, -4)"
        );
        assert_eq!(
            dragged("cx + r * cos(a)", PropKey::X, false, (5.0, 0.0)),
            "driven"
        );
        assert_eq!(dragged("fill", PropKey::W, false, (5.0, 0.0)), "fill + 5");
    }
}

// ---- renaming (feature 017, FR-050, R-10) ---------------------------------------------

/// What is being renamed.
#[derive(Debug, Clone)]
pub enum RenameTarget {
    Element(ElementId),
    /// A variable of a group (`Some`) or of the slide (`None`).
    Variable(Option<ElementId>, String),
}

/// The byte spans in `text` of the names that reach `target`: a name or member that resolves,
/// from `scope`, to the element (or, for a variable, `vars.<name>` / a bare `<name>` read
/// from inside its owner).
fn name_spans(
    scene: &Scene,
    scope: Option<&ElementId>,
    ast: &super::ast::Ast,
    target: &RenameTarget,
    whole: bool,
    out: &mut Vec<super::ast::Span>,
) {
    use super::ast::Node;
    let mut chain: Vec<(&str, super::ast::Span)> = Vec::new();
    let mut base = ast;
    while let Node::Member(inner, name, span) = &base.node {
        chain.push((name, *span));
        base = inner;
    }
    chain.reverse();
    match &base.node {
        Node::Name(name) => {
            match target {
                RenameTarget::Element(id) => {
                    if let Some(mut at) = super::scope::resolve_first(scene, scope, name) {
                        if at.id() == id {
                            out.push(base.span);
                        }
                        for (member, span) in chain {
                            match at.children().iter().find(|c| c.name() == Some(member)) {
                                Some(next) => {
                                    at = next;
                                    if at.id() == id {
                                        // A name that goes away takes the path in front of it.
                                        out.push(if whole {
                                            super::ast::Span {
                                                start: base.span.start,
                                                end: span.end,
                                            }
                                        } else {
                                            span
                                        });
                                    }
                                }
                                None => break,
                            }
                        }
                    }
                }
                RenameTarget::Variable(owner, var) => {
                    // `<group>.vars.<name>` or `vars.<name>`, and a bare name inside the owner.
                    let owner_element = owner.as_ref().and_then(|o| scene.element(o));
                    let bare_reaches = name == var
                        && scope_reaches(scene, scope, owner.as_ref())
                        && chain.is_empty();
                    if bare_reaches {
                        out.push(base.span);
                    }
                    let mut at = super::scope::resolve_first(scene, scope, name);
                    let steps = chain.iter();
                    // Walk children, then expect `vars` then the name.
                    let mut here = if name == "vars" { None } else { at.take() };
                    let mut after_vars =
                        name == "vars" && scope_reaches(scene, scope, owner.as_ref());
                    for (member, span) in steps {
                        if after_vars {
                            if *member == var {
                                out.push(*span);
                            }
                            break;
                        }
                        if *member == "vars" {
                            if here
                                .map(|e| Some(e.id()) == owner_element.map(|o| o.id()))
                                .unwrap_or(false)
                            {
                                after_vars = true;
                                continue;
                            }
                            break;
                        }
                        here = here
                            .and_then(|e| e.children().iter().find(|c| c.name() == Some(*member)));
                    }
                }
            }
        }
        Node::Point(a, b) | Node::Binary(_, a, b) => {
            name_spans(scene, scope, a, target, whole, out);
            name_spans(scene, scope, b, target, whole, out);
        }
        Node::Unary(_, a) => name_spans(scene, scope, a, target, whole, out),
        Node::Call(callee, args) => {
            // A bare callee names a function, never an element (feature 021, R-04).
            if !matches!(callee.node, Node::Name(_)) {
                name_spans(scene, scope, callee, target, whole, out);
            }
            for arg in args {
                name_spans(scene, scope, arg, target, whole, out);
            }
        }
        _ => {}
    }
}

/// Whether a bare `vars` or variable name read from `scope` reaches the variables of `owner`.
fn scope_reaches(scene: &Scene, scope: Option<&ElementId>, owner: Option<&ElementId>) -> bool {
    let mut scope = scope.cloned();
    loop {
        if scope.as_ref() == owner {
            return true;
        }
        let Some(id) = scope else {
            return false;
        };
        scope = scene
            .locate(&id)
            .and_then(|(parent, _)| parent.map(|p| p.id().clone()));
    }
}

fn splice(text: &str, spans: &mut Vec<super::ast::Span>, new_name: &str) -> String {
    spans.sort_by_key(|s| std::cmp::Reverse(s.start));
    spans.dedup();
    let mut out = text.to_string();
    for span in spans.iter() {
        out.replace_range(span.start..span.end, new_name);
    }
    out
}

/// The ops that rename `target` and rewrite every expression, variable expression and text
/// substitution that names it, so nothing breaks (SC-006). Refuses when a rewritten reference
/// would no longer reach the target because a nearer name hides the new one.
pub fn rename_ops(
    scene: &Scene,
    target: &RenameTarget,
    new_name: &str,
) -> Result<Vec<Op>, OpError> {
    rewrite_ops(scene, target, Some(new_name))
}

/// The ops that take a name away from an element, so it is reached by its ID again, and rewrite
/// every expression that named it to `ids.<id>`.
pub fn clear_name_ops(scene: &Scene, id: &ElementId) -> Result<Vec<Op>, OpError> {
    rewrite_ops(scene, &RenameTarget::Element(id.clone()), None)
}

/// `new_name` is `None` only to clear an element's name.
fn rewrite_ops(
    scene: &Scene,
    target: &RenameTarget,
    new_name: Option<&str>,
) -> Result<Vec<Op>, OpError> {
    let replacement = match (new_name, target) {
        (Some(name), _) => name.to_string(),
        (None, RenameTarget::Element(id)) => format!("{}.{id}", crate::ids::IDS),
        (None, RenameTarget::Variable(..)) => {
            return Err(invalid("a variable always has a name".to_string()));
        }
    };
    let whole = new_name.is_none();
    let mut ops: Vec<Op> = Vec::new();
    let work = |scope: Option<&ElementId>, text: &str| -> Option<String> {
        let ast = super::parse_ast(text).ok()?;
        let mut spans = Vec::new();
        name_spans(scene, scope, &ast, target, whole, &mut spans);
        if spans.is_empty() {
            return None;
        }
        Some(splice(text, &mut spans, &replacement))
    };
    let scene_id = scene.id().clone();
    let visit_element = |element: &Element, parent: Option<&ElementId>, ops: &mut Vec<Op>| {
        for (key, expr) in element.exprs() {
            if let Some(text) = work(parent, expr.text())
                && let Ok(parsed) = Expr::parse(&text, *key)
            {
                ops.push(set_expr(
                    scene,
                    element.id(),
                    *key,
                    Some(parsed.with_fallback(expr.fallback().clone())),
                ));
            }
        }
        for (name, var) in element.vars() {
            if let crate::model::VarValue::Expr(expr) = &var.value
                && let Some(text) = work(Some(element.id()), expr.text())
                && let Ok(parsed) = Expr::parse_for_variable(&text, expr.fallback().clone())
            {
                ops.push(Op::SetVariable {
                    scene: scene_id.clone(),
                    owner: Some(element.id().clone()),
                    name: name.clone(),
                    var: Some(crate::model::Variable {
                        ty: var.ty,
                        value: crate::model::VarValue::Expr(parsed),
                    }),
                });
            }
        }
        // Text and code: `{expression}` substitutions.
        let source = match element.kind() {
            ElementKind::Text(t) => Some(t.markup().to_string()),
            ElementKind::Code(c) => Some(c.source().to_string()),
            _ => None,
        };
        if let Some(source) = source
            && source.contains('{')
        {
            let mut out = String::new();
            let mut rest = source.as_str();
            let mut any = false;
            while let Some(open) = rest.find('{') {
                out.push_str(&rest[..open]);
                let here = &rest[open..];
                let Some(close) = here.find('}') else {
                    break;
                };
                let inner = &here[1..close];
                let (expression, format) = match inner.rfind(':') {
                    Some(c)
                        if inner[c + 1..].chars().all(|ch| {
                            ch.is_ascii_digit() || ch == '.' || ch == 'f' || ch == 'd'
                        }) && !inner[c + 1..].is_empty() =>
                    {
                        (&inner[..c], Some(&inner[c..]))
                    }
                    _ => (inner, None),
                };
                match work(parent, expression) {
                    Some(new_text) => {
                        any = true;
                        out.push('{');
                        out.push_str(&new_text);
                        out.push_str(format.unwrap_or(""));
                        out.push('}');
                    }
                    None => out.push_str(&here[..=close]),
                }
                rest = &here[close + 1..];
            }
            out.push_str(rest);
            if any {
                let kind = match element.kind() {
                    ElementKind::Text(t) => Some(ElementKind::Text(t.with_markup(out))),
                    ElementKind::Code(c) => {
                        let mut c = c.clone();
                        c.source = out;
                        Some(ElementKind::Code(c))
                    }
                    _ => None,
                };
                if let Some(kind) = kind {
                    ops.push(Op::SetElementKind {
                        scene: scene_id.clone(),
                        id: element.id().clone(),
                        kind,
                    });
                }
            }
        }
    };
    fn walk(
        elements: &[Element],
        parent: Option<&ElementId>,
        visit: &mut dyn FnMut(&Element, Option<&ElementId>),
    ) {
        for element in elements {
            visit(element, parent);
            walk(element.children(), Some(element.id()), visit);
        }
    }
    {
        let ops_ref = &mut ops;
        walk(scene.elements(), None, &mut |e, p| {
            visit_element(e, p, ops_ref)
        });
    }
    // The slide's own variables.
    for (name, var) in scene.vars() {
        if let crate::model::VarValue::Expr(expr) = &var.value
            && let Some(text) = work(None, expr.text())
            && let Ok(parsed) = Expr::parse_for_variable(&text, expr.fallback().clone())
        {
            ops.push(Op::SetVariable {
                scene: scene_id.clone(),
                owner: None,
                name: name.clone(),
                var: Some(crate::model::Variable {
                    ty: var.ty,
                    value: crate::model::VarValue::Expr(parsed),
                }),
            });
        }
    }
    match target {
        RenameTarget::Element(id) => ops.insert(
            0,
            Op::RenameElement {
                scene: scene_id,
                id: id.clone(),
                name: new_name.map(str::to_string),
            },
        ),
        RenameTarget::Variable(owner, name) => {
            let existing = match owner {
                Some(o) => scene.element(o).and_then(|e| e.vars().get(name)),
                None => scene.vars().get(name),
            }
            .ok_or_else(|| invalid(format!("no variable called {name}")))?;
            ops.insert(
                0,
                Op::SetVariable {
                    scene: scene_id.clone(),
                    owner: owner.clone(),
                    name: name.clone(),
                    var: None,
                },
            );
            ops.insert(
                1,
                Op::SetVariable {
                    scene: scene_id,
                    owner: owner.clone(),
                    name: replacement.clone(),
                    var: Some(existing.clone()),
                },
            );
        }
    }
    Ok(ops)
}
