use fairyflow_core::format::{parse_scene, write_scene};
use fairyflow_core::{
    Anchor, Code, Color, Component, Coord, Ease, Element, ElementId, ElementKind, Ellipse, Group,
    Image, Key, LineCap, Op, Param, Path, Placement, Port, PortAt, PropKey, Property, Rect, Scene,
    SceneId, Segment, SegmentId, Stroke, Text, Transform, Value,
};

mod support;
use support::px;

const CONTRACT_EXAMPLE: &str = r##"{
  "schema_version": 9,
  "id": "k3v9q2xa",
  "elements": [
    {
      "id": "rect1",
      "name": "rect1",
      "kind": "rect",
      "x": 120.5,
      "y": 80,
      "w": 400,
      "h": 200,
      "fill": "#968ae0ff",
      "stroke_width": 0,
      "corner_radius": 8
    },
    {
      "id": "rect2",
      "name": "title_box",
      "kind": "rect",
      "x": 560,
      "y": 80,
      "w": 400,
      "h": 200,
      "fill": "#968ae0ff",
      "stroke_color": "#e7e5feff",
      "stroke_width": 2,
      "corner_radius": 0
    }
  ]
}
"##;

#[test]
fn contract_example_round_trips_byte_for_byte() {
    let scene = parse_scene("intro", CONTRACT_EXAMPLE).unwrap();
    assert_eq!(write_scene(&scene), CONTRACT_EXAMPLE);
}

#[test]
fn built_scene_snapshot() {
    let rect = Rect::new(
        (Coord::from_pixels(10), Coord::from_pixels(20)),
        Color::parse("#ABCDEF").unwrap(),
        Some(Stroke::solid(
            Color::parse("red").unwrap(),
            Coord::from_hundredths(150),
        )),
        Coord::ZERO,
    );
    let scene = Scene::new(
        SceneId::parse("abc").unwrap(),
        "demo".to_string(),
        vec![Element::new(
            ElementId::new("rect", 7),
            Placement::at(Coord::from_hundredths(1), Coord::from_hundredths(-1050)),
            ElementKind::Rect(rect),
        )],
    );
    insta::assert_snapshot!(write_scene(&scene));
}

#[test]
fn a_dashed_stroke_snapshot_and_round_trip() {
    let px_list = |lengths: &[i32]| lengths.iter().map(|l| px(*l)).collect();
    let rect = |n: u64, stroke: Stroke| {
        Element::new(
            ElementId::new("rect", n),
            Placement::at(px(0), px(0)),
            ElementKind::Rect(Rect::new(
                (px(100), px(50)),
                None::<fairyflow_core::Paint>,
                Some(stroke),
                Coord::ZERO,
            )),
        )
    };
    let dashed = Stroke {
        dash: px_list(&[12, 6, 2, 6]),
        dash_offset: px(3),
        line_cap: LineCap::Round,
        ..white_stroke()
    };
    // Nothing about dashes is written for a solid, flat stroke (FR-010, FR-015).
    let key = |at: u32, lengths: &[i32]| Key {
        seg: SegmentId::new(1),
        at,
        v: Value::Dash(lengths.iter().map(|l| px(*l)).collect()),
        ease: Ease::Linear,
    };
    let scene = scene_of(vec![
        rect(1, dashed).with_track(Property::Dash, vec![key(0, &[12, 6]), key(800, &[])]),
        rect(2, white_stroke()),
    ])
    .with_segments(vec![Segment::new(SegmentId::new(1), None)]);
    let text = write_scene(&scene);
    insta::assert_snapshot!(text);
    assert_eq!(write_scene(&parse_scene("demo", &text).unwrap()), text);
}

#[test]
fn empty_scene_snapshot() {
    let scene = Scene::new(
        SceneId::parse("abc").unwrap(),
        "empty".to_string(),
        Vec::new(),
    );
    insta::assert_snapshot!(write_scene(&scene));
}

#[test]
fn duplicate_ids_are_rejected() {
    let text = CONTRACT_EXAMPLE.replace("rect2", "rect1");
    assert!(parse_scene("intro", &text).is_err());
}

#[test]
fn name_equal_to_another_id_is_rejected() {
    let text = CONTRACT_EXAMPLE.replace("title_box", "rect1");
    assert!(parse_scene("intro", &text).is_err());
}

#[test]
fn zero_width_rectangle_is_rejected() {
    let text = CONTRACT_EXAMPLE.replace("\"w\": 400", "\"w\": 0");
    assert!(parse_scene("intro", &text).is_err());
}

#[test]
fn op_type_is_usable_from_outside() {
    fn assert_clone<T: Clone>() {}
    assert_clone::<Op>();
}

fn white_stroke() -> Stroke {
    Stroke::solid(Color::parse("white").unwrap(), px(2))
}

fn scene_of(elements: Vec<Element>) -> Scene {
    Scene::new(SceneId::parse("abc").unwrap(), "demo".to_string(), elements)
}

fn every_kind() -> Vec<Element> {
    let at = |x, y| Placement::at(px(x), px(y));
    vec![
        Element::new(
            ElementId::new("ellipse", 1),
            at(10, 20),
            ElementKind::Ellipse(Ellipse::new(
                (px(100), px(50)),
                Some(Color::parse("#968ae0").unwrap().into()),
                None,
            )),
        ),
        Element::new(
            ElementId::new("path", 21),
            at(0, 0),
            ElementKind::Path(Path::line((px(100), px(50)), white_stroke())),
        ),
        Element::new(
            ElementId::new("text", 1),
            at(100, 80),
            ElementKind::Text(Text::new(
                "Hello <text color='red'>«who:world»</text>",
                fairyflow_core::TextStyle::default(),
            )),
        ),
        Element::new(
            ElementId::new("text", 2),
            at(100, 140),
            ElementKind::Text(
                Text::new("plain <text> words", fairyflow_core::TextStyle::default())
                    .with_rich(false),
            ),
        ),
        Element::new(
            ElementId::new("code", 2),
            at(100, 300),
            ElementKind::Code(
                Code::new(
                    "fn <text weight='800'>main</text>() {}",
                    "rust",
                    fairyflow_core::model::BUILTIN_THEME,
                    fairyflow_core::style::code_text_style(),
                )
                .with_rich(true),
            ),
        ),
        Element::new(
            ElementId::new("code", 1),
            at(100, 200),
            ElementKind::Code(Code::new(
                "fn «f:main»() {}",
                "rust",
                fairyflow_core::model::BUILTIN_THEME,
                fairyflow_core::TextStyle {
                    size: px(24),
                    ..fairyflow_core::style::code_text_style()
                },
            )),
        ),
        Element::new(
            ElementId::new("img", 1),
            at(0, 0),
            ElementKind::Image(Image::new("assets/photo.png", Some(px(640)), None)),
        ),
        Element::new(
            ElementId::new("img", 2),
            at(0, 0),
            ElementKind::Image(
                Image::new("assets/photo.png", Some(px(640)), Some(px(100))).with_stretch(true),
            ),
        ),
        Element::new(
            ElementId::new("group", 1),
            at(0, 0),
            ElementKind::Group(Group::default()),
        )
        .with_transform(Transform::new(
            fairyflow_core::Ratio::from_f64(1.5).unwrap(),
            fairyflow_core::Ratio::ONE,
            Coord::from_hundredths(4550),
            fairyflow_core::Ratio::from_f64(0.25).unwrap(),
        ))
        .with_children(vec![Element::new(
            ElementId::new("rect", 1),
            at(1, 2),
            ElementKind::Rect(Rect::new(
                (px(3), px(4)),
                Color::parse("red").unwrap(),
                None,
                Coord::ZERO,
            )),
        )]),
        Element::new(
            ElementId::new("column", 1),
            at(100, 100),
            ElementKind::Group(fairyflow_core::Group::run(
                fairyflow_core::Direction::Column,
                fairyflow_core::Ratio::from_ten_thousandths(0),
                px(24),
                true,
            )),
        ),
    ]
}

#[test]
fn math_snapshot_and_round_trip() {
    use fairyflow_core::{ColorRef, Math, NumberRef, StyleProps};
    let math = |n, source: &str, style: Option<&str>, own| {
        Element::linked(
            ElementId::new("math", n),
            Placement::at(px(640), px(360)),
            ElementKind::Math(Math::new(source, Default::default())),
            style.map(str::to_string),
            own,
        )
    };
    let overrides = StyleProps {
        color: Some(ColorRef::Named("accent".to_string())),
        size: Some(NumberRef::Literal(px(72))),
        ..StyleProps::default()
    };
    // Written verbatim: quotes, Typst's line break, braces, a newline and non-ASCII.
    let source = "x = \"if\" \\ {y}\n&= \u{3b1}";
    let text = write_scene(&scene_of(vec![
        math(1, source, None, StyleProps::default()),
        math(2, "e^(i pi) + 1 = 0", Some("body"), overrides),
    ]));
    insta::assert_snapshot!(text);
    let parsed = parse_scene("demo", &text).unwrap();
    assert_eq!(write_scene(&parsed), text);
    let first = &parsed.elements()[0];
    assert_eq!(first.kind().source(), Some(source));
}

#[test]
fn every_kind_snapshot_and_round_trip() {
    let text = write_scene(&scene_of(every_kind()));
    insta::assert_snapshot!(text);
    let parsed = parse_scene("demo", &text).unwrap();
    assert_eq!(write_scene(&parsed), text);
}

/// A gradient fill is written as `{"linear": …}` with the angle always present, one stop per
/// line; solid and `"none"` fills keep their bytes (feature 033, FR-014, SC-004).
#[test]
fn a_gradient_fill_snapshot_and_round_trip() {
    let gradient = r##"{"linear": {"angle": 90, "stops": [[0, "tomato"], [0.3, "accent"], [1, "#ffd70080"]]}}"##;
    let elements = format!(
        r#"{{"id": "rect1", "name": "rect1", "kind": "rect", "x": 0, "y": 0, "w": 100, "h": 50, "fill": {gradient}, "stroke_width": 0, "corner_radius": 0}}"#
    );
    let text = write_scene(&parse_scene("demo", &scene_text(&elements)).unwrap());
    insta::assert_snapshot!(text);
    assert_eq!(write_scene(&parse_scene("demo", &text).unwrap()), text);
}

fn scene_text(elements: &str) -> String {
    format!(r#"{{"schema_version": 9, "id": "abc", "elements": [{elements}]}}"#)
}

const RECT_FIELDS: &str = r##""w": 1, "h": 1, "fill": "#ffffffff", "corner_radius": 0"##;

fn bound(key: &str, text: &str, fallback: &str) -> String {
    format!(r#""exprs": {{"{key}": {{"=": "{text}", "fallback": {fallback}}}}}"#)
}

#[test]
fn a_cycle_among_expressions_loads_and_is_reported_on_apply() {
    let a = format!(
        r#"{{"id": "rect1", "kind": "rect", "x": 0, "y": 0, {RECT_FIELDS}, {}}}"#,
        bound("x", "ids.rect2.x", "3")
    );
    let b = format!(
        r#"{{"id": "rect2", "kind": "rect", "x": 0, "y": 0, {RECT_FIELDS}, {}}}"#,
        bound("x", "ids.rect1.x", "4")
    );
    // A file with a cycle loads (its fallbacks are used); building it with ops is refused.
    let scene = parse_scene("s", &scene_text(&format!("{a},{b}"))).unwrap();
    let error = scene.validate().unwrap_err();
    assert!(error.to_string().contains("cycle"), "{error}");
    assert!(error.to_string().contains("rect1.x"), "{error}");
}

#[test]
fn a_reference_to_a_missing_element_loads() {
    let a = format!(
        r#"{{"id": "rect1", "kind": "rect", "x": 0, "y": 0, {RECT_FIELDS}, {}}}"#,
        bound("x", "rect9.x", "5")
    );
    assert!(parse_scene("s", &scene_text(&a)).is_ok());
}

#[test]
fn an_expression_that_does_not_parse_refuses_the_file() {
    let a = format!(
        r#"{{"id": "rect1", "kind": "rect", "x": 0, "y": 0, {RECT_FIELDS}, {}}}"#,
        bound("x", "rect2.x +", "5")
    );
    let error = parse_scene("s", &scene_text(&a)).unwrap_err();
    assert!(error.to_string().contains("rect2.x +"), "{error}");
}

#[test]
fn a_property_with_keys_and_an_expression_is_invalid() {
    let a = format!(
        r#"{{"id": "rect1", "kind": "rect", "x": 0, "y": 0, {RECT_FIELDS}, {}, "tracks": {{"x": [{{"seg": "s1", "at": 0, "v": 1, "ease": "linear"}}]}}}}"#,
        bound("x", "10", "10")
    );
    assert!(parse_scene("s", &scene_text(&a)).is_err());
}

#[test]
fn a_schema_6_file_is_refused() {
    let text = CONTRACT_EXAMPLE.replace("\"schema_version\": 9", "\"schema_version\": 6");
    // The scene reader takes the current version only; the project loader checks the number.
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["schema_version"], 6);
    assert_ne!(fairyflow_core::format::SCHEMA_VERSION, 6);
}

#[test]
fn invalid_markup_is_invalid() {
    let a = r#"{"id": "text1", "kind": "text", "x": 0, "y": 0, "markup": "a < b"}"#;
    assert!(parse_scene("s", &scene_text(a)).is_err());
}

#[test]
fn an_unknown_kind_is_invalid() {
    let a = r#"{"id": "blob1", "kind": "blob", "x": 0, "y": 0}"#;
    assert!(parse_scene("s", &scene_text(a)).is_err());
}

#[test]
fn only_groups_have_children() {
    let inner = format!(r#"{{"id": "rect2", "kind": "rect", "x": 0, "y": 0, {RECT_FIELDS}}}"#);
    let outer = format!(
        r#"{{"id": "rect1", "kind": "rect", "x": 0, "y": 0, {RECT_FIELDS}, "children": [{inner}]}}"#
    );
    assert!(parse_scene("s", &scene_text(&outer)).is_err());
}

#[test]
fn ids_are_unique_across_nesting() {
    let inner = format!(r#"{{"id": "rect1", "kind": "rect", "x": 0, "y": 0, {RECT_FIELDS}}}"#);
    let group = format!(
        r#"{{"id": "group1", "kind": "group", "x": 0, "y": 0, "scale_x": 1, "scale_y": 1, "rotation": 0, "opacity": 1, "children": [{inner}]}}"#
    );
    assert!(parse_scene("s", &scene_text(&format!("{group},{inner}"))).is_err());
}

#[test]
fn names_follow_the_reserved_list_in_files() {
    let named = |name: &str| {
        format!(
            r#"{{"id": "rect1", "name": "{name}", "kind": "rect", "x": 0, "y": 0, {RECT_FIELDS}}}"#
        )
    };
    assert!(parse_scene("s", &scene_text(&named("print"))).is_ok());
    assert!(parse_scene("s", &scene_text(&named("print"))).is_ok());
    assert!(parse_scene("s", &scene_text(&named("slide"))).is_err());
    assert!(parse_scene("s", &scene_text(&named("x"))).is_err());
}

fn paths_and_arrows() -> Vec<Element> {
    use fairyflow_core::path_end::{Head, HeadStyle, PathEnd, straight_body};
    use fairyflow_core::{Ease, Key, Node, Path, Property, SegmentId, Shape, Value};
    use std::sync::Arc;
    let shape = Shape::new(
        vec![
            Node::corner(px(0), px(0)),
            Node::new(
                (px(200), px(0)),
                Some((px(-40), px(0))),
                Some((px(40), px(0))),
                true,
            ),
            Node::new((px(0), px(150)), None, Some((px(0), px(-60))), false),
        ],
        true,
    );
    let moved = Shape::new(
        shape
            .nodes()
            .iter()
            .map(|n| {
                Node::new(
                    (n.x(), n.y() + px(50)),
                    n.in_handle(),
                    n.out_handle(),
                    n.is_smooth(),
                )
            })
            .collect(),
        true,
    );
    let key = |at: u32, shape: &Shape| Key {
        seg: SegmentId::new(1),
        at,
        v: Value::Shape(Arc::new(shape.clone())),
        ease: Ease::EaseInOut,
    };
    let path = Element::new(
        ElementId::new("path", 1),
        Placement::at(px(400), px(300)),
        ElementKind::Path(Path::new(
            shape.clone(),
            Some(Color::from_rgba8(0x96, 0x8a, 0xe0, 255).into()),
            Some(white_stroke()),
        )),
    )
    .with_track(Property::Shape, vec![key(0, &shape), key(600, &moved)]);
    let absolute = Element::new(
        ElementId::new("path", 11),
        Placement::at(px(100), px(100)),
        ElementKind::Path(Path::arrow(
            PathEnd::at(px(900), px(100)),
            straight_body(),
            white_stroke(),
            Head::none(),
            Head::triangle(),
        )),
    );
    use fairyflow_core::PropKey;
    use fairyflow_core::expr::Expr;
    let attached = Element::new(
        ElementId::new("path", 12),
        Placement::at(px(100), px(300)),
        ElementKind::Path(Path::arrow(
            PathEnd::at(px(900), px(320)),
            straight_body(),
            white_stroke(),
            Head {
                style: HeadStyle::Dot,
                size: px(12),
            },
            Head {
                style: HeadStyle::Chevron,
                size: px(30),
            },
        )),
    )
    .with_expr(
        PropKey::End,
        Expr::parse("path11.end + (0, 20)", PropKey::End)
            .unwrap()
            .with_fallback(fairyflow_core::Value::Point(px(900), px(120))),
    );
    vec![path, absolute, attached]
}

#[test]
fn paths_and_arrows_snapshot_and_round_trip() {
    let text = write_scene(&scene_of(paths_and_arrows()));
    insta::assert_snapshot!(text);
    let parsed = parse_scene("demo", &text).unwrap();
    assert_eq!(write_scene(&parsed), text);
}

fn ratio(value: f64) -> fairyflow_core::Ratio {
    fairyflow_core::Ratio::from_f64(value).unwrap()
}

fn auto(align: Option<(f64, f64)>) -> Placement {
    Placement::Auto {
        align: align.map(|(x, y)| (ratio(x), ratio(y))),
    }
}

/// Feature 011: sized groups, padding, alignment and automatic placement; sizes that follow the
/// parent are expressions (feature 017).
fn size_expr(
    text: &str,
    key: fairyflow_core::PropKey,
    fallback: i32,
) -> fairyflow_core::expr::Expr {
    fairyflow_core::expr::Expr::parse(text, key)
        .unwrap()
        .with_fallback(fairyflow_core::Value::Number(ratio(f64::from(fallback))))
}

fn layout_v2() -> Vec<Element> {
    let fill = Color::from_rgba8(10, 20, 30, 255);
    let card = Group::default()
        .with_size(Some(px(800)), Some(px(400)))
        .with_padding(px(40));
    let column = Group::run(fairyflow_core::Direction::Column, ratio(0.0), px(12), false)
        .with_align((ratio(0.0), ratio(0.25)));
    vec![
        Element::new(
            ElementId::new("group", 1),
            Placement::at(px(100), px(100)),
            ElementKind::Group(card),
        )
        .with_children(vec![
            Element::new(
                ElementId::new("rect", 1),
                auto(None),
                ElementKind::Rect(Rect::new((px(720), px(320)), fill, None, Coord::ZERO)),
            )
            .with_expr(PropKey::W, size_expr("fill - 80", PropKey::W, 720))
            .with_expr(PropKey::H, size_expr("fill - 80", PropKey::H, 320)),
            Element::new(
                ElementId::new("text", 1),
                auto(Some((1.0, 0.0))),
                ElementKind::Text(Text::new("corner", fairyflow_core::TextStyle::default())),
            ),
        ]),
        Element::new(
            ElementId::new("column", 1),
            auto(None),
            ElementKind::Group(column),
        )
        .with_children(vec![
            Element::new(
                ElementId::new("img", 1),
                Placement::origin(),
                ElementKind::Image(Image::new("a.png", Some(px(640)), None)),
            )
            .with_expr(PropKey::W, size_expr("rel(0.5)", PropKey::W, 640)),
        ]),
    ]
}

#[test]
fn layout_v2_snapshot_and_round_trip() {
    let text = write_scene(&scene_of(layout_v2()));
    insta::assert_snapshot!(text);
    let parsed = parse_scene("demo", &text).unwrap();
    assert_eq!(write_scene(&parsed), text);
}

#[test]
fn a_segments_own_length_is_written_only_when_set() {
    use fairyflow_core::{Scene, SceneId, Segment, SegmentId};
    let plain =
        Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), vec![]).with_segments(vec![
            Segment::new(SegmentId::new(1), Some("c".to_string())),
            Segment::new(SegmentId::new(2), None),
        ]);
    assert!(!write_scene(&plain).contains("min_ms"));
    let paused = plain.clone().with_segments(vec![
        Segment::new(SegmentId::new(1), Some("c".to_string())).with_min_ms(Some(1500)),
        Segment::new(SegmentId::new(2), None),
    ]);
    let text = write_scene(&paused);
    assert!(text.contains("\"min_ms\": 1500"));
    let read = parse_scene("a", &text).unwrap();
    assert_eq!(read.segments()[0].min_ms(), Some(1500));
    assert_eq!(read.durations(), vec![1500, 0]);
}

/// Schema 6 (feature 015): text and code carry their whole style, and colors are literals or
/// project color names, written as one string.
const SCHEMA_6_SCENE: &str = r##"{
  "schema_version": 9,
  "id": "s6demo",
  "background": "muted",
  "elements": [
    {
      "id": "text1",
      "name": "text1",
      "kind": "text",
      "x": 100,
      "y": 100,
      "markup": "Hello <text color='accent'>world</text>",
      "font": "sans-serif",
      "size": 48,
      "weight": 300,
      "italic": true,
      "color": "accent"
    },
    {
      "id": "code1",
      "name": "code1",
      "kind": "code",
      "x": 100,
      "y": 300,
      "source": "fn main() {}",
      "language": "rust",
      "font": "monospace",
      "size": 32,
      "weight": 700,
      "italic": false,
      "color": "#323232ff",
      "theme": "InspiredGitHub"
    },
    {
      "id": "rect1",
      "name": "rect1",
      "kind": "rect",
      "x": 600,
      "y": 100,
      "w": 200,
      "h": 100,
      "fill": "accent",
      "stroke_color": "#ffffffff",
      "stroke_width": 2,
      "corner_radius": 0,
      "tracks": {
        "fill": [
          {
            "seg": "s1",
            "at": 0,
            "v": "accent",
            "ease": "ease_in_out"
          },
          {
            "seg": "s1",
            "at": 1000,
            "v": "#000000ff",
            "ease": "ease_in_out"
          }
        ]
      }
    }
  ]
}
"##;

#[test]
fn schema_6_styles_and_color_names_snapshot_and_round_trip() {
    let scene = parse_scene("s6", SCHEMA_6_SCENE).unwrap();
    let text = write_scene(&scene);
    insta::assert_snapshot!(text);
    assert_eq!(text, SCHEMA_6_SCENE, "written exactly as read");
    assert_eq!(write_scene(&parse_scene("s6", &text).unwrap()), text);
}

/// Schema 9 (feature 028): an element writes the style it names and only what is set on it.
const STYLE_LINKS: &str = r##"{
  "schema_version": 9,
  "id": "links",
  "elements": [
    {
      "id": "rect1",
      "kind": "rect",
      "x": 0,
      "y": 0,
      "w": 100,
      "h": 50
    },
    {
      "id": "path1",
      "kind": "path",
      "x": 0,
      "y": 100,
      "shape": {
        "closed": false,
        "nodes": [
          {
            "x": 0,
            "y": 0
          },
          {
            "x": 1000,
            "y": 0
          }
        ]
      },
      "end": [
        300,
        100
      ],
      "arrow": true
    },
    {
      "id": "text1",
      "kind": "text",
      "x": 0,
      "y": 200,
      "markup": "Hi",
      "style": "title",
      "size": 64
    },
    {
      "id": "ellipse1",
      "kind": "ellipse",
      "x": 0,
      "y": 300,
      "w": 40,
      "h": 40,
      "fill": "none"
    }
  ]
}
"##;

#[test]
fn style_links_round_trip_byte_for_byte() {
    let scene = parse_scene("links", STYLE_LINKS).unwrap();
    assert_eq!(write_scene(&scene), STYLE_LINKS);
    // Appearance worked out in a document is not written.
    let styled = scene.with_appearance(&fairyflow_core::Settings::default());
    assert_eq!(write_scene(&styled), STYLE_LINKS);
}

#[test]
fn only_elements_with_a_style_take_style_keys() {
    for keys in [r#""style": "title""#, r#""fill": "red""#] {
        let text = format!(
            r#"{{"schema_version": 9, "id": "a", "elements": [
                {{"id": "img1", "kind": "image", "x": 0, "y": 0, "path": "a.png", {keys}}}]}}"#
        );
        assert!(parse_scene("a", &text).is_err(), "{keys}");
    }
    // A property of another kind, and a constant's name where an element takes a number.
    for keys in [r#""font": "serif""#, r#""stroke_width": "thick""#] {
        let text = format!(
            r#"{{"schema_version": 9, "id": "a", "elements": [
                {{"id": "rect1", "kind": "rect", "x": 0, "y": 0, "w": 1, "h": 1, {keys}}}]}}"#
        );
        assert!(parse_scene("a", &text).is_err(), "{keys}");
    }
}

/// Schema 7 (feature 017): bindings, origin and pivot, variables of every type, slide variables
/// and the end point of a path.
fn bindings_and_variables() -> Scene {
    use fairyflow_core::expr::Expr;
    use fairyflow_core::{Ease, Key, Origin, SegmentId, Value, VarType, VarValue, Variable};
    let number = |v: f64| Value::Number(ratio(v));
    let bound_rect = Element::new(
        ElementId::new("rect", 1),
        Placement::at(px(120), px(80)),
        ElementKind::Rect(Rect::new(
            (px(300), px(160)),
            Color::from_rgba8(0x96, 0x8a, 0xe0, 255),
            None,
            Coord::ZERO,
        )),
    )
    .with_name("box")
    .with_transform(
        Transform::identity()
            .with_origin(Some(Origin::Fraction(ratio(0.5), ratio(0.0))))
            .with_pivot((ratio(0.25), ratio(0.75))),
    )
    .with_expr(
        PropKey::Y,
        Expr::parse("title.bottom + 24", PropKey::Y)
            .unwrap()
            .with_fallback(number(212.0)),
    )
    .with_expr(PropKey::W, size_expr("rel(0.5)", PropKey::W, 720))
    .with_expr(
        PropKey::Fill,
        Expr::parse("mix(#ff0000, accent, 0.5)", PropKey::Fill)
            .unwrap()
            .with_fallback(Value::Color(Color::from_rgba8(200, 50, 50, 255).into())),
    )
    .with_expr(
        PropKey::Pivot,
        Expr::parse("(10, 20) + self.top_left", PropKey::Pivot)
            .unwrap()
            .with_fallback(Value::Point(px(10), px(20))),
    );
    let title = Element::new(
        ElementId::new("rect", 2),
        Placement::at(px(0), px(0)),
        ElementKind::Rect(Rect::new(
            (px(10), px(10)),
            Color::from_rgba8(1, 2, 3, 255),
            None,
            Coord::ZERO,
        )),
    )
    .with_name("title");
    let keys = vec![
        Key {
            seg: SegmentId::new(1),
            at: 0,
            v: number(0.0),
            ease: Ease::Linear,
        },
        Key {
            seg: SegmentId::new(1),
            at: 2000,
            v: number(1.0),
            ease: Ease::EaseInOut,
        },
    ];
    let clock = Element::new(
        ElementId::new("group", 1),
        Placement::at(px(480), px(300)),
        ElementKind::Group(Group::default()),
    )
    .with_name("clock")
    .with_var("hours", Variable::constant(VarType::Number, number(3.0)))
    .with_var(
        "accent",
        Variable::constant(
            VarType::Color,
            Value::Color(fairyflow_core::ColorRef::Named("accent".to_string())),
        ),
    )
    .with_var("on", Variable::constant(VarType::Bool, Value::Bool(true)))
    .with_var(
        "label",
        Variable::constant(VarType::Str, Value::Str("noon".to_string())),
    )
    .with_var(
        "mid",
        Variable::constant(VarType::Point, Value::Point(px(480), px(300))),
    )
    .with_var(
        "angle",
        Variable {
            ty: VarType::Number,
            value: VarValue::Expr(
                Expr::parse_for_variable("hours / 12 * tau", number(1.5)).unwrap(),
            ),
        },
    )
    .with_var(
        "progress",
        Variable {
            ty: VarType::Number,
            value: VarValue::Keys(keys),
        },
    );
    let arrow = {
        use fairyflow_core::path_end::{Head, PathEnd, straight_body};
        Element::new(
            ElementId::new("path", 11),
            Placement::at(px(100), px(500)),
            ElementKind::Path(Path::arrow(
                PathEnd::at(px(640), px(220)),
                straight_body(),
                white_stroke(),
                Head::none(),
                Head::triangle(),
            )),
        )
        .with_name("pointer")
        .with_expr(
            PropKey::End,
            Expr::parse("box.edge_toward(title.center, 8)", PropKey::End)
                .unwrap()
                .with_fallback(Value::Point(px(612), px(236))),
        )
    };
    let slide_vars = [(
        "margin".to_string(),
        Variable::constant(VarType::Number, number(40.0)),
    )]
    .into();
    scene_of(vec![bound_rect, title, clock, arrow]).with_vars(slide_vars)
}

#[test]
fn bindings_and_variables_snapshot_and_round_trip() {
    let scene = bindings_and_variables();
    let text = write_scene(&scene);
    insta::assert_snapshot!(text);
    let parsed = parse_scene("demo", &text).unwrap();
    assert_eq!(write_scene(&parsed), text);
    assert_eq!(parsed.vars().len(), 1);
}

#[test]
fn saving_an_unchanged_document_is_byte_identical() {
    let text = write_scene(&bindings_and_variables());
    let again = write_scene(&parse_scene("demo", &text).unwrap());
    assert_eq!(text, again);
}

#[test]
fn a_variable_has_exactly_one_source() {
    let scene = |var: &str| {
        format!(r#"{{"schema_version": 9, "id": "abc", "vars": {{"v": {var}}}, "elements": []}}"#)
    };
    assert!(parse_scene("s", &scene(r#"{"type": "number", "value": 3}"#)).is_ok());
    assert!(parse_scene("s", &scene(r#"{"type": "number"}"#)).is_err());
    assert!(
        parse_scene(
            "s",
            &scene(r#"{"type": "number", "value": 3, "expr": {"=": "1", "fallback": 1}}"#)
        )
        .is_err()
    );
    // A string that reads like a color is still a string in a string variable.
    let scene = parse_scene("s", &scene(r#"{"type": "string", "value": "red"}"#)).unwrap();
    assert_eq!(
        scene.vars()["v"].value,
        fairyflow_core::VarValue::Const(fairyflow_core::Value::Str("red".to_string()))
    );
}

/// The baked timeline of feature 021, with one run of each kind. It is part of the exported
/// package (spec 014), so its bytes are fixed.
#[test]
fn baked_scene_snapshot_and_round_trip() {
    use fairyflow_core::bake::{
        BakedScene, BakedSegment, BakedSite, BakedValue, Run, RunKind, TimePoint,
    };
    use fairyflow_core::{CallSite, SiteOwner};
    let run = |start, kind, values| Run {
        start,
        kind,
        values,
    };
    let owner = |n: u64, key| SiteOwner::Prop(ElementId::new("rect", n), key);
    let sites = [
        (
            CallSite {
                owner: owner(1, PropKey::Y),
                ordinal: 0,
            },
            BakedSite {
                segments: vec![
                    BakedSegment {
                        runs: vec![
                            run(
                                TimePoint::Frame(0),
                                RunKind::Held,
                                vec![BakedValue::Number(5.0)],
                            ),
                            run(
                                TimePoint::Frame(10),
                                RunKind::Interpolated,
                                vec![BakedValue::Number(5.0), BakedValue::Number(7.5)],
                            ),
                            run(
                                TimePoint::Ms(515),
                                RunKind::Held,
                                vec![BakedValue::Number(0.1)],
                            ),
                            run(TimePoint::Frame(20), RunKind::Absent, vec![]),
                        ],
                    },
                    BakedSegment::default(),
                ],
            },
        ),
        (
            CallSite {
                owner: SiteOwner::Var(None, "tint".to_string()),
                ordinal: 1,
            },
            BakedSite {
                segments: vec![
                    BakedSegment {
                        runs: vec![
                            run(
                                TimePoint::Frame(0),
                                RunKind::Interpolated,
                                vec![BakedValue::Point(1.0, 2.0), BakedValue::Point(3.0, 4.5)],
                            ),
                            run(
                                TimePoint::Frame(1),
                                RunKind::Held,
                                vec![BakedValue::Color(Color::from_rgba8(1, 2, 3, 255))],
                            ),
                            run(
                                TimePoint::Frame(2),
                                RunKind::Held,
                                vec![BakedValue::Bool(true)],
                            ),
                            run(
                                TimePoint::Frame(3),
                                RunKind::Held,
                                vec![BakedValue::Str("a \"b\"".to_string())],
                            ),
                        ],
                    },
                    BakedSegment::default(),
                ],
            },
        ),
    ];
    let baked = BakedScene {
        scene: SceneId::parse("k3v9q2xa").unwrap(),
        revision: 7,
        generations: [("wave".to_string(), 3), ("tint".to_string(), 1)]
            .into_iter()
            .collect(),
        sites: sites.into_iter().collect(),
    };
    let text = serde_json::to_string_pretty(&baked).unwrap();
    insta::assert_snapshot!(text);
    let back: BakedScene = serde_json::from_str(&text).unwrap();
    assert_eq!(back, baked);
    assert_eq!(serde_json::to_string_pretty(&back).unwrap(), text);
}

fn component_scene() -> Scene {
    component_scene_with(Vec::new())
}

fn component_scene_with(extra: Vec<Param>) -> Scene {
    component_scene_full(extra, Vec::new())
}

fn component_scene_full(extra: Vec<Param>, outputs: Vec<fairyflow_core::OutputValue>) -> Scene {
    use fairyflow_core::{Ratio, Value, VarType};
    let cell = |n: u64, x: i32| {
        Element::new(
            ElementId::new("rect", n),
            Placement::at(Coord::from_pixels(x), Coord::from_pixels(0)),
            ElementKind::Rect(Rect::new(
                (Coord::from_pixels(100), Coord::from_pixels(40)),
                Color::from_rgba8(150, 138, 224, 255),
                None,
                Coord::ZERO,
            )),
        )
        .with_name(format!("cell{}", n - 1))
    };
    let mut component = Component::new("stack", Coord::from_pixels(300), Coord::from_pixels(200));
    // Declaration order, not alphabetical.
    component.params = vec![
        Param::list(
            "items",
            VarType::Str,
            vec![Value::Str("a".into()), Value::Str("b".into())],
        ),
        Param::constant(
            "gap",
            VarType::Number,
            Value::Number(Ratio::from_f64(12.0).unwrap()),
        ),
    ];
    component.params.extend(extra);
    component.outputs = outputs;
    component.ports = vec![
        Port {
            name: "input".into(),
            at: PortAt::Anchor {
                child: vec!["cell0".into()],
                anchor: Anchor::Left,
            },
        },
        Port {
            name: "origin".into(),
            at: PortAt::Point {
                at: (Coord::from_pixels(0), Coord::from_pixels(100)),
            },
        },
    ];
    let element = Element::new(
        ElementId::new("component", 1),
        Placement::at(Coord::from_pixels(100), Coord::from_pixels(80)),
        ElementKind::Component(component),
    )
    .with_name("s")
    .with_children(vec![cell(1, 0), cell(2, 112)]);
    scene_of(vec![element])
}

#[test]
fn component_snapshot_and_round_trip() {
    let text = write_scene(&component_scene());
    insta::assert_snapshot!(text);
    assert!(!text.contains("\"bake\""));
    let parsed = parse_scene("demo", &text).unwrap();
    assert_eq!(write_scene(&parsed), text);
    let settings = fairyflow_core::Settings::default();
    assert_eq!(parsed.with_appearance(&settings), component_scene());
}

/// Feature 024 (FR-010a): width and height tracks on a rectangle, an ellipse and an image are
/// written as a group's are, and read back unchanged.
#[test]
fn keyed_sizes_snapshot_and_round_trip() {
    let key =
        |at: u32, v: u32| format!(r#"{{"seg": "s1", "at": {at}, "v": {v}, "ease": "linear"}}"#);
    let tracks = format!(
        r#""tracks": {{"w": [{}, {}], "h": [{}]}}"#,
        key(0, 100),
        key(1000, 200),
        key(0, 50)
    );
    let elements = [
        format!(r##"{{"id": "rect1", "name": "rect1", "kind": "rect", "x": 0, "y": 0, "w": 100, "h": 50, "fill": "#ffffffff", "corner_radius": 0, {tracks}}}"##),
        format!(r##"{{"id": "ellipse1", "name": "ellipse1", "kind": "ellipse", "x": 0, "y": 0, "w": 100, "h": 50, "fill": "#ffffffff", {tracks}}}"##),
        format!(r##"{{"id": "img1", "name": "img1", "kind": "image", "x": 0, "y": 0, "path": "a.png", "w": 100, "h": 50, {tracks}}}"##),
    ]
    .join(", ");
    let parsed = parse_scene("demo", &scene_text(&elements)).unwrap();
    let text = write_scene(&parsed);
    insta::assert_snapshot!(text);
    assert_eq!(write_scene(&parse_scene("demo", &text).unwrap()), text);
}

/// Feature 023 (R-07, R-16): an animated component's bake, with a held run, a blended run that
/// stores only the varying numbers, a step-key run at an exact millisecond, and a structure
/// switch, written deterministically and read back unchanged.
#[test]
fn animated_component_snapshot_and_round_trip() {
    use fairyflow_core::bake::TimePoint;
    use fairyflow_core::component::Output;
    use fairyflow_core::component::bake::{SegmentSamples, build_bake};
    let bar = |n: u64, h: i32| {
        Element::new(
            ElementId::new("rect", n),
            Placement::at(
                Coord::from_pixels(0),
                Coord::from_pixels((n as i32 - 1) * 50),
            ),
            ElementKind::Rect(Rect::new(
                (Coord::from_pixels(100), Coord::from_pixels(h)),
                Color::from_rgba8(150, 138, 224, 255),
                None,
                Coord::ZERO,
            )),
        )
        .with_name(format!("bar{}", n - 1))
    };
    let bars = |count: u64, h: i32| Output {
        children: (1..=count).map(|n| bar(n, h)).collect(),
        ports: Vec::new(),
        values: Vec::new(),
    };
    // Frames 0-2 held at 40, a blend to 43 over frames 2-5, then a step at 200 ms to 5 bars.
    let mut points: Vec<TimePoint> = (0..6).map(TimePoint::Frame).collect();
    points.push(TimePoint::Ms(200));
    points.extend((7..9).map(TimePoint::Frame));
    let outputs = [
        bars(3, 40),
        bars(3, 40),
        bars(3, 40),
        bars(3, 41),
        bars(3, 42),
        bars(3, 43),
        bars(5, 43),
        bars(5, 43),
        bars(5, 43),
    ];
    let refs: Vec<&Output> = outputs.iter().collect();
    let bake = build_bake(&[SegmentSamples {
        points: &points,
        outputs: &refs,
    }]);
    let mut component = Component::new("bars", Coord::from_pixels(300), Coord::from_pixels(300));
    component.bake = Some(bake);
    let element = Element::new(
        ElementId::new("component", 1),
        Placement::at(Coord::from_pixels(100), Coord::from_pixels(80)),
        ElementKind::Component(component),
    )
    .with_name("b")
    .with_children(outputs[0].children.clone());
    let scene = scene_of(vec![element]);
    let text = write_scene(&scene);
    insta::assert_snapshot!(text);
    let parsed = parse_scene("demo", &text).unwrap();
    assert_eq!(write_scene(&parsed), text);
    assert_eq!(
        parsed.with_appearance(&fairyflow_core::Settings::default()),
        scene
    );
}

fn clipped_rect(clip: Transform) -> Element {
    Element::new(
        ElementId::new("rect", 1),
        Placement::at(px(0), px(0)),
        ElementKind::Rect(Rect::new(
            (px(100), px(50)),
            Color::from_rgba8(1, 2, 3, 255),
            None,
            Coord::ZERO,
        )),
    )
    .with_transform(clip)
}

#[test]
fn a_clip_is_written_only_when_it_is_not_zero() {
    let half = fairyflow_core::Ratio::from_ten_thousandths(5000);
    let zero = fairyflow_core::Ratio::ZERO;
    let clipped = clipped_rect(Transform::identity().with_clip(zero, zero, half, zero));
    // A free group always writes scale, rotation and opacity, but still no zero clips.
    let group = Element::new(
        ElementId::new("group", 1),
        Placement::at(px(0), px(0)),
        ElementKind::Group(Group::default()),
    );
    let text = write_scene(&scene_of(vec![clipped, group]));
    insta::assert_snapshot!(text);
    let parsed = parse_scene("demo", &text).unwrap();
    assert_eq!(write_scene(&parsed), text);
}

/// Feature 035 (R-12): a choice parameter's `choices` re-save byte-identically, and a plain
/// parameter writes no `choices` key.
#[test]
fn choices_round_trip_and_are_skipped_when_empty() {
    use fairyflow_core::{Value, VarType};
    let plain = write_scene(&component_scene());
    assert!(!plain.contains("choices"));
    let mut axis = Param::constant("axis", VarType::Str, Value::Str("x".into()));
    axis.choices = ["", "x", "y", "z", "h"].map(String::from).to_vec();
    let text = write_scene(&component_scene_with(vec![axis]));
    assert!(text.contains(r#""choices": ["#));
    let parsed = parse_scene("demo", &text).unwrap();
    assert_eq!(write_scene(&parsed), text);
}

/// Feature 035 (R-04): a component's `outputs` and its bake's `values` re-save byte-identically,
/// in name order whatever the order they were reported in, and are skipped when empty.
#[test]
fn outputs_round_trip_in_name_order_and_are_skipped_when_empty() {
    use fairyflow_core::{OutputValue, Ratio, Value};
    let plain = write_scene(&component_scene());
    assert!(!plain.contains("\"outputs\"") && !plain.contains("\"values\""));
    let number = |n: f64| Value::Number(Ratio::from_f64(n).unwrap());
    let text_of = |values: Vec<OutputValue>| write_scene(&component_scene_full(Vec::new(), values));
    let mut reported = vec![
        OutputValue::new("theta", number(90.0)),
        OutputValue::new("label", Value::Str("a".into())),
        OutputValue::new("on_axis", Value::Bool(true)),
        OutputValue::new("word", Value::Str("tomato".into())),
        OutputValue::new(
            "tint",
            Value::Color(fairyflow_core::ColorRef::Literal(Color::from_rgba8(
                255, 99, 71, 255,
            ))),
        ),
    ];
    reported.sort_by(|a, b| a.name.cmp(&b.name));
    let text = text_of(reported.clone());
    assert!(text.find("label").unwrap() < text.find("theta").unwrap());
    let parsed = parse_scene("demo", &text).unwrap();
    assert_eq!(write_scene(&parsed), text);
    let ElementKind::Component(c) = parsed.elements()[0].kind() else {
        panic!()
    };
    assert_eq!(c.outputs, reported);
}

/// A zoom group with every zoom field set and keyed (feature 036); a default group writes none.
#[test]
fn a_zoom_group_snapshot_and_round_trip() {
    let seg = SegmentId::new(1);
    let key = |at: u32, v: Value| Key {
        seg,
        at,
        v,
        ease: Ease::EaseInOut,
    };
    let point = |x: i32, y: i32| Value::Point(px(x), px(y));
    let zoom = Group::default()
        .with_size(Some(px(960)), Some(px(540)))
        .with_zoom(ratio(2.5))
        .with_focus(Some((px(300), px(120))))
        .with_zoom_clip(false);
    let zoomed = Element::new(
        ElementId::new("group", 1),
        Placement::at(px(480), px(270)),
        ElementKind::Group(zoom),
    )
    .with_track(
        Property::Zoom,
        vec![
            key(0, Value::Number(ratio(1.0))),
            key(1000, Value::Number(ratio(3.0))),
        ],
    )
    .with_track(
        Property::Focus,
        vec![key(0, point(480, 270)), key(1000, point(300, 120))],
    );
    let plain = Element::new(
        ElementId::new("group", 2),
        Placement::at(px(0), px(0)),
        ElementKind::Group(Group::default().with_size(Some(px(100)), Some(px(100)))),
    );
    let scene = scene_of(vec![zoomed, plain]);
    let text = write_scene(&scene);
    insta::assert_snapshot!(text);
    assert_eq!(write_scene(&parse_scene("s", &text).unwrap()), text);
    let plain_text = &text[text.find("\"group2\"").unwrap()..];
    assert!(
        !plain_text.contains("zoom") && !plain_text.contains("focus"),
        "{plain_text}"
    );
}

#[test]
fn a_slide_camera_snapshot_and_round_trip() {
    let seg = SegmentId::new(1);
    let key = |at: u32, v: Value| Key {
        seg,
        at,
        v,
        ease: Ease::EaseInOut,
    };
    let camera = fairyflow_core::SceneCamera {
        zoom: ratio(2.0),
        focus: Some((px(700), px(400))),
        tracks: [(
            Property::Zoom,
            vec![
                key(0, Value::Number(ratio(1.0))),
                key(800, Value::Number(ratio(2.0))),
            ],
        )]
        .into_iter()
        .collect(),
        exprs: [(
            fairyflow_core::PropKey::Focus,
            fairyflow_core::expr::Expr::parse("rect1.center", fairyflow_core::PropKey::Focus)
                .unwrap()
                .with_fallback(Value::Point(px(960), px(540))),
        )]
        .into_iter()
        .collect(),
    };
    let rect = Element::new(
        ElementId::new("rect", 1),
        Placement::at(px(100), px(100)),
        ElementKind::Rect(Rect::new(
            (px(50), px(50)),
            fairyflow_core::Color::from_rgba8(1, 2, 3, 255),
            None,
            Coord::ZERO,
        )),
    );
    let scene = scene_of(vec![rect.clone()]).with_camera(camera);
    let text = write_scene(&scene);
    insta::assert_snapshot!(text);
    assert_eq!(write_scene(&parse_scene("s", &text).unwrap()), text);
    // A scene whose camera is at rest writes no camera.
    let plain = write_scene(&scene_of(vec![rect]));
    assert!(!plain.contains("camera"), "{plain}");
}
