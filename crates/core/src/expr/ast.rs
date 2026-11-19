//! The parsed form of an expression. Every node keeps its byte span in the source text, so
//! renames and offset drags can rewrite exactly the text they mean.

use crate::color::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn text(self, source: &str) -> &str {
        &source[self.start..self.end]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

impl BinOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::And => "and",
            BinOp::Or => "or",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Number(f64),
    Str(String),
    Color(Color),
    Bool(bool),
    Name(String),
    /// `(x, y)`
    Point(Box<Ast>, Box<Ast>),
    Unary(UnOp, Box<Ast>),
    Binary(BinOp, Box<Ast>, Box<Ast>),
    /// `base.name`; the span is the name's own.
    Member(Box<Ast>, String, Span),
    Call(Box<Ast>, Vec<Ast>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ast {
    pub span: Span,
    pub node: Node,
}

impl Ast {
    /// Visits this node and every node below it, parents first.
    pub fn walk<'a>(&'a self, visit: &mut impl FnMut(&'a Ast)) {
        visit(self);
        match &self.node {
            Node::Point(a, b) | Node::Binary(_, a, b) => {
                a.walk(visit);
                b.walk(visit);
            }
            Node::Unary(_, a) | Node::Member(a, ..) => a.walk(visit),
            Node::Call(callee, args) => {
                callee.walk(visit);
                for arg in args {
                    arg.walk(visit);
                }
            }
            Node::Number(_) | Node::Str(_) | Node::Color(_) | Node::Bool(_) | Node::Name(_) => {}
        }
    }
}
