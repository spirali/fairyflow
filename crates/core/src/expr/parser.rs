//! A precedence-climbing parser for the grammar in `contracts/expression-language.md`.

use super::ParseError;
use super::ast::{Ast, BinOp, Node, Span, UnOp};
use super::lexer::{Tok, Token, lex};

pub const MAX_CHARS: usize = 10_000;
pub const MAX_DEPTH: usize = 64;

/// Functions callable by bare name.
pub const FUNCTIONS: &[&str] = &[
    "sin",
    "cos",
    "tan",
    "asin",
    "acos",
    "atan",
    "sqrt",
    "abs",
    "floor",
    "ceil",
    "round",
    "atan2",
    "pow",
    "min",
    "max",
    "clamp",
    "lerp",
    "mix",
    "deg",
    "rad",
    "polar",
    "rotate",
    "distance",
    "length",
    "normalize",
    "color",
    "str",
    "if",
    "rel",
];

/// Methods callable after a dot.
pub const METHODS: &[&str] = &["tag", "lines", "at", "tangent", "edge_toward", "point"];

const KEYWORDS: &[&str] = &["and", "or", "not", "true", "false"];

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
}

fn error(position: usize, expected: impl Into<String>) -> ParseError {
    ParseError {
        position,
        expected: expected.into(),
    }
}

pub fn parse(source: &str) -> Result<Ast, ParseError> {
    if source.chars().count() > MAX_CHARS {
        return Err(error(
            0,
            format!("an expression of at most {MAX_CHARS} characters"),
        ));
    }
    let mut parser = Parser {
        tokens: lex(source)?,
        pos: 0,
        depth: 0,
    };
    let ast = parser.or()?;
    match &parser.peek().tok {
        Tok::End => Ok(ast),
        _ => Err(error(
            parser.peek().span.start,
            "an operator or the end of the expression",
        )),
    }
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn bump(&mut self) -> Token {
        let token = self.tokens[self.pos].clone();
        if !matches!(token.tok, Tok::End) {
            self.pos += 1;
        }
        token
    }

    fn at_sym(&self, sym: &str) -> bool {
        matches!(&self.peek().tok, Tok::Sym(s) if *s == sym)
    }

    fn at_word(&self, word: &str) -> bool {
        matches!(&self.peek().tok, Tok::Name(n) if n == word)
    }

    fn expect_sym(&mut self, sym: &str) -> Result<Token, ParseError> {
        if self.at_sym(sym) {
            Ok(self.bump())
        } else {
            Err(error(self.peek().span.start, format!("`{sym}`")))
        }
    }

    fn enter(&mut self) -> Result<(), ParseError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(error(
                self.peek().span.start,
                format!("expressions nested at most {MAX_DEPTH} deep"),
            ));
        }
        Ok(())
    }

    fn node(start: usize, end: usize, node: Node) -> Ast {
        Ast {
            span: Span { start, end },
            node,
        }
    }

    fn binary(op: BinOp, left: Ast, right: Ast) -> Ast {
        Parser::node(
            left.span.start,
            right.span.end,
            Node::Binary(op, Box::new(left), Box::new(right)),
        )
    }

    fn or(&mut self) -> Result<Ast, ParseError> {
        let mut left = self.and()?;
        while self.at_word("or") {
            self.bump();
            let right = self.and()?;
            left = Parser::binary(BinOp::Or, left, right);
        }
        Ok(left)
    }

    fn and(&mut self) -> Result<Ast, ParseError> {
        let mut left = self.not()?;
        while self.at_word("and") {
            self.bump();
            let right = self.not()?;
            left = Parser::binary(BinOp::And, left, right);
        }
        Ok(left)
    }

    fn not(&mut self) -> Result<Ast, ParseError> {
        if self.at_word("not") {
            let start = self.bump().span.start;
            self.enter()?;
            let operand = self.not()?;
            self.depth -= 1;
            return Ok(Parser::node(
                start,
                operand.span.end,
                Node::Unary(UnOp::Not, Box::new(operand)),
            ));
        }
        self.cmp()
    }

    fn cmp_op(&self) -> Option<BinOp> {
        let Tok::Sym(sym) = &self.peek().tok else {
            return None;
        };
        Some(match *sym {
            "==" => BinOp::Eq,
            "!=" => BinOp::Ne,
            "<" => BinOp::Lt,
            "<=" => BinOp::Le,
            ">" => BinOp::Gt,
            ">=" => BinOp::Ge,
            _ => return None,
        })
    }

    fn cmp(&mut self) -> Result<Ast, ParseError> {
        let left = self.sum()?;
        let Some(op) = self.cmp_op() else {
            return Ok(left);
        };
        self.bump();
        let right = self.sum()?;
        if self.cmp_op().is_some() {
            return Err(error(
                self.peek().span.start,
                "no chained comparison; use `and` between two comparisons",
            ));
        }
        Ok(Parser::binary(op, left, right))
    }

    fn sum(&mut self) -> Result<Ast, ParseError> {
        let mut left = self.prod()?;
        loop {
            let op = if self.at_sym("+") {
                BinOp::Add
            } else if self.at_sym("-") {
                BinOp::Sub
            } else {
                return Ok(left);
            };
            self.bump();
            let right = self.prod()?;
            left = Parser::binary(op, left, right);
        }
    }

    fn prod(&mut self) -> Result<Ast, ParseError> {
        let mut left = self.unary()?;
        loop {
            let op = if self.at_sym("*") {
                BinOp::Mul
            } else if self.at_sym("/") {
                BinOp::Div
            } else if self.at_sym("%") {
                BinOp::Rem
            } else {
                return Ok(left);
            };
            self.bump();
            let right = self.unary()?;
            left = Parser::binary(op, left, right);
        }
    }

    fn unary(&mut self) -> Result<Ast, ParseError> {
        if self.at_sym("-") {
            let start = self.bump().span.start;
            self.enter()?;
            let operand = self.unary()?;
            self.depth -= 1;
            return Ok(Parser::node(
                start,
                operand.span.end,
                Node::Unary(UnOp::Neg, Box::new(operand)),
            ));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Result<Ast, ParseError> {
        let mut base = self.primary()?;
        loop {
            if self.at_sym(".") {
                self.bump();
                let token = self.bump();
                let Tok::Name(name) = token.tok else {
                    return Err(error(token.span.start, "a name after `.`"));
                };
                base = Parser::node(
                    base.span.start,
                    token.span.end,
                    Node::Member(Box::new(base), name, token.span),
                );
            } else if self.at_sym("(") {
                let open = self.bump();
                match &base.node {
                    Node::Name(name) if FUNCTIONS.contains(&name.as_str()) => {}
                    Node::Member(_, name, _) if METHODS.contains(&name.as_str()) => {}
                    Node::Name(name) => {
                        return Err(error(
                            base.span.start,
                            format!("`{name}` is not a function"),
                        ));
                    }
                    Node::Member(_, name, _) => {
                        return Err(error(base.span.start, format!("`{name}` is not a method")));
                    }
                    _ => return Err(error(open.span.start, "a function name before `(`")),
                }
                let mut args = Vec::new();
                self.enter()?;
                if !self.at_sym(")") {
                    loop {
                        args.push(self.or()?);
                        if self.at_sym(",") {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                }
                self.depth -= 1;
                let close = self.expect_sym(")")?;
                base = Parser::node(
                    base.span.start,
                    close.span.end,
                    Node::Call(Box::new(base), args),
                );
            } else {
                return Ok(base);
            }
        }
    }

    fn primary(&mut self) -> Result<Ast, ParseError> {
        let token = self.bump();
        let span = token.span;
        let node = match token.tok {
            Tok::Number(n) => Node::Number(n),
            Tok::Str(s) => Node::Str(s),
            Tok::Color(c) => Node::Color(c),
            Tok::Name(name) => match name.as_str() {
                "true" => Node::Bool(true),
                "false" => Node::Bool(false),
                _ if KEYWORDS.contains(&name.as_str()) => {
                    return Err(error(span.start, format!("a value, found `{name}`")));
                }
                _ => Node::Name(name),
            },
            Tok::Sym("(") => {
                self.enter()?;
                let first = self.or()?;
                let result = if self.at_sym(",") {
                    self.bump();
                    let second = self.or()?;
                    let close = self.expect_sym(")")?;
                    Parser::node(
                        span.start,
                        close.span.end,
                        Node::Point(Box::new(first), Box::new(second)),
                    )
                } else {
                    let close = self.expect_sym(")")?;
                    // Parentheses keep their own span, so a rewrite can see them.
                    Ast {
                        span: Span {
                            start: span.start,
                            end: close.span.end,
                        },
                        node: first.node,
                    }
                };
                self.depth -= 1;
                return Ok(result);
            }
            _ => return Err(error(span.start, "a value")),
        };
        Ok(Ast { span, node })
    }
}
