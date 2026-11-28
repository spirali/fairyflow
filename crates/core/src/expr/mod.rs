//! The expression language of feature 017: side-effect free, with numbers, points, colors,
//! bools and strings. Pure and WASM-safe: no I/O, and math through `libm`.
//!
//! An expression is stored as its text plus a fallback value. The parsed tree lives in memory
//! only and is rebuilt on load.

pub mod ast;
pub mod bit_cases;
pub mod edit;
pub mod interp;
mod lexer;
pub mod parser;
pub mod scope;
pub mod types;

use crate::color::{Color, ColorRef};
use crate::coord::Coord;
use crate::track::{PropKey, Value, ValueType};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use thiserror::Error;

pub use ast::{Ast, BinOp, Node, Span, UnOp};
pub use interp::{Env, EvalError, EvalValue, NoEnv, eval, format};
pub use types::{Ty, TypeEnv, TypeError, check};

/// Why an expression has no value at some moment.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Error)]
pub enum Problem {
    #[error("unknown name `{0}`")]
    Unresolved(String),
    #[error("{0}")]
    Type(String),
    #[error("the result is not a finite number")]
    NonFinite,
    #[error("the value was out of range and was clamped")]
    Clamped,
    #[error("the expression depends on itself")]
    Cycle,
    #[error("{0}")]
    Domain(String),
    /// A call to a name with no registered function (or no call host at all).
    #[error("missing function `{0}`")]
    MissingFunction(String),
    /// A registered function failed; the message is its error as given.
    #[error("{0}")]
    Function(String),
    /// A component's child that its stored output has at other moments, not at this one
    /// (feature 023, R-11). The element reading it is not drawn here; it is not an error.
    #[error("`{0}` is not there at this moment")]
    Absent(String),
}

/// A syntax error: the byte position and what was expected there.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("at byte {position}: expected {expected}")]
pub struct ParseError {
    pub position: usize,
    pub expected: String,
}

/// Parses text into a tree. Short forms (`fill`, `rel`) are allowed anywhere here; `Expr::parse`
/// restricts them to `w` and `h`.
pub fn parse_ast(text: &str) -> Result<Ast, ParseError> {
    parser::parse(text)
}

/// `parse_ast` for text evaluated again and again, such as the `{expression}` groups of a text,
/// which are parsed on every evaluation: each thread keeps the trees of the texts it parsed
/// last, and `None` for text that is not an expression.
pub fn parse_ast_cached(text: &str) -> Option<std::sync::Arc<Ast>> {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::Arc;
    /// Past this many texts the cache starts over, so it cannot grow without bound.
    const LIMIT: usize = 4096;
    thread_local! {
        static PARSED: RefCell<HashMap<String, Option<Arc<Ast>>>> = RefCell::new(HashMap::new());
    }
    PARSED.with(|parsed| {
        if let Some(found) = parsed.borrow().get(text) {
            return found.clone();
        }
        let ast = parse_ast(text).ok().map(Arc::new);
        let mut parsed = parsed.borrow_mut();
        if parsed.len() >= LIMIT {
            parsed.clear();
        }
        parsed.insert(text.to_string(), ast.clone());
        ast
    })
}

/// Evaluates an expression that uses no names, such as `sin(1.5) * 2`.
pub fn eval_const(text: &str) -> Result<EvalValue, String> {
    let ast = parse_ast(text).map_err(|e| e.to_string())?;
    eval(&ast, &mut NoEnv).map_err(|e| e.problem.to_string())
}

/// A bound expression: its text as written, and the value to use wherever it cannot be
/// evaluated.
#[derive(Debug, Clone)]
pub struct Expr {
    text: String,
    fallback: Value,
    ast: Arc<Ast>,
}

impl PartialEq for Expr {
    fn eq(&self, other: &Expr) -> bool {
        self.text == other.text && self.fallback == other.fallback
    }
}

impl Eq for Expr {}

impl Hash for Expr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.text.hash(state);
        // `Value` is not `Hash`; its serialized form identifies it.
        serde_json::to_string(&self.fallback)
            .unwrap_or_default()
            .hash(state);
    }
}

/// The fallback of an expression that has not been evaluated yet.
fn default_fallback(ty: ValueType) -> Value {
    match ty {
        ValueType::Number => Value::Number(crate::coord::Ratio::ZERO),
        ValueType::Color => Value::Color(ColorRef::Literal(Color::from_rgba8(0, 0, 0, 255))),
        ValueType::Point => Value::Point(Coord::ZERO, Coord::ZERO),
    }
}

/// Whether `ast` calls a function outside `FUNCTIONS`.
pub fn has_external_calls(ast: &Ast) -> bool {
    let mut found = false;
    ast.walk(&mut |node| {
        if let Node::Call(callee, _) = &node.node
            && interp::is_external_call(callee).is_some()
        {
            found = true;
        }
    });
    found
}

/// Where `ast` reads its room: `fill` by name, or a call to `rel`. Returns the position of the
/// first one.
fn first_room_reader(ast: &Ast) -> Option<usize> {
    let mut found = None;
    ast.walk(&mut |node| {
        let short = match &node.node {
            Node::Name(name) => name == "fill",
            Node::Call(callee, _) => matches!(&callee.node, Node::Name(n) if n == "rel"),
            _ => false,
        };
        if short && found.is_none() {
            found = Some(node.span.start);
        }
    });
    found
}

/// Whether `ast` reads the room its parent gives it (`fill` or `rel(…)`).
pub fn reads_room(ast: &Ast) -> bool {
    first_room_reader(ast).is_some()
}

fn refuse_short_forms(ast: &Ast) -> Result<(), ParseError> {
    match first_room_reader(ast) {
        Some(position) => Err(ParseError {
            position,
            expected: types::SHORT_FORM_MESSAGE.to_string(),
        }),
        None => Ok(()),
    }
}

impl Expr {
    /// Parses `text` for the property `key`. The fallback starts as zero, black or the origin.
    pub fn parse(text: &str, key: PropKey) -> Result<Expr, ParseError> {
        let ast = parse_ast(text)?;
        if !matches!(key, PropKey::W | PropKey::H) {
            refuse_short_forms(&ast)?;
        }
        Ok(Expr {
            text: text.to_string(),
            fallback: default_fallback(key.value_type()),
            ast: Arc::new(ast),
        })
    }

    /// Parses `text` as a variable's expression, with the given fallback.
    pub fn parse_for_variable(text: &str, fallback: Value) -> Result<Expr, ParseError> {
        let ast = parse_ast(text)?;
        refuse_short_forms(&ast)?;
        Ok(Expr {
            text: text.to_string(),
            fallback,
            ast: Arc::new(ast),
        })
    }

    pub fn with_fallback(mut self, fallback: Value) -> Expr {
        self.fallback = fallback;
        self
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn fallback(&self) -> &Value {
        &self.fallback
    }

    /// Whether this is the `fill` keyword on its own, which stretches a size to its room (feature
    /// 024, FR-017). Parentheses and spaces don't matter; `fill + 0` is an ordinary expression.
    pub fn is_fill(&self) -> bool {
        matches!(&self.ast.node, Node::Name(name) if name == "fill")
    }

    pub fn ast(&self) -> &Ast {
        &self.ast
    }

    /// Whether the expression reads its parent's room (`fill` or `rel(…)`; feature 022).
    pub fn reads_room(&self) -> bool {
        reads_room(&self.ast)
    }

    /// Whether the expression calls a function outside `FUNCTIONS` (feature 021).
    pub fn has_external_calls(&self) -> bool {
        has_external_calls(&self.ast)
    }
}

#[derive(Serialize, Deserialize)]
struct Wire {
    #[serde(rename = "=")]
    text: String,
    fallback: Value,
}

impl Serialize for Expr {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Wire {
            text: self.text.clone(),
            fallback: self.fallback.clone(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Expr {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Expr, D::Error> {
        let wire = Wire::deserialize(deserializer)?;
        let ast = parse_ast(&wire.text)
            .map_err(|e| D::Error::custom(format!("expression `{}` {e}", wire.text)))?;
        Ok(Expr {
            text: wire.text,
            fallback: wire.fallback,
            ast: Arc::new(ast),
        })
    }
}
