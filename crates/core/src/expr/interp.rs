//! Evaluates a parsed expression. Pure: names and members come from an `Env`, so the
//! interpreter knows nothing about scenes. Transcendental math goes through `libm`, so
//! results are bit-identical on every target (R-04).

use super::Problem;
use super::ast::{Ast, BinOp, Node, Span, UnOp};
use crate::color::Color;
use crate::model::Part;

#[derive(Debug, Clone, PartialEq)]
pub enum EvalValue {
    Number(f64),
    Color(Color),
    Bool(bool),
    Str(String),
    Point(f64, f64),
    /// A node in the resolver's element arena.
    Element(usize),
    /// A tag or a line range of a text or code element.
    Part(usize, Part),
    /// A group's content box (its box without padding).
    Content(usize),
    /// A group's variables, for `g.vars.name`.
    Vars(usize),
    /// A component's parameters, for `s.params.name`.
    Params(usize),
    /// A component's ports, for `s.ports.name`.
    Ports(usize),
    /// A component's reported outputs, read at a moment: `s.outputs.theta` (feature 035).
    Outputs(usize, When),
    /// `scene` or `deck`: where playback is, for `scene.progress` and the like (feature 022).
    Progress(Level),
    /// `ids`: every element of the scene by its ID, for `ids.rect4`.
    Ids,
}

/// The moment a component's outputs are read at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// The moment being evaluated.
    Now,
    /// The last frame of the segment before the evaluated one.
    Previous,
    /// The last frame of a segment, by its position from 0.
    End(usize),
}

/// What a `Progress` value counts over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// The steps of the scene.
    Scene,
    /// The steps of the whole presentation.
    Deck,
}

impl EvalValue {
    pub fn type_name(&self) -> &'static str {
        match self {
            EvalValue::Number(_) => "number",
            EvalValue::Color(_) => "color",
            EvalValue::Bool(_) => "bool",
            EvalValue::Str(_) => "string",
            EvalValue::Point(..) => "point",
            EvalValue::Element(_) => "element",
            EvalValue::Part(..) => "part",
            EvalValue::Content(_) => "content box",
            EvalValue::Vars(_) => "variables",
            EvalValue::Params(_) => "parameters",
            EvalValue::Ports(_) => "ports",
            EvalValue::Outputs(..) => "outputs",
            EvalValue::Progress(_) => "progress",
            EvalValue::Ids => "ids",
        }
    }
}

/// An evaluation failure and where in the text it happened.
#[derive(Debug, Clone, PartialEq)]
pub struct EvalError {
    pub problem: Problem,
    pub span: Span,
}

/// What the interpreter asks of its surroundings.
pub trait Env {
    /// A bare name: a variable, an element, a project constant.
    fn name(&mut self, name: &str) -> Result<EvalValue, Problem>;
    /// `base.member` (with no arguments) or `base.member(args)`. Points are handled by the
    /// interpreter, so `base` is an element, a part or whatever else the environment hands out.
    fn member(
        &mut self,
        base: &EvalValue,
        member: &str,
        args: &[EvalValue],
    ) -> Result<EvalValue, Problem>;
    /// A call to a name outside `FUNCTIONS`, with its evaluated arguments. `node` is the call
    /// node, for call sites (`call_ordinal` finds its place in the expression). The default
    /// has no functions.
    fn call(&mut self, name: &str, _args: &[EvalValue], _node: &Ast) -> Result<EvalValue, Problem> {
        Err(Problem::MissingFunction(name.to_string()))
    }
}

/// Whether `name` calls an external function rather than a built-in one.
pub fn is_external_call(callee: &Ast) -> Option<&str> {
    match &callee.node {
        Node::Name(name) if !super::parser::FUNCTIONS.contains(&name.as_str()) => Some(name),
        _ => None,
    }
}

/// The index of `call` among the external calls of `root`, in a pre-order walk. `None` if
/// `call` is not one of them.
pub fn call_ordinal(root: &Ast, call: &Ast) -> Option<u16> {
    let mut ordinal = 0u16;
    let mut found = None;
    root.walk(&mut |node| {
        if let Node::Call(callee, _) = &node.node
            && is_external_call(callee).is_some()
        {
            if std::ptr::eq(node, call) {
                found = Some(ordinal);
            }
            ordinal = ordinal.saturating_add(1);
        }
    });
    found
}

/// An environment with no names at all, for constant expressions.
pub struct NoEnv;

impl Env for NoEnv {
    fn name(&mut self, name: &str) -> Result<EvalValue, Problem> {
        Err(Problem::Unresolved(name.to_string()))
    }
    fn member(
        &mut self,
        _: &EvalValue,
        member: &str,
        _: &[EvalValue],
    ) -> Result<EvalValue, Problem> {
        Err(Problem::Unresolved(member.to_string()))
    }
}

fn type_error(message: impl Into<String>) -> Problem {
    Problem::Type(message.into())
}

fn finite(value: f64) -> Result<f64, Problem> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Problem::NonFinite)
    }
}

fn point(x: f64, y: f64) -> Result<EvalValue, Problem> {
    Ok(EvalValue::Point(finite(x)?, finite(y)?))
}

pub fn eval(ast: &Ast, env: &mut dyn Env) -> Result<EvalValue, EvalError> {
    let at = |problem: Problem| EvalError {
        problem,
        span: ast.span,
    };
    match &ast.node {
        Node::Number(n) => Ok(EvalValue::Number(*n)),
        Node::Str(s) => Ok(EvalValue::Str(s.clone())),
        Node::Color(c) => Ok(EvalValue::Color(*c)),
        Node::Bool(b) => Ok(EvalValue::Bool(*b)),
        Node::Name(name) => match name.as_str() {
            "pi" => Ok(EvalValue::Number(core::f64::consts::PI)),
            "tau" => Ok(EvalValue::Number(core::f64::consts::TAU)),
            _ => env.name(name).map_err(at),
        },
        Node::Point(x, y) => {
            let x = number(eval(x, env)?, x.span)?;
            let y = number(eval(y, env)?, y.span)?;
            point(x, y).map_err(at)
        }
        Node::Unary(UnOp::Neg, operand) => match eval(operand, env)? {
            EvalValue::Number(n) => Ok(EvalValue::Number(-n)),
            EvalValue::Point(x, y) => Ok(EvalValue::Point(-x, -y)),
            other => Err(at(type_error(format!(
                "cannot negate a {}",
                other.type_name()
            )))),
        },
        Node::Unary(UnOp::Not, operand) => match eval(operand, env)? {
            EvalValue::Bool(b) => Ok(EvalValue::Bool(!b)),
            other => Err(at(type_error(format!(
                "`not` needs a bool, found a {}",
                other.type_name()
            )))),
        },
        Node::Binary(BinOp::And, a, b) | Node::Binary(BinOp::Or, a, b) => {
            let is_and = matches!(ast.node, Node::Binary(BinOp::And, ..));
            let left = boolean(eval(a, env)?, a.span)?;
            if left != is_and {
                return Ok(EvalValue::Bool(left));
            }
            Ok(EvalValue::Bool(boolean(eval(b, env)?, b.span)?))
        }
        Node::Binary(op, a, b) => {
            let left = eval(a, env)?;
            let right = eval(b, env)?;
            binary(*op, left, right).map_err(at)
        }
        Node::Member(base, name, _) => {
            let base = eval(base, env)?;
            member(env, &base, name, &[]).map_err(at)
        }
        Node::Call(callee, args) => match &callee.node {
            Node::Name(name) if name == "if" => {
                if args.len() != 3 {
                    return Err(at(type_error("`if` takes 3 arguments")));
                }
                let chosen = if boolean(eval(&args[0], env)?, args[0].span)? {
                    &args[1]
                } else {
                    &args[2]
                };
                eval(chosen, env)
            }
            Node::Name(name) => {
                let values = eval_args(args, env)?;
                if name == "rel" {
                    return rel(env, &values).map_err(at);
                }
                if is_external_call(callee).is_some() {
                    return env.call(name, &values, ast).map_err(at);
                }
                call(name, &values).map_err(at)
            }
            Node::Member(base, name, _) => {
                let base = eval(base, env)?;
                let values = eval_args(args, env)?;
                member(env, &base, name, &values).map_err(at)
            }
            _ => Err(at(type_error("not a function"))),
        },
    }
}

fn eval_args(args: &[Ast], env: &mut dyn Env) -> Result<Vec<EvalValue>, EvalError> {
    args.iter().map(|arg| eval(arg, env)).collect()
}

fn number(value: EvalValue, span: Span) -> Result<f64, EvalError> {
    match value {
        EvalValue::Number(n) => Ok(n),
        other => Err(EvalError {
            problem: type_error(format!("expected a number, found a {}", other.type_name())),
            span,
        }),
    }
}

fn boolean(value: EvalValue, span: Span) -> Result<bool, EvalError> {
    match value {
        EvalValue::Bool(b) => Ok(b),
        other => Err(EvalError {
            problem: type_error(format!("expected a bool, found a {}", other.type_name())),
            span,
        }),
    }
}

fn member(
    env: &mut dyn Env,
    base: &EvalValue,
    name: &str,
    args: &[EvalValue],
) -> Result<EvalValue, Problem> {
    if let EvalValue::Point(x, y) = base {
        return match (name, args.len()) {
            ("x", 0) => Ok(EvalValue::Number(*x)),
            ("y", 0) => Ok(EvalValue::Number(*y)),
            _ => Err(type_error(format!("a point has no `{name}`"))),
        };
    }
    env.member(base, name, args)
}

fn binary(op: BinOp, left: EvalValue, right: EvalValue) -> Result<EvalValue, Problem> {
    use EvalValue::{Bool, Number, Point, Str};
    let result = match (op, &left, &right) {
        (BinOp::Add, Number(a), Number(b)) => Number(finite(a + b)?),
        (BinOp::Sub, Number(a), Number(b)) => Number(finite(a - b)?),
        (BinOp::Mul, Number(a), Number(b)) => Number(finite(a * b)?),
        (BinOp::Div, Number(a), Number(b)) => Number(finite(a / b)?),
        (BinOp::Rem, Number(a), Number(b)) => Number(finite(a % b)?),
        (BinOp::Add, Point(ax, ay), Point(bx, by)) => return point(ax + bx, ay + by),
        (BinOp::Sub, Point(ax, ay), Point(bx, by)) => return point(ax - bx, ay - by),
        (BinOp::Mul, Point(x, y), Number(n)) | (BinOp::Mul, Number(n), Point(x, y)) => {
            return point(x * n, y * n);
        }
        (BinOp::Div, Point(x, y), Number(n)) => return point(x / n, y / n),
        (BinOp::Add, Str(a), Str(b)) => Str(format!("{a}{b}")),
        (BinOp::Lt, Number(a), Number(b)) => Bool(a < b),
        (BinOp::Le, Number(a), Number(b)) => Bool(a <= b),
        (BinOp::Gt, Number(a), Number(b)) => Bool(a > b),
        (BinOp::Ge, Number(a), Number(b)) => Bool(a >= b),
        (BinOp::Eq | BinOp::Ne, a, b) if std::mem::discriminant(a) == std::mem::discriminant(b) => {
            let equal = a == b;
            Bool(equal == (op == BinOp::Eq))
        }
        _ => {
            return Err(type_error(format!(
                "cannot use `{}` on a {} and a {}",
                op.symbol(),
                left.type_name(),
                right.type_name()
            )));
        }
    };
    Ok(result)
}

fn rel(env: &mut dyn Env, args: &[EvalValue]) -> Result<EvalValue, Problem> {
    let [EvalValue::Number(f)] = args else {
        return Err(type_error("`rel` takes one number"));
    };
    match env.name("fill")? {
        EvalValue::Number(room) => Ok(EvalValue::Number(finite(f * room)?)),
        _ => Err(type_error("`fill` is not a number here")),
    }
}

/// A built-in function of the expression language on plain values, exactly as an expression
/// calls it: the console's `ff.sin`, `ff.mix`, … use this (feature 024, FR-016).
pub fn call_builtin(name: &str, args: &[EvalValue]) -> Result<EvalValue, Problem> {
    call(name, args)
}

fn call(name: &str, args: &[EvalValue]) -> Result<EvalValue, Problem> {
    use EvalValue::{Color as C, Number as N, Point as P, Str};
    let arity = |n: usize| {
        if args.len() == n {
            Ok(())
        } else {
            Err(type_error(format!(
                "`{name}` takes {n} argument{}",
                if n == 1 { "" } else { "s" }
            )))
        }
    };
    let wrong = || {
        let found: Vec<_> = args.iter().map(EvalValue::type_name).collect();
        type_error(format!("`{name}` cannot take ({})", found.join(", ")))
    };
    let unary = |f: fn(f64) -> f64| -> Result<EvalValue, Problem> {
        arity(1)?;
        match &args[0] {
            N(x) => Ok(N(finite(f(*x))?)),
            _ => Err(wrong()),
        }
    };
    match name {
        "sin" => unary(libm::sin),
        "cos" => unary(libm::cos),
        "tan" => unary(libm::tan),
        "asin" => unary(libm::asin),
        "acos" => unary(libm::acos),
        "atan" => unary(libm::atan),
        "sqrt" => unary(libm::sqrt),
        "abs" => unary(libm::fabs),
        "floor" => unary(libm::floor),
        "ceil" => unary(libm::ceil),
        "round" => unary(libm::round),
        "deg" => unary(|r| r * 180.0 / core::f64::consts::PI),
        "rad" => unary(|d| d * core::f64::consts::PI / 180.0),
        "atan2" | "pow" => {
            arity(2)?;
            match (&args[0], &args[1]) {
                (N(a), N(b)) => Ok(N(finite(if name == "atan2" {
                    libm::atan2(*a, *b)
                } else {
                    libm::pow(*a, *b)
                })?)),
                _ => Err(wrong()),
            }
        }
        "min" | "max" => {
            if args.len() < 2 {
                return Err(type_error(format!("`{name}` takes 2 or more numbers")));
            }
            let mut result: Option<f64> = None;
            for arg in args {
                let N(x) = arg else { return Err(wrong()) };
                result = Some(match result {
                    None => *x,
                    Some(r) if name == "min" => r.min(*x),
                    Some(r) => r.max(*x),
                });
            }
            Ok(N(result.unwrap_or(0.0)))
        }
        "clamp" => {
            arity(3)?;
            match (&args[0], &args[1], &args[2]) {
                (N(v), N(lo), N(hi)) => Ok(N(v.max(*lo).min(*hi))),
                _ => Err(wrong()),
            }
        }
        "lerp" => {
            arity(3)?;
            match (&args[0], &args[1], &args[2]) {
                (N(a), N(b), N(t)) => Ok(N(finite(a + (b - a) * t)?)),
                (P(ax, ay), P(bx, by), N(t)) => point(ax + (bx - ax) * t, ay + (by - ay) * t),
                _ => Err(wrong()),
            }
        }
        "mix" => {
            arity(3)?;
            match (&args[0], &args[1], &args[2]) {
                (C(a), C(b), N(t)) => Ok(C(a.mix(*b, t.clamp(0.0, 1.0)))),
                _ => Err(wrong()),
            }
        }
        "polar" => {
            arity(2)?;
            match (&args[0], &args[1]) {
                (N(r), N(angle)) => point(r * libm::cos(*angle), r * libm::sin(*angle)),
                _ => Err(wrong()),
            }
        }
        "rotate" => {
            arity(3)?;
            match (&args[0], &args[1], &args[2]) {
                (P(px, py), P(cx, cy), N(angle)) => {
                    let (s, c) = (libm::sin(*angle), libm::cos(*angle));
                    let (dx, dy) = (px - cx, py - cy);
                    point(cx + dx * c - dy * s, cy + dx * s + dy * c)
                }
                _ => Err(wrong()),
            }
        }
        "distance" => {
            arity(2)?;
            match (&args[0], &args[1]) {
                (P(ax, ay), P(bx, by)) => {
                    let (dx, dy) = (ax - bx, ay - by);
                    Ok(N(finite(libm::sqrt(dx * dx + dy * dy))?))
                }
                _ => Err(wrong()),
            }
        }
        "length" => {
            arity(1)?;
            match &args[0] {
                P(x, y) => Ok(N(finite(libm::sqrt(x * x + y * y))?)),
                _ => Err(wrong()),
            }
        }
        "normalize" => {
            arity(1)?;
            match &args[0] {
                P(x, y) => {
                    let length = libm::sqrt(x * x + y * y);
                    if length == 0.0 {
                        return Err(Problem::Domain("cannot normalize (0, 0)".to_string()));
                    }
                    point(x / length, y / length)
                }
                _ => Err(wrong()),
            }
        }
        "color" => {
            arity(1)?;
            match &args[0] {
                Str(text) => Color::parse(text)
                    .map(C)
                    .map_err(|_| Problem::Domain(format!("`{text}` is not a color"))),
                _ => Err(wrong()),
            }
        }
        "str" => {
            arity(1)?;
            Ok(Str(format(&args[0], None)?))
        }
        _ => Err(type_error(format!("`{name}` is not a function"))),
    }
}

fn trim_number(value: f64) -> String {
    crate::number::decimal(value, 4)
}

/// Formats a value for text substitution: `fmt` is the part after `:` in `{expr:fmt}`.
pub fn format(value: &EvalValue, fmt: Option<&str>) -> Result<String, Problem> {
    match (value, fmt) {
        (EvalValue::Number(n), None) => Ok(trim_number(*n)),
        (EvalValue::Number(n), Some("d")) => Ok(format!("{}", libm::round(*n) as i64)),
        (EvalValue::Number(n), Some(fmt)) => {
            if let Some(digits) = fmt.strip_prefix('.').and_then(|f| f.strip_suffix('f'))
                && let Ok(digits) = digits.parse::<usize>()
                && digits <= 20
            {
                let text = format!("{n:.digits$}");
                return Ok(
                    if text
                        .trim_start_matches('-')
                        .chars()
                        .all(|c| matches!(c, '0' | '.'))
                    {
                        text.trim_start_matches('-').to_string()
                    } else {
                        text
                    },
                );
            }
            if let Some(width) = fmt.strip_prefix('0')
                && let Ok(width) = width.parse::<usize>()
            {
                return Ok(format!("{:0width$}", libm::round(*n) as i64));
            }
            Err(Problem::Domain(format!("`{fmt}` is not a number format")))
        }
        (EvalValue::Str(s), None) => Ok(s.clone()),
        (EvalValue::Bool(b), None) => Ok(b.to_string()),
        (EvalValue::Color(c), None) => Ok(c.to_string()),
        (EvalValue::Point(x, y), None) => Ok(format!("({}, {})", trim_number(*x), trim_number(*y))),
        (other, Some(fmt)) => Err(Problem::Domain(format!(
            "`{fmt}` applies to numbers, not a {}",
            other.type_name()
        ))),
        (other, None) => Err(type_error(format!(
            "a {} has no text form",
            other.type_name()
        ))),
    }
}
