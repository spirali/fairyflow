//! Static type checking, against whatever the caller knows about names.

use super::Problem;
use super::ast::{Ast, BinOp, Node, Span, UnOp};
use super::parser::{FUNCTIONS, METHODS};
use crate::track::{PropKey, ValueType};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ty {
    Number,
    Color,
    Bool,
    Str,
    Point,
    Element,
    Part,
    /// `scene` or `deck`, which have progress members (feature 022).
    Progress,
    /// `ids`, whose members are the elements of the scene by ID.
    Ids,
    /// Not known yet; it is checked when the expression is evaluated.
    Any,
}

impl Ty {
    pub fn name(self) -> &'static str {
        match self {
            Ty::Number => "number",
            Ty::Color => "color",
            Ty::Bool => "bool",
            Ty::Str => "string",
            Ty::Point => "point",
            Ty::Element => "element",
            Ty::Part => "part",
            Ty::Progress => "progress",
            Ty::Ids => "ids",
            Ty::Any => "any",
        }
    }
}

impl From<ValueType> for Ty {
    fn from(ty: ValueType) -> Ty {
        match ty {
            ValueType::Number => Ty::Number,
            ValueType::Color => Ty::Color,
            ValueType::Point => Ty::Point,
        }
    }
}

/// What the checker may ask about names.
pub trait TypeEnv {
    /// The type of a bare name, or `None` if it does not resolve.
    fn name(&self, name: &str) -> Option<Ty>;
    /// The type of `base.member(args)`, or `None` if `base` has no such member.
    fn member(&self, base: Ty, member: &str, args: &[Ty]) -> Option<Ty>;
    /// Whether `name` is a registered external function. Built-in names win over these.
    fn function(&self, _name: &str) -> bool {
        false
    }
}

/// A type known for no name. Unknown names are reported as unresolved.
pub struct NoTypes;

impl TypeEnv for NoTypes {
    fn name(&self, _: &str) -> Option<Ty> {
        None
    }
    fn member(&self, _: Ty, _: &str, _: &[Ty]) -> Option<Ty> {
        None
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeError {
    pub problem: Problem,
    pub span: Span,
}

fn fail<T>(span: Span, problem: Problem) -> Result<T, TypeError> {
    Err(TypeError { problem, span })
}

fn mismatch<T>(span: Span, message: String) -> Result<T, TypeError> {
    fail(span, Problem::Type(message))
}

pub const SHORT_FORM_MESSAGE: &str = "fill and rel apply to w and h only";

/// Checks `ast` and returns its result type. `key` is the property it is bound to, if any:
/// `fill` and `rel` are accepted only for `W` and `H`.
pub fn check(ast: &Ast, env: &dyn TypeEnv, key: Option<PropKey>) -> Result<Ty, TypeError> {
    let short_forms = matches!(key, Some(PropKey::W | PropKey::H));
    Checker { env, short_forms }.check(ast)
}

struct Checker<'a> {
    env: &'a dyn TypeEnv,
    short_forms: bool,
}

fn unify(a: Ty, b: Ty) -> Option<Ty> {
    match (a, b) {
        (Ty::Any, other) | (other, Ty::Any) => Some(other),
        (a, b) if a == b => Some(a),
        _ => None,
    }
}

impl Checker<'_> {
    fn check(&self, ast: &Ast) -> Result<Ty, TypeError> {
        let span = ast.span;
        match &ast.node {
            Node::Number(_) => Ok(Ty::Number),
            Node::Str(_) => Ok(Ty::Str),
            Node::Color(_) => Ok(Ty::Color),
            Node::Bool(_) => Ok(Ty::Bool),
            Node::Name(name) => match name.as_str() {
                "pi" | "tau" => Ok(Ty::Number),
                "fill" if self.short_forms => Ok(Ty::Number),
                "fill" => mismatch(span, SHORT_FORM_MESSAGE.to_string()),
                _ => match self.env.name(name) {
                    Some(ty) => Ok(ty),
                    // A registered function typed without its parentheses yet.
                    None if self.env.function(name) => mismatch(
                        span,
                        format!("`{name}` is a Python function; call it as {name}(...)"),
                    ),
                    None => fail(span, Problem::Unresolved(name.clone())),
                },
            },
            Node::Point(x, y) => {
                self.expect(x, Ty::Number)?;
                self.expect(y, Ty::Number)?;
                Ok(Ty::Point)
            }
            Node::Unary(UnOp::Neg, operand) => match self.check(operand)? {
                ty @ (Ty::Number | Ty::Point | Ty::Any) => Ok(ty),
                other => mismatch(span, format!("cannot negate a {}", other.name())),
            },
            Node::Unary(UnOp::Not, operand) => {
                self.expect(operand, Ty::Bool)?;
                Ok(Ty::Bool)
            }
            Node::Binary(op, a, b) => {
                let (left, right) = (self.check(a)?, self.check(b)?);
                self.binary(*op, left, right, span)
            }
            Node::Member(base, name, name_span) => {
                let base = self.check(base)?;
                self.member(base, name, &[], *name_span)
            }
            Node::Call(callee, args) => self.call(callee, args, span),
        }
    }

    fn expect(&self, ast: &Ast, want: Ty) -> Result<(), TypeError> {
        let found = self.check(ast)?;
        if unify(found, want).is_some() {
            Ok(())
        } else {
            mismatch(
                ast.span,
                format!("expected a {}, found a {}", want.name(), found.name()),
            )
        }
    }

    fn member(&self, base: Ty, name: &str, args: &[Ty], span: Span) -> Result<Ty, TypeError> {
        match base {
            Ty::Any => Ok(Ty::Any),
            Ty::Point if matches!(name, "x" | "y") && args.is_empty() => Ok(Ty::Number),
            Ty::Element | Ty::Part | Ty::Ids => self
                .env
                .member(base, name, args)
                .map_or_else(|| fail(span, Problem::Unresolved(name.to_string())), Ok),
            Ty::Progress
                if args.is_empty()
                    && matches!(
                        name,
                        "step" | "steps" | "progress" | "scene" | "scenes" | "zoom"
                    ) =>
            {
                Ok(Ty::Number)
            }
            // The slide camera's focus (feature 036).
            Ty::Progress if args.is_empty() && name == "focus" => Ok(Ty::Point),
            Ty::Progress => mismatch(span, format!("a progress has no member `{name}`")),
            other => mismatch(span, format!("a {} has no `{name}`", other.name())),
        }
    }

    fn binary(&self, op: BinOp, a: Ty, b: Ty, span: Span) -> Result<Ty, TypeError> {
        let any = a == Ty::Any || b == Ty::Any;
        let result = match op {
            BinOp::And | BinOp::Or => {
                if unify(a, Ty::Bool).is_some() && unify(b, Ty::Bool).is_some() {
                    Some(Ty::Bool)
                } else {
                    None
                }
            }
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => (unify(a, Ty::Number).is_some()
                && unify(b, Ty::Number).is_some())
            .then_some(Ty::Bool),
            BinOp::Eq | BinOp::Ne => unify(a, b).map(|_| Ty::Bool),
            BinOp::Add | BinOp::Sub if any => Some(Ty::Any),
            BinOp::Mul | BinOp::Div | BinOp::Rem if any => Some(Ty::Any),
            BinOp::Add => match (a, b) {
                (Ty::Number, Ty::Number) => Some(Ty::Number),
                (Ty::Point, Ty::Point) => Some(Ty::Point),
                (Ty::Str, Ty::Str) => Some(Ty::Str),
                _ => None,
            },
            BinOp::Sub => match (a, b) {
                (Ty::Number, Ty::Number) => Some(Ty::Number),
                (Ty::Point, Ty::Point) => Some(Ty::Point),
                _ => None,
            },
            BinOp::Mul => match (a, b) {
                (Ty::Number, Ty::Number) => Some(Ty::Number),
                (Ty::Point, Ty::Number) | (Ty::Number, Ty::Point) => Some(Ty::Point),
                _ => None,
            },
            BinOp::Div => match (a, b) {
                (Ty::Number, Ty::Number) => Some(Ty::Number),
                (Ty::Point, Ty::Number) => Some(Ty::Point),
                _ => None,
            },
            BinOp::Rem => (a == Ty::Number && b == Ty::Number).then_some(Ty::Number),
        };
        result.map_or_else(
            || {
                mismatch(
                    span,
                    format!(
                        "cannot use `{}` on a {} and a {}",
                        op.symbol(),
                        a.name(),
                        b.name()
                    ),
                )
            },
            Ok,
        )
    }

    fn call(&self, callee: &Ast, args: &[Ast], span: Span) -> Result<Ty, TypeError> {
        match &callee.node {
            Node::Name(name) if FUNCTIONS.contains(&name.as_str()) => {
                self.function(name, args, span)
            }
            Node::Member(base, name, name_span) if METHODS.contains(&name.as_str()) => {
                let base = self.check(base)?;
                let arg_types = args
                    .iter()
                    .map(|a| self.check(a))
                    .collect::<Result<Vec<_>, _>>()?;
                self.member(base, name, &arg_types, *name_span)
            }
            Node::Name(name) => {
                for arg in args {
                    self.check(arg)?;
                }
                if self.env.function(name) {
                    Ok(Ty::Any)
                } else {
                    mismatch(callee.span, format!("unknown function `{name}`"))
                }
            }
            _ => mismatch(callee.span, "not a function".to_string()),
        }
    }

    fn function(&self, name: &str, args: &[Ast], span: Span) -> Result<Ty, TypeError> {
        if name == "rel" {
            if !self.short_forms {
                return mismatch(span, SHORT_FORM_MESSAGE.to_string());
            }
            return self.numbers(name, args, 1, span).map(|_| Ty::Number);
        }
        if name == "if" {
            if args.len() != 3 {
                return mismatch(span, "`if` takes 3 arguments".to_string());
            }
            self.expect(&args[0], Ty::Bool)?;
            let (a, b) = (self.check(&args[1])?, self.check(&args[2])?);
            return unify(a, b).map_or_else(
                || {
                    mismatch(
                        span,
                        format!("`if` branches differ: {} and {}", a.name(), b.name()),
                    )
                },
                Ok,
            );
        }
        let types = args
            .iter()
            .map(|a| self.check(a))
            .collect::<Result<Vec<_>, _>>()?;
        let ok = |want: &[Ty]| {
            types.len() == want.len()
                && types.iter().zip(want).all(|(t, w)| unify(*t, *w).is_some())
        };
        let result = match name {
            "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "sqrt" | "abs" | "floor"
            | "ceil" | "round" | "deg" | "rad" => ok(&[Ty::Number]).then_some(Ty::Number),
            "atan2" | "pow" => ok(&[Ty::Number, Ty::Number]).then_some(Ty::Number),
            "min" | "max" => (types.len() >= 2
                && types.iter().all(|t| unify(*t, Ty::Number).is_some()))
            .then_some(Ty::Number),
            "clamp" => ok(&[Ty::Number; 3]).then_some(Ty::Number),
            "lerp" => {
                if ok(&[Ty::Number; 3]) {
                    Some(Ty::Number)
                } else if ok(&[Ty::Point, Ty::Point, Ty::Number]) {
                    Some(Ty::Point)
                } else {
                    None
                }
            }
            "mix" => ok(&[Ty::Color, Ty::Color, Ty::Number]).then_some(Ty::Color),
            "polar" => ok(&[Ty::Number, Ty::Number]).then_some(Ty::Point),
            "rotate" => ok(&[Ty::Point, Ty::Point, Ty::Number]).then_some(Ty::Point),
            "distance" => ok(&[Ty::Point, Ty::Point]).then_some(Ty::Number),
            "length" => ok(&[Ty::Point]).then_some(Ty::Number),
            "normalize" => ok(&[Ty::Point]).then_some(Ty::Point),
            "color" => ok(&[Ty::Str]).then_some(Ty::Color),
            "str" => (types.len() == 1).then_some(Ty::Str),
            _ => None,
        };
        result.map_or_else(
            || {
                let found: Vec<_> = types.iter().map(|t| t.name()).collect();
                mismatch(span, format!("`{name}` cannot take ({})", found.join(", ")))
            },
            Ok,
        )
    }

    fn numbers(&self, name: &str, args: &[Ast], count: usize, span: Span) -> Result<(), TypeError> {
        if args.len() != count {
            return mismatch(span, format!("`{name}` takes {count} argument"));
        }
        args.iter().try_for_each(|a| self.expect(a, Ty::Number))
    }
}
