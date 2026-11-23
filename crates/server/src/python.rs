//! Writing values into console commands (feature 024). Every piece of text that goes into an
//! echoed or generated command passes through `literal`, so the command, run on its own, gives
//! back exactly that text.

/// `text` as a Python string literal. JSON's string syntax is a subset of Python's, and it
/// escapes quotes, backslashes and control characters.
pub fn literal(text: &str) -> String {
    serde_json::to_string(text).expect("strings always serialize")
}

#[cfg(test)]
mod tests {
    use super::literal;

    #[test]
    fn escapes_what_python_needs() {
        assert_eq!(literal("plain"), "\"plain\"");
        assert_eq!(literal("a \"b\" \\ c"), "\"a \\\"b\\\" \\\\ c\"");
        assert_eq!(literal("two\nlines\t\u{7}"), "\"two\\nlines\\t\\u0007\"");
        assert_eq!(literal("🎞"), "\"🎞\"");
    }
}
