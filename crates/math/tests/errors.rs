//! Source that does not typeset says why and where (feature 031, SC-006), and a formula over the
//! time limit is drawn once it is done (FR-018, FR-023).

mod support;

use fairyflow_core::{Diagnostic, ResolvedKind};
use fairyflow_math::TypstTypesetter;
use fairyflow_raster::{MathError, MathErrorKind, NodeKind, RenderContext};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use support::{Project, context, math, resolve};

use MathErrorKind::{Busy, NoFiles, Syntax, TooSlow, Typeset};

const NO_FILES_MESSAGE: &str = "Formulas can't read files or packages";

fn error(source: &str) -> MathError {
    match &*context().formula(source) {
        Ok(_) => panic!("{source:?} typeset"),
        Err(error) => error.clone(),
    }
}

/// The kind, message, line, column and byte range of the problem with `source`.
#[track_caller]
fn refused(
    source: &str,
    kind: MathErrorKind,
    message: &str,
    (line, column): (u32, u32),
    range: std::ops::Range<usize>,
) {
    assert_eq!(
        error(source),
        MathError {
            kind,
            message: message.to_string(),
            line,
            column,
            from: range.start,
            to: range.end,
        },
        "{source:?}"
    );
}

#[test]
fn a_syntax_error_is_at_its_place() {
    // Typst takes an unmatched parenthesis as it is; an unclosed string is not math.
    refused("x + \"if", Syntax, "unclosed string", (1, 5), 4..7);
}

#[test]
fn an_unknown_name_is_at_its_place() {
    refused("x + foo(3)", Typeset, "unknown variable: foo", (1, 5), 4..7);
}

#[test]
fn lines_and_columns_count_from_one_in_characters() {
    refused(
        "x\ny + foo(3) + qq",
        Typeset,
        "unknown variable: foo",
        (2, 5),
        6..9,
    );
    // α and β take two bytes each and one column each.
    refused(
        "α + β + foo(3)",
        Typeset,
        "unknown variable: foo",
        (1, 9),
        10..13,
    );
}

#[test]
fn files_and_packages_cannot_be_read() {
    for source in [
        "#read(\"secret.txt\")",
        "#import \"@preview/physica:0.9.3\": *",
        "#image(\"photo.png\")",
    ] {
        let found = error(source);
        assert_eq!(
            (found.kind, found.message.as_str(), found.line),
            (NoFiles, NO_FILES_MESSAGE, 1),
            "{source}"
        );
    }
}

#[test]
fn only_math_is_accepted() {
    // Typst's own words for what it refuses inside an equation.
    for (source, words) in [
        ("#set page(width: 10pt)", "set is only allowed"),
        ("#datetime.today()", "date"),
        ("#while true {}", "condition is always true"),
    ] {
        let found = error(source);
        assert_eq!(found.kind, Typeset, "{source}");
        assert!(found.message.contains(words), "{source}: {}", found.message);
        assert!(found.to <= source.len() && found.line == 1, "{found:?}");
    }
    // The source cannot close the equation and go on in markup.
    refused(
        "x $ #set page() $",
        Syntax,
        "unexpected dollar sign",
        (1, 3),
        2..3,
    );
}

#[test]
fn a_trailing_comment_does_not_swallow_the_end() {
    assert!(context().formula("x + y // the sum").is_ok());
}

#[test]
fn an_empty_source_draws_nothing_and_is_not_typeset() {
    let context = context();
    for source in ["", "  \n "] {
        let formula = context.formula(source);
        let formula = formula.as_ref().as_ref().unwrap();
        assert!(formula.drawing.paths.is_empty() && formula.typeset.width == 0.0);
    }
    assert_eq!(context.formula_typeset_count(), 0);
}

#[test]
fn a_failing_formula_in_a_file_opens_as_a_placeholder_with_its_problem() {
    let project = Project::new("", &[vec![math(1, "x + foo(3)", (10, 10), 40)]]);
    let document = project.document();
    let context = context();
    let scene = &document.scenes()[0];
    let resolved = resolve(&context, &document, scene);
    let [problem] = resolved.diagnostics.as_slice() else {
        panic!("{:?}", resolved.diagnostics);
    };
    assert!(matches!(problem, Diagnostic::Math { .. }));
    assert_eq!(
        problem.to_string(),
        "math1: line 1, column 5: unknown variable: foo"
    );
    let element = &resolved.elements[0];
    assert!(matches!(
        element.kind,
        ResolvedKind::Math { failed: true, .. }
    ));
    assert_eq!(
        (element.local_bounds.w, element.local_bounds.h),
        (240.0, 60.0)
    );
    // The hatched area that also stands for a missing image.
    let drawn = fairyflow_raster::display_scene(&context, &resolved, document.settings());
    assert!(matches!(drawn.children[0].kind, NodeKind::Group { .. }));
}

/// A context whose typesetter waits for the test before it compiles, with what releases it and
/// what says that a late result has landed.
fn gated(limit: Duration) -> (RenderContext, Sender<()>, Receiver<()>) {
    let (release, gate) = channel();
    let context = RenderContext::new(&[], false);
    context.set_typesetter(Some(Arc::new(TypstTypesetter::with_gate(limit, gate))));
    let (landed, ready) = channel();
    context.set_formula_listener(Some(Arc::new(move || {
        let _ = landed.send(());
    })));
    (context, release, ready)
}

/// Long enough that a failure is a failure, not a slow machine.
const PATIENCE: Duration = Duration::from_secs(60);

fn kind_of(context: &RenderContext, source: &str) -> MathErrorKind {
    match &*context.formula(source) {
        Ok(_) => panic!("{source} typeset"),
        Err(error) => error.kind,
    }
}

#[test]
fn a_formula_over_the_time_limit_is_pending_until_it_is_done() {
    let (context, release, ready) = gated(Duration::from_millis(20));
    let first = context.formula("x^2");
    let Err(error) = &*first else {
        panic!("the worker is held");
    };
    assert_eq!(
        (error.kind, error.message.as_str(), error.from, error.to),
        (TooSlow, "This formula took too long to typeset", 0, 3)
    );
    // Asked again while it is pending, nothing more is typeset.
    assert_eq!(kind_of(&context, "x^2"), TooSlow);
    assert_eq!(context.formula_typeset_count(), 1);
    release.send(()).unwrap();
    ready.recv_timeout(PATIENCE).unwrap();
    // The late result has taken the mark's place (`cache.rs` compares it with a cold one).
    assert!(context.formula("x^2").is_ok());
    assert_eq!(context.formula_typeset_count(), 1);
}

#[test]
fn a_third_slow_formula_is_not_started_and_not_kept() {
    // Long enough for the last formula to typeset within it once nothing holds it.
    let (context, release, ready) = gated(Duration::from_millis(500));
    assert_eq!(kind_of(&context, "a"), TooSlow);
    assert_eq!(kind_of(&context, "b"), TooSlow);
    let busy = context.formula("c");
    let Err(error) = &*busy else {
        panic!("two workers are held");
    };
    assert_eq!(
        (error.kind, error.message.as_str()),
        (
            Busy,
            "Other formulas are still typesetting; try again in a moment"
        )
    );
    assert_eq!(context.formula_typeset_count(), 2);
    for _ in 0..2 {
        release.send(()).unwrap();
    }
    for _ in 0..2 {
        ready.recv_timeout(PATIENCE).unwrap();
    }
    // Without a sender nothing waits at the gate.
    drop(release);
    assert!(context.formula("c").is_ok());
    assert_eq!(context.formula_typeset_count(), 3);
}
