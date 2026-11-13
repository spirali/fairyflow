use ff2_core::format::{parse_scene, write_scene};
use ff2_core::{
    Anchor, Code, Color, Coord, Element, ElementId, ElementKind, Ellipse, Group, Image, Op, Part,
    Path, Placement, Rect, Reference, Relative, Scene, SceneId, Stroke, Text, Transform,
};

const CONTRACT_EXAMPLE: &str = r##"{
  "schema_version": 6,
  "id": "k3v9q2xa",
  "elements": [
    {
      "id": "rect1",
      "kind": "rect",
      "x": 120.5,
      "y": 80,
      "w": 400,
      "h": 200,
      "fill": "#968ae0ff",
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
      "stroke": {
        "color": "#e7e5feff",
        "width": 2
      },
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
        Some(Stroke {
            color: Color::parse("red").unwrap().into(),
            width: Coord::from_hundredths(150),
        }),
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

fn px(value: i32) -> Coord {
    Coord::from_pixels(value)
}

fn white_stroke() -> Stroke {
    Stroke {
        color: Color::parse("white").unwrap().into(),
        width: px(2),
    }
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
            ElementId::new("line", 1),
            at(0, 0),
            ElementKind::Path(Path::line((px(100), px(50)), white_stroke())),
        ),
        Element::new(
            ElementId::new("text", 1),
            at(100, 80),
            ElementKind::Text(Text::new(
                "Hello <text color='red'>«who:world»</text>",
                ff2_core::TextStyle::builtin_text(),
            )),
        ),
        Element::new(
            ElementId::new("code", 1),
            at(100, 200),
            ElementKind::Code(Code::new(
                "fn «f:main»() {}",
                "rust",
                ff2_core::model::BUILTIN_THEME,
                ff2_core::TextStyle {
                    size: px(24),
                    ..ff2_core::TextStyle::builtin_code()
                },
            )),
        ),
        Element::new(
            ElementId::new("img", 1),
            at(0, 0),
            ElementKind::Image(Image::new("assets/photo.png", Some(px(640)), None)),
        ),
        Element::new(
            ElementId::new("group", 1),
            at(0, 0),
            ElementKind::Group(Group::default()),
        )
        .with_transform(Transform::new(
            ff2_core::Ratio::from_f64(1.5).unwrap(),
            ff2_core::Ratio::ONE,
            Coord::from_hundredths(4550),
            ff2_core::Ratio::from_f64(0.25).unwrap(),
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
            ElementKind::Group(ff2_core::Group::run(
                ff2_core::Direction::Column,
                ff2_core::Ratio::from_ten_thousandths(0),
                px(24),
                true,
            )),
        ),
    ]
}

#[test]
fn every_kind_snapshot_and_round_trip() {
    let text = write_scene(&scene_of(every_kind()));
    insta::assert_snapshot!(text);
    let parsed = parse_scene("demo", &text).unwrap();
    assert_eq!(write_scene(&parsed), text);
}

fn relative_to(id: ElementId, part: Option<Part>) -> Placement {
    Placement::Relative(Relative {
        own_anchor: Anchor::Left,
        reference: Reference::Element { id, part },
        anchor: Anchor::Right,
        dx: px(10),
        dy: Coord::ZERO,
        held: None,
    })
}

fn small_rect(number: u64, placement: Placement) -> Element {
    Element::new(
        ElementId::new("rect", number),
        placement,
        ElementKind::Rect(Rect::new(
            (px(3), px(4)),
            Color::parse("red").unwrap(),
            None,
            Coord::ZERO,
        )),
    )
}

#[test]
fn relative_placement_snapshot_and_round_trip() {
    let code = Element::new(
        ElementId::new("code", 1),
        Placement::at(px(0), px(0)),
        ElementKind::Code(Code::new(
            "«ret:x»\ny",
            "text",
            ff2_core::model::BUILTIN_THEME,
            ff2_core::TextStyle::builtin_code(),
        )),
    );
    let elements = vec![
        code,
        small_rect(
            1,
            relative_to(
                ElementId::new("code", 1),
                Some(Part::Tag("ret".to_string())),
            ),
        ),
        small_rect(
            2,
            relative_to(ElementId::new("code", 1), Some(Part::Lines(1, 2))),
        ),
        small_rect(
            3,
            Placement::Relative(Relative {
                own_anchor: Anchor::Center,
                reference: Reference::Slide,
                anchor: Anchor::Center,
                dx: Coord::ZERO,
                dy: Coord::from_hundredths(-250),
                held: None,
            }),
        ),
    ];
    let text = write_scene(&scene_of(elements));
    insta::assert_snapshot!(text);
    assert_eq!(write_scene(&parse_scene("demo", &text).unwrap()), text);
}

fn scene_text(elements: &str) -> String {
    format!(r#"{{"schema_version": 4, "id": "abc", "elements": [{elements}]}}"#)
}

const RECT_FIELDS: &str = r##""w": 1, "h": 1, "fill": "#ffffffff", "corner_radius": 0"##;

fn relation_to(target: &str) -> String {
    format!(
        r#""at": {{"own_anchor": "left", "ref": "{target}", "anchor": "right", "dx": 0, "dy": 0}}"#
    )
}

#[test]
fn a_relation_cycle_is_invalid() {
    let a = format!(
        r#"{{"id": "rect1", "kind": "rect", {}, {RECT_FIELDS}}}"#,
        relation_to("rect2")
    );
    let b = format!(
        r#"{{"id": "rect2", "kind": "rect", {}, {RECT_FIELDS}}}"#,
        relation_to("rect1")
    );
    let error = parse_scene("s", &scene_text(&format!("{a},{b}"))).unwrap_err();
    assert!(error.to_string().contains("cycle"), "{error}");
}

#[test]
fn a_reference_to_a_missing_element_is_invalid() {
    let a = format!(
        r#"{{"id": "rect1", "kind": "rect", {}, {RECT_FIELDS}}}"#,
        relation_to("rect9")
    );
    assert!(parse_scene("s", &scene_text(&a)).is_err());
}

#[test]
fn a_reference_to_a_missing_tag_is_allowed() {
    let target = format!(r#"{{"id": "rect2", "kind": "rect", "x": 0, "y": 0, {RECT_FIELDS}}}"#);
    let user = format!(
        r#"{{"id": "rect1", "kind": "rect", "at": {{"own_anchor": "left", "ref": "rect2", "tag": "nope", "anchor": "right"}}, {RECT_FIELDS}}}"#
    );
    assert!(parse_scene("s", &scene_text(&format!("{target},{user}"))).is_ok());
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
fn a_name_reserved_later_stays_valid_in_a_file() {
    let a = format!(
        r#"{{"id": "rect1", "name": "slide", "kind": "rect", "x": 0, "y": 0, {RECT_FIELDS}}}"#
    );
    assert!(parse_scene("s", &scene_text(&a)).is_ok());
}

fn paths_and_arrows() -> Vec<Element> {
    use ff2_core::path_end::{Head, HeadStyle, PathEnd, straight_body};
    use ff2_core::{Ease, Key, Node, Path, Property, SegmentId, Shape, Value};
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
        ElementId::new("arrow", 1),
        Placement::at(px(100), px(100)),
        ElementKind::Path(Path::arrow(
            PathEnd::at(px(900), px(100)),
            straight_body(),
            white_stroke(),
            Head::none(),
            Head::triangle(),
        )),
    );
    let attached = Element::new(
        ElementId::new("arrow", 2),
        Placement::Relative(Relative {
            own_anchor: Anchor::Start,
            reference: Reference::Element {
                id: ElementId::new("path", 1),
                part: None,
            },
            anchor: Anchor::Right,
            dx: px(10),
            dy: Coord::ZERO,
            held: None,
        }),
        ElementKind::Path(Path::arrow(
            PathEnd {
                placement: Placement::Relative(Relative {
                    own_anchor: Anchor::End,
                    reference: Reference::Element {
                        id: ElementId::new("arrow", 1),
                        part: None,
                    },
                    anchor: Anchor::End,
                    dx: Coord::ZERO,
                    dy: px(20),
                    held: None,
                }),
                gap: px(8),
            },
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

fn ratio(value: f64) -> ff2_core::Ratio {
    ff2_core::Ratio::from_f64(value).unwrap()
}

fn auto(align: Option<(f64, f64)>) -> Placement {
    Placement::Auto {
        align: align.map(|(x, y)| (ratio(x), ratio(y))),
    }
}

fn rel(fraction: f64, offset: i32) -> ff2_core::Length {
    ff2_core::Length::Rel {
        fraction: ratio(fraction),
        offset: px(offset),
    }
}

/// Feature 011: sized groups, padding, alignment, automatic placement and relative lengths.
fn layout_v2() -> Vec<Element> {
    let fill = Color::from_rgba8(10, 20, 30, 255);
    let card = Group::default()
        .with_size(Some(px(800).into()), Some(px(400).into()))
        .with_padding(px(40));
    let column = Group::run(ff2_core::Direction::Column, ratio(0.0), px(12), false)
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
                ElementKind::Rect(Rect::new(
                    (ff2_core::Length::FILL, rel(1.0, -40)),
                    fill,
                    None,
                    Coord::ZERO,
                )),
            ),
            Element::new(
                ElementId::new("text", 1),
                auto(Some((1.0, 0.0))),
                ElementKind::Text(Text::new("corner", ff2_core::TextStyle::builtin_text())),
            ),
        ]),
        Element::new(
            ElementId::new("column", 1),
            auto(None),
            ElementKind::Group(column),
        )
        .with_children(vec![Element::new(
            ElementId::new("img", 1),
            Placement::origin(),
            ElementKind::Image(Image::new("a.png", None, None).sized(Some(rel(0.5, 0)), None)),
        )]),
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
    use ff2_core::{Scene, SceneId, Segment, SegmentId};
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
  "schema_version": 6,
  "id": "s6demo",
  "background": "muted",
  "elements": [
    {
      "id": "text1",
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
      "kind": "code",
      "x": 100,
      "y": 300,
      "source": "fn main() {}",
      "language": "rust",
      "theme": "InspiredGitHub",
      "font": "monospace",
      "size": 32,
      "weight": 700,
      "italic": false,
      "color": "#323232ff"
    },
    {
      "id": "rect1",
      "kind": "rect",
      "x": 600,
      "y": 100,
      "w": 200,
      "h": 100,
      "fill": "accent",
      "stroke": {
        "color": "#ffffffff",
        "width": 2
      },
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

#[test]
fn a_text_without_its_style_is_invalid_in_schema_6() {
    let missing = r#"{"schema_version": 6, "id": "a", "elements": [
        {"id": "text1", "kind": "text", "x": 0, "y": 0, "markup": "x"}]}"#;
    assert!(parse_scene("a", missing).is_err());
}
