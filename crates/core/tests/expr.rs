//! Parser and interpreter tests for the expression language (contracts/expression-language.md).

use fairyflow_core::expr::bit_cases::BIT_CASES;
use fairyflow_core::expr::interp::format as format_value;
use fairyflow_core::expr::{
    Env, EvalValue, Node, ParseError, Problem, Ty, TypeEnv, check, eval, eval_const, parse_ast,
};
use fairyflow_core::{Expr, PropKey, Value};

fn num(text: &str) -> f64 {
    match eval_const(text) {
        Ok(EvalValue::Number(n)) => n,
        other => panic!("`{text}` gave {other:?}"),
    }
}

fn point(text: &str) -> (f64, f64) {
    match eval_const(text) {
        Ok(EvalValue::Point(x, y)) => (x, y),
        other => panic!("`{text}` gave {other:?}"),
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn parse_error(text: &str) -> ParseError {
    parse_ast(text).expect_err(text)
}

fn problem(text: &str) -> Problem {
    let ast = parse_ast(text).unwrap();
    eval(&ast, &mut fairyflow_core::expr::NoEnv)
        .unwrap_err()
        .problem
}

#[test]
fn precedence_and_associativity() {
    assert_eq!(num("1 + 2 * 3"), 7.0);
    assert_eq!(num("-2 * 3"), -6.0);
    assert_eq!(num("10 - 4 - 3"), 3.0);
    assert_eq!(num("100 / 10 / 5"), 2.0);
    assert_eq!(num("7 % 4"), 3.0);
    assert_eq!(point("(1, 2) + (3, 4) * 2"), (7.0, 10.0));
    assert!(matches!(
        eval_const("not true and false"),
        Ok(EvalValue::Bool(false))
    ));
    assert!(matches!(
        eval_const("not (true and false)"),
        Ok(EvalValue::Bool(true))
    ));
    assert!(matches!(
        eval_const("1 < 2 and 2 < 3 or false"),
        Ok(EvalValue::Bool(true))
    ));
}

#[test]
fn literals() {
    assert_eq!(num("12"), 12.0);
    assert_eq!(num("0.5"), 0.5);
    assert_eq!(
        eval_const("\"a\\\"b\""),
        Ok(EvalValue::Str("a\"b".to_string()))
    );
    let color = |text: &str| match eval_const(text) {
        Ok(EvalValue::Color(c)) => c.rgba8(),
        other => panic!("{other:?}"),
    };
    assert_eq!(color("#f80"), [0xff, 0x88, 0x00, 0xff]);
    assert_eq!(color("#ff880080"), [0xff, 0x88, 0x00, 0x80]);
    // No exponent and no leading dot.
    assert!(parse_ast("1e3").is_err());
    assert!(parse_ast(".5").is_err());
}

#[test]
fn errors_carry_byte_positions() {
    assert_eq!(parse_error("1 +").position, 3);
    assert_eq!(parse_error("(1, 2, 3)").position, 5);
    let chained = parse_error("a < b < c");
    assert_eq!(chained.position, 6);
    assert!(chained.expected.contains("chained"));
    // Any bare name may be called now; unknown ones are type errors (feature 021).
    assert!(parse_ast("foo(1)").is_ok());
    assert!(parse_ast("x(1) + 2").is_ok());
    assert_eq!(parse_error("1 + (2").position, 6);
    assert_eq!(parse_error("1 $ 2").position, 2);
}

#[test]
fn limits() {
    let long = format!("1{}", "+1".repeat(5_000));
    assert_eq!(long.len(), 10_001);
    let error = parse_error(&long);
    assert!(error.expected.contains("10000"));
    let at_limit = format!("1{}", "+1".repeat(4_999));
    assert!(parse_ast(&at_limit).is_ok());

    let nested = |depth: usize| format!("{}1{}", "(".repeat(depth), ")".repeat(depth));
    assert!(parse_ast(&nested(64)).is_ok());
    let deep = parse_error(&nested(65));
    assert!(deep.expected.contains("64"));
}

struct Types;

impl TypeEnv for Types {
    fn name(&self, name: &str) -> Option<Ty> {
        match name {
            "n" => Some(Ty::Number),
            "p" => Some(Ty::Point),
            "c" => Some(Ty::Color),
            "s" => Some(Ty::Str),
            _ => None,
        }
    }
    fn member(&self, _: Ty, _: &str, _: &[Ty]) -> Option<Ty> {
        None
    }
}

fn ty(text: &str) -> Result<Ty, Problem> {
    check(&parse_ast(text).unwrap(), &Types, None).map_err(|e| e.problem)
}

#[test]
fn types() {
    assert_eq!(ty("n + 1"), Ok(Ty::Number));
    assert_eq!(ty("p + p * 2"), Ok(Ty::Point));
    assert_eq!(ty("p.x + 1"), Ok(Ty::Number));
    assert!(matches!(ty("p + 1"), Err(Problem::Type(_))));
    assert!(matches!(ty("if(1, 2, 3)"), Err(Problem::Type(_))));
    assert!(matches!(ty("if(true, 1, p)"), Err(Problem::Type(_))));
    assert_eq!(ty("if(n > 1, p, (0, 0))"), Ok(Ty::Point));
    assert_eq!(ty("s + \"a\""), Ok(Ty::Str));
    assert_eq!(ty("c == #fff"), Ok(Ty::Bool));
    assert!(matches!(ty("c + c"), Err(Problem::Type(_))));
    assert_eq!(
        ty("missing + 1"),
        Err(Problem::Unresolved("missing".into()))
    );
    assert_eq!(ty("mix(c, #000, 0.5)"), Ok(Ty::Color));
    assert!(matches!(ty("fill"), Err(Problem::Type(m)) if m.contains("w and h")));

    let ast = parse_ast("fill - 40").unwrap();
    assert_eq!(
        check(&ast, &Types, Some(PropKey::W)).map_err(|e| e.problem),
        Ok(Ty::Number)
    );
    assert!(check(&ast, &Types, Some(PropKey::X)).is_err());
}

#[test]
fn short_forms_only_for_w_and_h() {
    assert!(Expr::parse("fill - 40", PropKey::W).is_ok());
    assert!(Expr::parse("max(rel(0.5), 200)", PropKey::H).is_ok());
    let error = Expr::parse("fill", PropKey::X).unwrap_err();
    assert_eq!(error.expected, "fill and rel apply to w and h only");
    assert!(Expr::parse("1 + rel(0.5)", PropKey::Gap).is_err());
}

#[test]
fn functions() {
    assert!(close(num("sin(0)"), 0.0));
    assert!(close(num("cos(0)"), 1.0));
    assert!(close(num("atan2(1, 1)"), std::f64::consts::FRAC_PI_4));
    assert_eq!(num("sqrt(16)"), 4.0);
    assert_eq!(num("abs(-3)"), 3.0);
    assert_eq!(num("floor(2.7)"), 2.0);
    assert_eq!(num("ceil(2.1)"), 3.0);
    assert_eq!(num("round(2.5)"), 3.0);
    assert_eq!(num("round(-2.5)"), -3.0);
    assert_eq!(num("pow(2, 10)"), 1024.0);
    assert_eq!(num("min(3, 1, 2)"), 1.0);
    assert_eq!(num("max(3, 1, 2)"), 3.0);
    assert_eq!(num("clamp(5, 0, 3)"), 3.0);
    assert_eq!(num("clamp(-5, 0, 3)"), 0.0);
    assert_eq!(num("lerp(10, 20, 0.25)"), 12.5);
    assert_eq!(point("lerp((0, 0), (10, 20), 0.5)"), (5.0, 10.0));
    assert!(close(num("deg(pi)"), 180.0));
    assert!(close(num("rad(180)"), std::f64::consts::PI));
    assert!(close(num("tau"), 2.0 * std::f64::consts::PI));
    let (x, y) = point("polar(2, pi / 2)");
    assert!(close(x, 0.0) && close(y, 2.0));
    let (x, y) = point("rotate((1, 0), (0, 0), pi / 2)");
    assert!(close(x, 0.0) && close(y, 1.0));
    let (x, y) = point("rotate((2, 1), (1, 1), pi)");
    assert!(close(x, 0.0) && close(y, 1.0));
    assert_eq!(num("distance((0, 0), (3, 4))"), 5.0);
    assert_eq!(num("length((3, 4))"), 5.0);
    assert_eq!(point("normalize((0, 5))"), (0.0, 1.0));
    assert!(matches!(problem("normalize((0, 0))"), Problem::Domain(_)));
    assert_eq!(
        eval_const("mix(#000000, #ffffff, 0.5)"),
        eval_const("#808080")
    );
    assert_eq!(eval_const("color(\"#f80\")"), eval_const("#f80"));
    assert!(matches!(problem("color(\"nonsense\")"), Problem::Domain(_)));
    assert_eq!(eval_const("str(2.5)"), Ok(EvalValue::Str("2.5".into())));
    assert_eq!(
        eval_const("\"a\" + \"b\" == \"ab\""),
        Ok(EvalValue::Bool(true))
    );
    assert_eq!(eval_const("#fff == #ffffff"), Ok(EvalValue::Bool(true)));
    assert_eq!(point("-(1, 2)"), (-1.0, -2.0));
    assert_eq!(num("(3, 4).y"), 4.0);
}

#[test]
fn evaluation_problems() {
    assert_eq!(problem("1 / 0"), Problem::NonFinite);
    assert_eq!(problem("sqrt(-1)"), Problem::NonFinite);
    assert!(matches!(problem("1 + \"a\""), Problem::Type(_)));
    assert_eq!(problem("nope + 1"), Problem::Unresolved("nope".into()));
}

#[test]
fn if_evaluates_only_the_chosen_branch() {
    assert_eq!(num("if(true, 1, 1 / 0)"), 1.0);
    assert_eq!(num("if(false, 1 / 0, 2)"), 2.0);
    assert_eq!(problem("if(false, 1, 1 / 0)"), Problem::NonFinite);
    // `and` and `or` stop early too.
    assert_eq!(
        eval_const("false and 1 / 0 > 1"),
        Ok(EvalValue::Bool(false))
    );
    assert_eq!(eval_const("true or 1 / 0 > 1"), Ok(EvalValue::Bool(true)));
}

#[test]
fn name_spans_cover_exactly_their_text() {
    let text = "  title.y + 50 + sibling.w * pi";
    let ast = parse_ast(text).unwrap();
    let mut names = Vec::new();
    ast.walk(&mut |node| {
        if let Node::Name(name) = &node.node {
            assert_eq!(node.span.text(text), name);
            names.push(name.clone());
        }
        if let Node::Member(_, name, span) = &node.node {
            assert_eq!(span.text(text), name);
        }
    });
    assert_eq!(names, ["title", "sibling", "pi"]);
}

struct Names;

impl Env for Names {
    fn name(&mut self, name: &str) -> Result<EvalValue, Problem> {
        match name {
            "a" => Ok(EvalValue::Number(4.0)),
            "box" => Ok(EvalValue::Element(0)),
            "fill" => Ok(EvalValue::Number(800.0)),
            _ => Err(Problem::Unresolved(name.into())),
        }
    }
    fn member(
        &mut self,
        base: &EvalValue,
        member: &str,
        args: &[EvalValue],
    ) -> Result<EvalValue, Problem> {
        match (base, member, args) {
            (EvalValue::Element(_), "w", []) => Ok(EvalValue::Number(100.0)),
            (EvalValue::Element(_), "point", [EvalValue::Number(f), EvalValue::Number(g)]) => {
                Ok(EvalValue::Point(f * 100.0, g * 50.0))
            }
            _ => Err(Problem::Unresolved(member.into())),
        }
    }
}

#[test]
fn names_and_members_come_from_the_environment() {
    let run = |text: &str| eval(&parse_ast(text).unwrap(), &mut Names);
    assert_eq!(run("box.w / 2 + a"), Ok(EvalValue::Number(54.0)));
    assert_eq!(run("box.point(0.5, 1)"), Ok(EvalValue::Point(50.0, 50.0)));
    assert_eq!(run("rel(0.5)"), Ok(EvalValue::Number(400.0)));
    let error = run("a + missing").unwrap_err();
    assert_eq!(error.problem, Problem::Unresolved("missing".into()));
    assert_eq!((error.span.start, error.span.end), (4, 11));
}

#[test]
fn substitution_formats() {
    let n = |v: f64, f: Option<&str>| format_value(&EvalValue::Number(v), f).unwrap();
    assert_eq!(n(std::f64::consts::PI, Some(".2f")), "3.14");
    assert_eq!(n(5.0, Some("02")), "05");
    assert_eq!(n(12.0, Some("04")), "0012");
    assert_eq!(n(4.6, Some("d")), "5");
    assert_eq!(n(3.0, None), "3");
    assert_eq!(n(0.12345, None), "0.1235");
    assert_eq!(n(2.50, None), "2.5");
    assert_eq!(n(-0.00001, None), "0");
    assert_eq!(n(-0.001, Some(".1f")), "0.0");
    assert!(format_value(&EvalValue::Number(1.0), Some("x")).is_err());
    assert_eq!(
        format_value(&EvalValue::Str("hi".into()), None).unwrap(),
        "hi"
    );
    assert_eq!(format_value(&EvalValue::Bool(true), None).unwrap(), "true");
    assert_eq!(
        format_value(&EvalValue::Point(1.0, 2.5), None).unwrap(),
        "(1, 2.5)"
    );
}

#[test]
fn bits_are_fixed() {
    for (text, expected) in BIT_CASES {
        let bits = fairyflow_core::expr::bit_cases::bits_of(text).expect(text);
        assert_eq!(bits, *expected, "{text}: {bits:#018x}");
    }
    // The three cases named in the plan.
    assert_eq!(num("sin(1.234)").to_bits(), 0x3fee33c23ed44442);
    assert_eq!(num("atan2(1, 3)").to_bits(), 0x3fd4978fa3269ee1);
    assert_eq!(num("pow(2.5, 1.7)").to_bits(), 0x4012fdcf53f3e6f3);
}

/// The WebAssembly check (`scripts/wasm-bits.mjs`) compares against this file.
#[test]
fn writes_bit_cases_for_the_wasm_check() {
    let cases: Vec<_> = BIT_CASES
        .iter()
        .map(|(text, bits)| serde_json::json!({ "expr": text, "bits": format!("{bits:016x}") }))
        .collect();
    let target = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(
        target.join("bit_cases.json"),
        serde_json::to_string_pretty(&cases).unwrap(),
    )
    .unwrap();
}

#[test]
fn expr_round_trips_through_json() {
    let expr = Expr::parse("title.y + 50", PropKey::Y)
        .unwrap()
        .with_fallback(Value::Number(
            fairyflow_core::Ratio::from_f64(12.5).unwrap(),
        ));
    let json = serde_json::to_string(&expr).unwrap();
    assert_eq!(json, r#"{"=":"title.y + 50","fallback":12.5}"#);
    let back: Expr = serde_json::from_str(&json).unwrap();
    assert_eq!(back, expr);
    assert_eq!(back.text(), "title.y + 50");
    let bad = serde_json::from_str::<Expr>(r#"{"=":"1 +","fallback":0}"#).unwrap_err();
    assert!(bad.to_string().contains("1 +") && bad.to_string().contains("byte 3"));
}

#[test]
fn equality_ignores_the_tree() {
    let a = Expr::parse("1+1", PropKey::X).unwrap();
    let b = Expr::parse("1+1", PropKey::X).unwrap();
    let c = Expr::parse("1 + 1", PropKey::X).unwrap();
    assert_eq!(a, b);
    assert_ne!(a, c);
}

#[test]
fn point_and_color_fallbacks_round_trip() {
    let point = Expr::parse("box.center", PropKey::Pos)
        .unwrap()
        .with_fallback(Value::Point(
            fairyflow_core::Coord::from_pixels(3),
            fairyflow_core::Coord::from_pixels(4),
        ));
    let json = serde_json::to_string(&point).unwrap();
    assert_eq!(
        json,
        r#"{"=":"box.center","fallback":[3.0,4.0]}"#.replace(".0", "")
    );
    assert_eq!(serde_json::from_str::<Expr>(&json).unwrap(), point);
    let color = Expr::parse("accent", PropKey::Fill).unwrap();
    let json = serde_json::to_string(&color).unwrap();
    assert_eq!(serde_json::from_str::<Expr>(&json).unwrap(), color);
}

// ---- parsing and evaluating never panic (SC-007) -------------------------------------

mod never_panics {
    use fairyflow_core::expr::{NoEnv, eval, parse_ast};
    use proptest::prelude::*;

    /// Text built from the pieces of the language, so nesting and odd shapes are likely.
    fn pieces() -> impl Strategy<Value = String> {
        let piece = prop_oneof![
            Just("(".to_string()),
            Just(")".to_string()),
            Just(", ".to_string()),
            Just(" + ".to_string()),
            Just(" - ".to_string()),
            Just(" * ".to_string()),
            Just(" / ".to_string()),
            Just(".".to_string()),
            Just("sin(".to_string()),
            Just("if(".to_string()),
            Just("not ".to_string()),
            Just("\"".to_string()),
            Just("#ff00ff".to_string()),
            Just("1e999".to_string()),
            Just("x".to_string()),
            "[0-9]{1,5}",
            "\\PC{0,8}",
        ];
        proptest::collection::vec(piece, 0..2500).prop_map(|parts| parts.concat())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(256))]

        #[test]
        fn random_text_parses_or_is_refused(text in pieces()) {
            let text: String = text.chars().take(10_000).collect();
            if let Ok(ast) = parse_ast(&text) {
                let _ = eval(&ast, &mut NoEnv);
            }
        }

        #[test]
        fn deep_nesting_is_refused_not_overflowed(depth in 1usize..400) {
            let text = format!("{}1{}", "(".repeat(depth), ")".repeat(depth));
            let parsed = parse_ast(&text);
            if depth > 64 {
                prop_assert!(parsed.is_err());
            }
        }
    }
}

/// `Types` that also knows the functions `foo` and `sin`.
struct WithFunctions;

impl TypeEnv for WithFunctions {
    fn name(&self, name: &str) -> Option<Ty> {
        Types.name(name)
    }
    fn member(&self, base: Ty, member: &str, args: &[Ty]) -> Option<Ty> {
        Types.member(base, member, args)
    }
    fn function(&self, name: &str) -> bool {
        matches!(name, "foo" | "sin")
    }
}

#[test]
fn a_call_to_any_name_parses_as_a_call() {
    let ast = parse_ast("foo(1, (2, 3))").unwrap();
    let Node::Call(callee, args) = &ast.node else {
        panic!("not a call: {ast:?}");
    };
    assert!(matches!(&callee.node, Node::Name(n) if n == "foo"));
    assert_eq!(args.len(), 2);
}

#[test]
fn registered_functions_type_as_any_and_others_are_refused_at_the_name() {
    let ast = parse_ast("foo(1, n)").unwrap();
    assert_eq!(
        check(&ast, &WithFunctions, None).map_err(|e| e.problem),
        Ok(Ty::Any)
    );
    let error = check(&ast, &Types, None).unwrap_err();
    assert_eq!(error.problem.to_string(), "unknown function `foo`");
    assert_eq!((error.span.start, error.span.end), (0, 3));
    // Arguments are checked too.
    let bad = parse_ast("foo(1 + p)").unwrap();
    assert!(matches!(
        check(&bad, &WithFunctions, None).map_err(|e| e.problem),
        Err(Problem::Type(_))
    ));
}

#[test]
fn built_in_names_win_over_registered_functions() {
    let ast = parse_ast("sin(n)").unwrap();
    assert_eq!(
        check(&ast, &WithFunctions, None).map_err(|e| e.problem),
        Ok(Ty::Number)
    );
    // The built-in's own argument rules apply, not the registered function's.
    let bad = parse_ast("sin(p)").unwrap();
    assert!(check(&bad, &WithFunctions, None).is_err());
}

#[test]
fn a_registered_function_without_parentheses_is_not_an_unknown_name() {
    let ast = parse_ast("foo").unwrap();
    let error = check(&ast, &WithFunctions, None).unwrap_err();
    assert!(matches!(error.problem, Problem::Type(_)), "{error:?}");
    assert!(error.problem.to_string().contains("call it as foo(...)"));
    // A name that is neither stays unknown.
    let ast = parse_ast("bar").unwrap();
    assert!(matches!(
        check(&ast, &WithFunctions, None).unwrap_err().problem,
        Problem::Unresolved(_)
    ));
}

/// Feature 024 (FR-017): only the `fill` keyword on its own means stretch.
#[test]
fn only_fill_on_its_own_is_stretch() {
    let is_fill = |text: &str| {
        fairyflow_core::Expr::parse(text, fairyflow_core::PropKey::W)
            .unwrap()
            .is_fill()
    };
    assert!(is_fill("fill"));
    assert!(is_fill(" (fill) "));
    assert!(is_fill("((fill))"));
    assert!(!is_fill("fill + 0"));
    assert!(!is_fill("fill - 10"));
    assert!(!is_fill("fill * 1"));
}
