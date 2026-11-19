//! Splits expression text into tokens with byte spans.

use super::ParseError;
use super::ast::Span;
use crate::color::Color;

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Number(f64),
    Str(String),
    Color(Color),
    Name(String),
    /// An operator or punctuation: `+ - * / % == != < <= > >= ( ) , .`
    Sym(&'static str),
    End,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
}

fn error(position: usize, expected: impl Into<String>) -> ParseError {
    ParseError {
        position,
        expected: expected.into(),
    }
}

pub fn lex(source: &str) -> Result<Vec<Token>, ParseError> {
    let bytes = source.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        let start = i;
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let tok = if c.is_ascii_digit() {
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i + 1 < bytes.len() && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let value: f64 = source[start..i]
                .parse()
                .map_err(|_| error(start, "a number"))?;
            Tok::Number(value)
        } else if c.is_ascii_alphabetic() || c == b'_' {
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            Tok::Name(source[start..i].to_string())
        } else if c == b'"' {
            i += 1;
            let mut text = String::new();
            loop {
                let Some(ch) = source[i..].chars().next() else {
                    return Err(error(start, "a closing `\"` for this string"));
                };
                i += ch.len_utf8();
                match ch {
                    '"' => break,
                    '\\' => match source[i..].chars().next() {
                        Some(escaped @ ('"' | '\\')) => {
                            text.push(escaped);
                            i += 1;
                        }
                        _ => return Err(error(i - 1, "`\\\"` or `\\\\` after a backslash")),
                    },
                    other => text.push(other),
                }
            }
            Tok::Str(text)
        } else if c == b'#' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_hexdigit() {
                i += 1;
            }
            let digits = i - start - 1;
            if !matches!(digits, 3 | 4 | 6 | 8)
                || (i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_'))
            {
                return Err(error(start, "a color: # and 3, 4, 6 or 8 hex digits"));
            }
            let color = Color::parse(&source[start..i]).map_err(|_| error(start, "a color"))?;
            Tok::Color(color)
        } else {
            let two = source.get(i..i + 2);
            let sym: &'static str = match (c, two) {
                (_, Some("==")) => "==",
                (_, Some("!=")) => "!=",
                (_, Some("<=")) => "<=",
                (_, Some(">=")) => ">=",
                (b'<', _) => "<",
                (b'>', _) => ">",
                (b'+', _) => "+",
                (b'-', _) => "-",
                (b'*', _) => "*",
                (b'/', _) => "/",
                (b'%', _) => "%",
                (b'(', _) => "(",
                (b')', _) => ")",
                (b',', _) => ",",
                (b'.', _) => ".",
                _ => {
                    let ch = source[i..].chars().next().unwrap_or('?');
                    return Err(error(i, format!("a valid character, found `{ch}`")));
                }
            };
            i += sym.len();
            Tok::Sym(sym)
        };
        tokens.push(Token {
            tok,
            span: Span { start, end: i },
        });
    }
    tokens.push(Token {
        tok: Tok::End,
        span: Span {
            start: source.len(),
            end: source.len(),
        },
    });
    Ok(tokens)
}
