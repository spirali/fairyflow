use fairyflow_core::Color;
use fairyflow_core::markup::{parse_code, parse_text};

fn error_at(source: &str) -> (usize, usize) {
    let error = parse_text(source).unwrap_err();
    (error.from, error.to)
}

#[test]
fn plain_text_is_one_run() {
    let parsed = parse_text("Hello").unwrap();
    assert_eq!(parsed.text, "Hello");
    assert_eq!(parsed.runs.len(), 1);
    assert_eq!(parsed.runs[0].range, 0..5);
}

#[test]
fn styling_applies_and_nests() {
    let parsed = parse_text(
        "a<text color='red' size='40'>b<text weight='bold' italic='true'>c</text></text>d",
    )
    .unwrap();
    assert_eq!(parsed.text, "abcd");
    assert_eq!(parsed.runs.len(), 4);
    assert_eq!(
        parsed.runs[1].style.color,
        Some(Color::parse("red").unwrap().into())
    );
    assert_eq!(parsed.runs[2].style.weight, Some(700));
    assert_eq!(parsed.runs[2].style.italic, Some(true));
    assert_eq!(
        parsed.runs[2].style.color,
        Some(Color::parse("red").unwrap().into())
    );
    assert_eq!(parsed.runs[3].style.color, None);
}

#[test]
fn font_attribute_is_kept() {
    let parsed = parse_text("<text font='Serif Name'>x</text>").unwrap();
    assert_eq!(parsed.runs[0].style.font.as_deref(), Some("Serif Name"));
}

#[test]
fn tags_give_byte_ranges_of_the_clean_text() {
    let parsed = parse_text("say «who:<text color='red'>wörld</text>» now").unwrap();
    assert_eq!(parsed.text, "say wörld now");
    assert_eq!(parsed.tags.len(), 1);
    assert_eq!(parsed.tags[0].name, "who");
    assert_eq!(&parsed.text[parsed.tags[0].range.clone()], "wörld");
}

#[test]
fn a_tag_may_sit_inside_styling() {
    let parsed = parse_text("<text size='20'>«a:x»</text>").unwrap();
    assert_eq!(parsed.tags[0].range, 0..1);
}

#[test]
fn newlines_stay_in_the_text() {
    assert_eq!(parse_text("a\nb").unwrap().text, "a\nb");
}

#[test]
fn every_text_escape() {
    assert_eq!(parse_text(r"\<").unwrap().text, "<");
    assert_eq!(parse_text(r"\«").unwrap().text, "«");
    assert_eq!(parse_text(r"\»").unwrap().text, "»");
    assert_eq!(parse_text(r"\\").unwrap().text, "\\");
    assert_eq!(parse_text(r"a\b").unwrap().text, r"a\b");
}

#[test]
fn greater_than_is_ordinary_in_text() {
    assert_eq!(parse_text("a > b").unwrap().text, "a > b");
}

#[test]
fn code_treats_angle_brackets_as_characters() {
    let parsed = parse_code("Vec<u8> <text>", false).unwrap();
    assert_eq!(parsed.text, "Vec<u8> <text>");
    assert!(parsed.tags.is_empty());
}

#[test]
fn code_has_tags_and_two_escapes_only() {
    let parsed = parse_code(r"fn «f:main»() { \« \» \\ \< }", false).unwrap();
    assert_eq!(parsed.text, r"fn main() { « » \\ \< }");
    assert_eq!(&parsed.text[parsed.tags[0].range.clone()], "main");
}

#[test]
fn error_positions() {
    assert_eq!(error_at("a < b"), (2, 3));
    assert_eq!(error_at("<text color='#zz'>x</text>"), (13, 16));
    assert_eq!(error_at("<text bad='1'>x</text>"), (6, 9));
    assert_eq!(error_at("x</text>"), (1, 8));
    assert_eq!(error_at("<text>abc"), (0, 9));
    assert_eq!(error_at("«a:b"), (0, 5));
    assert_eq!(error_at("a»"), (1, 3));
    assert_eq!(error_at("«1a:x»"), (2, 4));
    assert_eq!(error_at("«a b»"), (0, 5));
}

#[test]
fn tags_do_not_nest() {
    let source = "«a:x«b:y»»";
    let error = parse_text(source).unwrap_err();
    assert_eq!(&source[error.from..error.to], "«");
    assert!(error.message.contains("nested"));
    assert!(parse_code(source, false).is_err());
}

#[test]
fn tag_names_are_unique() {
    let source = "«a:x» «a:y»";
    let error = parse_text(source).unwrap_err();
    assert_eq!(&source[error.from..error.to], "a");
    assert!(parse_code(source, false).is_err());
}

#[test]
fn styling_and_tags_must_close_in_order() {
    assert!(parse_text("«a:<text>x»</text>").is_err());
    assert!(parse_text("<text>«a:x</text>»").is_err());
}

#[test]
fn an_empty_tag_is_refused() {
    assert!(parse_text("«a:»").is_err());
    assert!(parse_code("«a:»", false).is_err());
}

#[test]
fn every_code_error_position() {
    let source = "x » y";
    let error = parse_code(source, false).unwrap_err();
    assert_eq!(&source[error.from..error.to], "»");
    let source = "x «a:y";
    let error = parse_code(source, false).unwrap_err();
    assert_eq!(&source[error.from..error.to], "«a:y");
}

#[test]
fn bad_attribute_values_are_refused() {
    for source in [
        "<text size='-1'>x</text>",
        "<text size='big'>x</text>",
        "<text weight='2000'>x</text>",
        "<text italic='yes'>x</text>",
        "<text font=''>x</text>",
        "<text size=1>x</text>",
    ] {
        assert!(parse_text(source).is_err(), "{source}");
    }
}

// Code with styles and quotes (feature 022).

#[test]
fn lenient_code_reads_runs_and_keeps_every_other_angle_bracket() {
    let source = "fn <text weight='800'>main</text>() { let v: Vec<u8> = a < b; <div> }";
    let parsed = parse_code(source, true).unwrap();
    assert_eq!(parsed.text, "fn main() { let v: Vec<u8> = a < b; <div> }");
    let bold = parsed
        .runs
        .iter()
        .find(|run| run.style.weight == Some(800))
        .unwrap();
    assert_eq!(&parsed.text[bold.range.clone()], "main");
}

#[test]
fn lenient_code_has_runs_that_nest_and_sit_inside_tags() {
    let parsed = parse_code(
        "<text size='20'>a <text color='red'>b</text> «t:<text weight='700'>c</text>»</text>",
        true,
    )
    .unwrap();
    assert_eq!(parsed.text, "a b c");
    assert_eq!(&parsed.text[parsed.tags[0].range.clone()], "c");
    let red = parsed
        .runs
        .iter()
        .find(|run| run.style.color.is_some())
        .unwrap();
    assert_eq!(red.style.size.map(|s| s.to_f64()), Some(20.0));
}

#[test]
fn lenient_code_has_few_escapes_and_a_backslash_is_a_character() {
    assert_eq!(
        parse_code(r"\<text> \</text>", true).unwrap().text,
        "<text> </text>"
    );
    assert_eq!(
        parse_code(r"a\nb \\ \« \»", true).unwrap().text,
        r"a\nb \\ « »"
    );
}

#[test]
fn an_unclosed_or_stray_run_in_code_is_an_error_at_its_place() {
    let source = "x <text size='9'>y";
    let error = parse_code(source, true).unwrap_err();
    assert_eq!((error.from, error.to), (2, source.len()));
    let error = parse_code("a </text>", true).unwrap_err();
    assert_eq!((error.from, error.to), (2, 9));
}

#[test]
fn plain_markup_reads_tags_but_not_runs() {
    let parsed = parse_code("<text size='9'>«a:x»</text>", false).unwrap();
    assert_eq!(parsed.text, "<text size='9'>x</text>");
    assert_eq!(&parsed.text[parsed.tags[0].range.clone()], "x");
}

#[test]
fn values_may_be_in_double_quotes_but_the_quotes_must_match() {
    for source in [
        r##"<text color="#ff0000" font="Serif Name">x</text>"##,
        "<text weight='bold' italic=\"true\">x</text>",
    ] {
        assert!(parse_text(source).is_ok(), "{source}");
        assert!(parse_code(source, true).is_ok(), "{source}");
    }
    let mixed = "<text weight=\"700'>x</text>";
    let error = parse_text(mixed).unwrap_err();
    assert!(error.message.contains("never closed"), "{}", error.message);
    assert!(
        parse_text("<text weight=700>x</text>")
            .unwrap_err()
            .message
            .contains("in quotes")
    );
}
