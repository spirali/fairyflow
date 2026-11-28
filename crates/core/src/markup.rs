//! The small markup language of text and code elements. One parser, so the
//! document can validate without shaping and the editor gets exact positions.

use crate::color::ColorRef;
use crate::coord::Coord;
use std::collections::HashSet;
use std::ops::Range;
use thiserror::Error;

/// Styling a run overrides. `None` inherits.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct RunStyle {
    pub color: Option<ColorRef>,
    pub font: Option<String>,
    pub size: Option<Coord>,
    pub weight: Option<u16>,
    pub italic: Option<bool>,
}

/// A byte range of the cleaned text with one style.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StyledRun {
    pub range: Range<usize>,
    pub style: RunStyle,
}

/// A named byte range of the cleaned text.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Tag {
    pub name: String,
    pub range: Range<usize>,
}

/// Markup with the syntax removed. `runs` cover `text` exactly and in order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Parsed {
    pub text: String,
    pub runs: Vec<StyledRun>,
    pub tags: Vec<Tag>,
}

/// A problem at a byte range of the source.
#[derive(Debug, Clone, Error, PartialEq, Eq)]
#[error("{message}")]
pub struct MarkupError {
    pub from: usize,
    pub to: usize,
    pub message: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Closer {
    End,
    Style,
    Tag,
}

struct Parser<'a> {
    source: &'a str,
    pos: usize,
    out: Parsed,
    names: HashSet<String>,
    /// Code with styles (feature 022): only `<text` means anything; every other `<` and `\\`
    /// is a character, so generics and comparisons survive.
    lenient: bool,
}

const STYLE_OPEN: &str = "<text";
const STYLE_CLOSE: &str = "</text>";

pub(crate) fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

impl<'a> Parser<'a> {
    fn new(source: &'a str) -> Parser<'a> {
        Parser {
            source,
            pos: 0,
            out: Parsed::default(),
            names: HashSet::new(),
            lenient: false,
        }
    }

    fn rest(&self) -> &'a str {
        &self.source[self.pos..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn error<T>(&self, range: Range<usize>, message: impl Into<String>) -> Result<T, MarkupError> {
        Err(MarkupError {
            from: range.start,
            to: range.end,
            message: message.into(),
        })
    }

    fn push(&mut self, text: &str, style: &RunStyle) {
        let start = self.out.text.len();
        self.out.text.push_str(text);
        let end = self.out.text.len();
        match self.out.runs.last_mut() {
            Some(last) if last.style == *style && last.range.end == start => last.range.end = end,
            _ => self.out.runs.push(StyledRun {
                range: start..end,
                style: style.clone(),
            }),
        }
    }

    fn advance_char(&mut self) -> char {
        let c = self.peek().expect("called with input left");
        self.pos += c.len_utf8();
        c
    }

    /// Reads `«name:`, leaving the cursor after the colon.
    fn tag_header(&mut self) -> Result<(String, usize), MarkupError> {
        let open = self.pos;
        self.advance_char();
        let name_start = self.pos;
        let Some(length) = self.rest().find([':', '»', '\n']) else {
            return self.error(open..self.source.len(), "this tag is never closed");
        };
        let name_end = name_start + length;
        if !self.source[name_end..].starts_with(':') {
            return self.error(open..name_end, "a tag is written «name:text»");
        }
        let name = &self.source[name_start..name_end];
        if !is_identifier(name) {
            return self.error(
                name_start..name_end,
                format!("\"{name}\" is not a valid tag name"),
            );
        }
        if !self.names.insert(name.to_string()) {
            return self.error(
                name_start..name_end,
                format!("the tag \"{name}\" is used twice"),
            );
        }
        self.pos = name_end + 1;
        Ok((name.to_string(), open))
    }

    fn finish_tag(&mut self, name: String, open: usize, start: usize) -> Result<(), MarkupError> {
        let end = self.out.text.len();
        if start == end {
            return self.error(open..self.pos, "a tag needs some text");
        }
        self.out.tags.push(Tag {
            name,
            range: start..end,
        });
        Ok(())
    }

    fn style_attribute(&mut self, style: &mut RunStyle) -> Result<(), MarkupError> {
        let name_start = self.pos;
        let Some(length) = self.rest().find('=') else {
            return self.error(name_start..self.source.len(), "expected name='value'");
        };
        let name = &self.source[name_start..name_start + length];
        let name_range = name_start..name_start + length;
        self.pos = name_range.end + 1;
        let Some(quote @ ('\'' | '"')) = self.peek() else {
            return self.error(name_range, "the value must be in quotes");
        };
        self.pos += 1;
        let value_start = self.pos;
        let Some(length) = self.rest().find(quote) else {
            return self.error(
                value_start - 1..self.source.len(),
                "the value is never closed",
            );
        };
        let value = &self.source[value_start..value_start + length];
        let value_range = value_start..value_start + length;
        self.pos = value_range.end + 1;
        match name {
            "color" => match ColorRef::parse(value) {
                Ok(color) => style.color = Some(color),
                Err(_) => return self.error(value_range, format!("unknown color \"{value}\"")),
            },
            "font" if !value.is_empty() => style.font = Some(value.to_string()),
            "font" => return self.error(value_range, "the font name is empty"),
            "size" => match value.parse::<f64>().ok().map(Coord::from_f64) {
                Some(Ok(size)) if size > Coord::ZERO => style.size = Some(size),
                _ => return self.error(value_range, format!("\"{value}\" is not a valid size")),
            },
            "weight" => {
                let weight = match value {
                    "normal" => Some(400),
                    "bold" => Some(700),
                    number => number
                        .parse::<u16>()
                        .ok()
                        .filter(|w| (1..=1000).contains(w)),
                };
                match weight {
                    Some(weight) => style.weight = Some(weight),
                    None => {
                        return self
                            .error(value_range, format!("\"{value}\" is not a valid weight"));
                    }
                }
            }
            "italic" => match value {
                "true" => style.italic = Some(true),
                "false" => style.italic = Some(false),
                _ => return self.error(value_range, "italic is 'true' or 'false'"),
            },
            _ => return self.error(name_range, format!("unknown attribute \"{name}\"")),
        }
        Ok(())
    }

    /// Reads `<text …>`, leaving the cursor after the `>`.
    fn style_header(&mut self, inherited: &RunStyle) -> Result<RunStyle, MarkupError> {
        let open = self.pos;
        self.pos += STYLE_OPEN.len();
        let mut style = inherited.clone();
        loop {
            match self.peek() {
                Some('>') => {
                    self.pos += 1;
                    return Ok(style);
                }
                Some(' ') => {
                    self.pos += 1;
                    if self.peek() != Some(' ') && self.peek() != Some('>') {
                        self.style_attribute(&mut style)?;
                    }
                }
                _ => return self.error(open..self.pos, "this <text> is never closed"),
            }
        }
    }

    fn text(
        &mut self,
        style: &RunStyle,
        closer: Closer,
        opened_at: usize,
        in_tag: bool,
    ) -> Result<(), MarkupError> {
        loop {
            let at = self.pos;
            let Some(c) = self.peek() else {
                return match closer {
                    Closer::End => Ok(()),
                    Closer::Style => self.error(opened_at..at, "this <text> is never closed"),
                    Closer::Tag => self.error(opened_at..at, "this tag is never closed"),
                };
            };
            match c {
                '\\' if self.lenient => {
                    self.pos += 1;
                    let rest = self.rest();
                    if let Some(e @ ('«' | '»')) = self.peek() {
                        self.pos += e.len_utf8();
                        self.push(e.encode_utf8(&mut [0; 4]), style);
                    } else if rest.starts_with(STYLE_OPEN) || rest.starts_with("</text") {
                        // `\<text` is the characters, so the next pass reads `text…` as text.
                        self.pos += 1;
                        self.push("<", style);
                    } else {
                        self.push("\\", style);
                    }
                }
                '\\' => {
                    self.pos += 1;
                    match self.peek() {
                        Some(e @ ('<' | '«' | '»' | '\\')) => {
                            self.pos += e.len_utf8();
                            self.push(e.encode_utf8(&mut [0; 4]), style);
                        }
                        _ => self.push("\\", style),
                    }
                }
                '«' => {
                    if in_tag {
                        return self.error(at..at + c.len_utf8(), "tags cannot be nested");
                    }
                    let (name, open) = self.tag_header()?;
                    let start = self.out.text.len();
                    self.text(style, Closer::Tag, open, true)?;
                    self.finish_tag(name, open, start)?;
                }
                '»' => {
                    if closer == Closer::Tag {
                        self.pos += c.len_utf8();
                        return Ok(());
                    }
                    let message = if closer == Closer::Style && in_tag {
                        "this tag closes before its <text>"
                    } else {
                        "there is no tag to close here; write \\» for the character"
                    };
                    return self.error(at..at + c.len_utf8(), message);
                }
                '<' if self.rest().starts_with(STYLE_CLOSE) => {
                    if closer == Closer::Style {
                        self.pos += STYLE_CLOSE.len();
                        return Ok(());
                    }
                    return self.error(
                        at..at + STYLE_CLOSE.len(),
                        "there is no <text> to close here",
                    );
                }
                '<' if self.rest().starts_with(STYLE_OPEN)
                    && matches!(
                        self.rest()[STYLE_OPEN.len()..].chars().next(),
                        Some(' ' | '>')
                    ) =>
                {
                    let inner = self.style_header(style)?;
                    self.text(&inner, Closer::Style, at, in_tag)?;
                }
                '<' if self.lenient => {
                    self.pos += 1;
                    self.push("<", style);
                }
                '<' => {
                    return self.error(at..at + 1, "unexpected <; write \\< for the character");
                }
                other => {
                    self.pos += other.len_utf8();
                    self.push(other.encode_utf8(&mut [0; 4]), style);
                }
            }
        }
    }

    fn code(&mut self) -> Result<(), MarkupError> {
        let style = RunStyle::default();
        let mut open_tag: Option<(String, usize, usize)> = None;
        while let Some(c) = self.peek() {
            let at = self.pos;
            match c {
                '\\' if self.rest()[1..].starts_with(['«', '»']) => {
                    self.pos += 1;
                    let escaped = self.advance_char();
                    self.push(escaped.encode_utf8(&mut [0; 4]), &style);
                }
                '«' => {
                    if open_tag.is_some() {
                        return self.error(at..at + c.len_utf8(), "tags cannot be nested");
                    }
                    let (name, open) = self.tag_header()?;
                    open_tag = Some((name, open, self.out.text.len()));
                }
                '»' => {
                    let Some((name, open, start)) = open_tag.take() else {
                        return self.error(
                            at..at + c.len_utf8(),
                            "there is no tag to close here; write \\» for the character",
                        );
                    };
                    self.pos += c.len_utf8();
                    self.finish_tag(name, open, start)?;
                }
                other => {
                    self.pos += other.len_utf8();
                    self.push(other.encode_utf8(&mut [0; 4]), &style);
                }
            }
        }
        if let Some((_, open, _)) = open_tag {
            return self.error(open..self.pos, "this tag is never closed");
        }
        Ok(())
    }
}

/// Parses the markup of a text element.
pub fn parse_text(source: &str) -> Result<Parsed, MarkupError> {
    let mut parser = Parser::new(source);
    parser.text(&RunStyle::default(), Closer::End, 0, false)?;
    Ok(parser.out)
}

/// Parses the source of a code element. Tags `«name:…»` always have meaning. With `styles`
/// (a code element's `rich` flag), `<text …>…</text>` runs do too, and every other `<` is a
/// character (feature 022, contracts/markup-grammar.md).
pub fn parse_code(source: &str, styles: bool) -> Result<Parsed, MarkupError> {
    let mut parser = Parser::new(source);
    if styles {
        parser.lenient = true;
        parser.text(&RunStyle::default(), Closer::End, 0, false)?;
    } else {
        parser.code()?;
    }
    Ok(parser.out)
}

/// Replaces `{expression}` and `{expression:format}` in text by what `resolve` gives for the
/// part between the braces (the expression, then the format). With `unescape`, `{{` and `}}`
/// stand for the braces themselves. A group that `resolve` cannot answer stays as written, so
/// braces in code survive (feature 017, FR-043).
pub fn substitute(
    source: &str,
    unescape: bool,
    resolve: &mut dyn FnMut(&str, Option<&str>) -> Option<String>,
) -> String {
    scan(source, unescape, false, resolve)
}

/// Rewrites the expression of each `{expression}` / `{expression:format}` group, finding the
/// groups exactly as `substitute` does. `rewrite` gives the group's new expression, or `None`
/// when the braces are not a substitution (they stay text, and what follows is looked at
/// again). Escapes, formats and everything outside the groups are kept as written. `None`
/// when nothing changed.
pub fn rewrite_substitutions(
    source: &str,
    unescape: bool,
    rewrite: &mut dyn FnMut(&str) -> Option<String>,
) -> Option<String> {
    let out = scan(source, unescape, true, &mut |expression, format| {
        let expression = rewrite(expression)?;
        Some(match format {
            Some(format) => format!("{{{expression}:{format}}}"),
            None => format!("{{{expression}}}"),
        })
    });
    (out != source).then_some(out)
}

/// Finds the substitution groups of `source` for `substitute` and `rewrite_substitutions`:
/// `resolve` answers a group with its replacement, or `None` when it is not a substitution.
/// With `keep_escapes`, a doubled brace is written back doubled instead of as one brace.
fn scan(
    source: &str,
    unescape: bool,
    keep_escapes: bool,
    resolve: &mut dyn FnMut(&str, Option<&str>) -> Option<String>,
) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let here = &rest[at..];
        let brace = here.as_bytes()[0];
        if unescape && here.len() > 1 && here.as_bytes()[1] == brace {
            out.push_str(if keep_escapes { &here[..2] } else { &here[..1] });
            rest = &here[2..];
            continue;
        }
        if brace == b'}' {
            out.push('}');
            rest = &here[1..];
            continue;
        }
        let Some(close) = here.find('}') else {
            out.push_str(here);
            return out;
        };
        let inner = &here[1..close];
        let answer = if inner.contains(['\n', '{']) || inner.trim().is_empty() {
            None
        } else {
            let (expression, format) = split_format(inner);
            resolve(expression, format)
        };
        match answer {
            Some(text) => {
                out.push_str(&text);
                rest = &here[close + 1..];
            }
            // Not a substitution: the brace is text, and what follows is looked at again.
            None => {
                out.push('{');
                rest = &here[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Splits `hours:02` into the expression and its format: the part after the last `:` when it
/// looks like one (`.2f`, `02`, `d`) and is not inside a string.
fn split_format(inner: &str) -> (&str, Option<&str>) {
    let Some(colon) = inner.rfind(':') else {
        return (inner, None);
    };
    let (expression, format) = (&inner[..colon], &inner[colon + 1..]);
    let quotes = expression.matches('"').count();
    let looks_like_format = !format.is_empty()
        && format.len() <= 6
        && format
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == 'f' || c == 'd');
    if quotes % 2 == 0 && looks_like_format && !expression.trim().is_empty() {
        (expression, Some(format))
    } else {
        (inner, None)
    }
}

#[cfg(test)]
mod substitute_tests {
    use super::*;

    fn run(source: &str, unescape: bool) -> String {
        substitute(
            source,
            unescape,
            &mut |expression, format| match expression.trim() {
                "name" => Some("Ada".to_string()),
                "n" => Some(format.map_or("3".to_string(), |f| format!("3 in {f}"))),
                _ => None,
            },
        )
    }

    #[test]
    fn expressions_and_formats_are_replaced() {
        assert_eq!(
            run("Hi {name}, {n} and {n:02}", true),
            "Hi Ada, 3 and 3 in 02"
        );
        assert_eq!(run("{n:.2f}", true), "3 in .2f");
    }

    #[test]
    fn doubled_braces_are_literal_in_text_only() {
        assert_eq!(run("{{name}} {name}", true), "{name} Ada");
        // In code a brace is text, and a group inside braces is still looked at.
        assert_eq!(run("{ {name} }", false), "{ Ada }");
    }

    #[test]
    fn what_does_not_resolve_stays_as_written() {
        assert_eq!(
            run("fn main() {} {other} {", false),
            "fn main() {} {other} {"
        );
        assert_eq!(run("a } b", true), "a } b");
    }

    fn rename(source: &str, unescape: bool) -> Option<String> {
        rewrite_substitutions(source, unescape, &mut |expression| {
            let trimmed = expression.trim();
            if trimmed.contains(' ') || trimmed.contains('(') {
                return None;
            }
            Some(expression.replace("box", "card"))
        })
    }

    #[test]
    fn rewriting_finds_the_groups_that_substitution_finds() {
        assert_eq!(
            rename("{box.w} and {box.h:.2f}", true).as_deref(),
            Some("{card.w} and {card.h:.2f}")
        );
        // An escape before a group: the group is still found and the escape kept.
        assert_eq!(
            rename("Type {{ then {box.w}", true).as_deref(),
            Some("Type {{ then {card.w}")
        );
        // A group inside braces that are code is still found.
        assert_eq!(
            rename("if (ok) { draw({box.w}); }", false).as_deref(),
            Some("if (ok) { draw({card.w}); }")
        );
        // A block over several lines is not a substitution.
        assert_eq!(rename("fn f() {\n    box\n}", false), None);
        assert_eq!(rename("{other}", true), None);
    }
}
