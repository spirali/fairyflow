//! Diagnostic.

use super::*;

/// A named part of laid-out text, in the element's local coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct TagMetrics {
    pub name: String,
    pub bounds: Bounds,
    pub baseline: f64,
}

/// A problem that does not stop the element from being drawn.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Diagnostic {
    /// `element` is the element whose own font is missing and `member` the member that holds
    /// it (`font`); both are `None` for a font named by a markup span, or when the element is
    /// not known.
    MissingFont {
        element: Option<ElementId>,
        member: Option<&'static str>,
        font: String,
    },
    /// A color name the project does not define (feature 015).
    UnknownColor {
        element: ElementId,
        name: String,
    },
    /// A style the project does not define (feature 028): the element is drawn with the
    /// built-in style of its kind.
    UnknownStyle {
        element: ElementId,
        name: String,
    },
    /// A formula that does not typeset: the element is drawn as a placeholder (feature 031).
    Math {
        element: ElementId,
        message: String,
        line: u32,
        column: u32,
    },
    UnknownLanguage(String),
    UnknownTheme(String),
    MissingImage {
        path: String,
        reason: String,
    },
    MissingTag {
        element: ElementId,
        tag: String,
    },
    MissingLines {
        element: ElementId,
    },
    /// A size worked out to nothing.
    EmptySize {
        element: ElementId,
    },
    /// An expression could not be evaluated, so its fallback was used. `property` is the
    /// property's name, `vars.name` for a variable, or `text` for a substitution.
    Expression {
        element: Option<ElementId>,
        property: String,
        problem: Problem,
    },
}

impl Diagnostic {
    /// The element the problem belongs to, if it belongs to one.
    pub fn element(&self) -> Option<&ElementId> {
        match self {
            Diagnostic::MissingTag { element, .. }
            | Diagnostic::MissingLines { element }
            | Diagnostic::EmptySize { element }
            | Diagnostic::UnknownColor { element, .. }
            | Diagnostic::UnknownStyle { element, .. }
            | Diagnostic::Math { element, .. }
            | Diagnostic::Expression {
                element: Some(element),
                ..
            }
            | Diagnostic::MissingFont {
                element: Some(element),
                ..
            } => Some(element),
            _ => None,
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Diagnostic::MissingFont { font, .. } => {
                write!(f, "The font \"{font}\" was not found.")
            }
            Diagnostic::UnknownColor { name, .. } => {
                write!(f, "The color \"{name}\" is not a project color.")
            }
            Diagnostic::UnknownStyle { element, name } => {
                write!(f, "{element}: the project has no style \"{name}\".")
            }
            Diagnostic::Math {
                element,
                message,
                line,
                column,
            } => write!(f, "{element}: line {line}, column {column}: {message}"),
            Diagnostic::UnknownLanguage(name) => {
                write!(
                    f,
                    "The language \"{name}\" is not known, so the code is not highlighted."
                )
            }
            Diagnostic::UnknownTheme(name) => {
                write!(f, "The syntax theme \"{name}\" is not known.")
            }
            Diagnostic::MissingImage { path, reason } => {
                write!(f, "The image \"{path}\" could not be read: {reason}")
            }
            Diagnostic::MissingTag { element, tag } => {
                write!(f, "{element} has no tag \"{tag}\".")
            }
            Diagnostic::MissingLines { element } => {
                write!(f, "{element} does not have those lines.")
            }
            Diagnostic::EmptySize { element } => write!(
                f,
                "{element} has a size that works out to nothing, so it is not shown."
            ),
            Diagnostic::Expression {
                element: Some(element),
                property,
                problem,
            } => write!(f, "{element}.{property}: {problem}"),
            Diagnostic::Expression {
                element: None,
                property,
                problem,
            } => write!(f, "{property}: {problem}"),
        }
    }
}

/// The measured size of a math element, in slide pixels (feature 031).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MathMetrics {
    pub w: f64,
    pub h: f64,
    /// From the top down to the main baseline.
    pub baseline: f64,
    /// Why the formula does not typeset; `w` and `h` are then the placeholder's size.
    pub error: Option<MathMetricsError>,
}

/// A typesetting problem, as the evaluator reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MathMetricsError {
    pub message: String,
    pub line: u32,
    pub column: u32,
}

/// The measured layout of a text or code element.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextMetrics {
    pub w: f64,
    pub h: f64,
    pub lines: Vec<Bounds>,
    pub tags: Vec<TagMetrics>,
    pub max_font_size: f64,
    pub diagnostics: Vec<Diagnostic>,
}
