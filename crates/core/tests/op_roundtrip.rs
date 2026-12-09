//! Any sequence of ops, followed by its inverses, restores the document exactly.
//! Set `PROPTEST_CASES=10000` for the full SC-002 run.

use fairyflow_core::expr::Expr;
use fairyflow_core::format::write_scene;
use fairyflow_core::path_end::{Head, HeadStyle, PathEnd, straight_body};
use fairyflow_core::{
    Code, Color, Component, Coord, Document, Ease, Element, ElementId, ElementKind, Ellipse, Group,
    History, Image, Key, Lifetime, Op, Param, Placement, Port, PortAt, PropKey, Property, Ratio,
    Rect, Scene, SceneId, Segment, SegmentId, Settings, Stroke, Text, Transaction, Transform,
    Value, ValueType, VarType, VarValue, Variable,
};
use fairyflow_core::{ConstValue, NumberRef, Style, StyleProps, Theme};
use fairyflow_core::{Node, Path, Shape};
use proptest::prelude::*;
use serde_json::json;
use std::sync::Arc;

fn rect_kind(w: i32) -> ElementKind {
    ElementKind::Rect(Rect::new(
        (Coord::from_hundredths(w), Coord::from_pixels(10)),
        Color::from_rgba8(1, 2, 3, 255),
        None,
        Coord::ZERO,
    ))
}

fn at(x: i32, y: i32) -> Placement {
    Placement::at(Coord::from_hundredths(x), Coord::from_hundredths(y))
}

fn rect_element(number: u64, x: i32, y: i32) -> Element {
    Element::new(ElementId::new("rect", number), at(x, y), rect_kind(1000))
}

fn stroke() -> Stroke {
    Stroke::solid(Color::from_rgba8(1, 1, 1, 255), Coord::from_pixels(1))
}

/// A two-node shape: a path's own, or an arrow body's when `bend` is zero.
fn shape(bend: i32) -> Shape {
    let end = Coord::from_pixels(1000);
    Shape::new(
        vec![
            Node::new(
                (Coord::ZERO, Coord::ZERO),
                None,
                Some((Coord::from_pixels(300), Coord::from_hundredths(bend))),
                false,
            ),
            Node::corner(end, Coord::ZERO),
        ],
        false,
    )
}

fn path_kind(bend: i32, closed: bool) -> ElementKind {
    let shape = shape(bend);
    ElementKind::Path(Path::new(
        Shape::new(shape.nodes().to_vec(), closed),
        Some(Color::from_rgba8(9, 9, 9, 255).into()),
        Some(stroke()),
    ))
}

fn arrow_kind(end: (i32, i32), bend: i32, head: HeadStyle) -> ElementKind {
    ElementKind::Path(Path::arrow(
        PathEnd::at(Coord::from_hundredths(end.0), Coord::from_hundredths(end.1)),
        shape(bend),
        stroke(),
        Head::none(),
        Head {
            style: head,
            size: Coord::from_pixels(20),
        },
    ))
}

/// Any path with every combination of heads, pinned end, start gap, stroke and closing,
/// valid or not (feature 012).
fn any_path() -> impl Strategy<Value = ElementKind> {
    let head = (
        prop_oneof![
            Just(HeadStyle::None),
            Just(HeadStyle::Triangle),
            Just(HeadStyle::Chevron),
            Just(HeadStyle::Dot)
        ],
        prop_oneof![Just(20i32), Just(0), Just(35)],
    )
        .prop_map(|(style, size)| Head {
            style,
            size: Coord::from_pixels(size),
        });
    let end = prop_oneof![
        Just(None),
        (any::<i16>(), any::<i16>()).prop_map(|(x, y)| Some(PathEnd::at(
            Coord::from_hundredths(i32::from(x)),
            Coord::from_hundredths(i32::from(y))
        ))),
    ];
    (
        -5000i32..5000,
        any::<bool>(),
        any::<bool>(),
        head.clone(),
        head,
        end,
    )
        .prop_map(|(bend, closed, stroked, start, end_head, end)| {
            let shape = shape(bend);
            ElementKind::Path(
                Path::new(
                    Shape::new(shape.nodes().to_vec(), closed),
                    None,
                    stroked.then(stroke),
                )
                .with_heads(start, end_head)
                .with_end(end),
            )
        })
}

fn group_kind() -> ElementKind {
    ElementKind::Group(Group::default())
}

fn column_kind() -> ElementKind {
    ElementKind::Group(fairyflow_core::Group::run(
        fairyflow_core::Direction::Row,
        fairyflow_core::Ratio::from_ten_thousandths(5000),
        Coord::from_pixels(4),
        true,
    ))
}

/// A tree with a group and a row at the top level and a group inside a group.
fn nested_elements() -> Vec<Element> {
    let mut elements: Vec<Element> = (0..4).map(|i| rect_element(i, 100, 100)).collect();
    elements.push(
        Element::new(ElementId::new("group", 1), at(0, 0), group_kind()).with_children(vec![
            rect_element(10, 1, 1),
            Element::new(ElementId::new("group", 2), at(5, 5), group_kind())
                .with_children(vec![rect_element(11, 2, 2)]),
        ]),
    );
    elements.push(
        Element::new(ElementId::new("row", 1), at(0, 0), column_kind())
            .with_children(vec![rect_element(12, 0, 0)]),
    );
    elements.push(Element::new(
        ElementId::new("path", 11),
        at(0, 0),
        arrow_kind((10_000, 5_000), 0, HeadStyle::Triangle),
    ));
    elements.push(Element::new(
        ElementId::new("path", 1),
        at(50, 50),
        path_kind(4000, true),
    ));
    elements.push(component_element());
    elements
}

/// A component with two stored children, two parameters and a port.
fn component_element() -> Element {
    let mut component = Component::new("stack", Coord::from_pixels(200), Coord::from_pixels(100));
    component.params = vec![
        Param::constant(
            "gap",
            VarType::Number,
            Value::Number(Ratio::from_ten_thousandths(100_000)),
        ),
        Param::list("items", VarType::Str, vec![Value::Str("a".to_string())]),
    ];
    component.ports = vec![Port {
        name: "input".to_string(),
        at: PortAt::Point {
            at: (Coord::from_pixels(0), Coord::from_pixels(50)),
        },
    }];
    Element::new(
        ElementId::new("component", 1),
        at(10, 10),
        ElementKind::Component(component),
    )
    .with_name("stack1")
    .with_children(vec![
        rect_element(30, 0, 0).with_name("cell0"),
        rect_element(31, 20, 0).with_name("cell1"),
    ])
}

/// Output a generator might give: one to three cells, some of which keep an ID.
fn any_component_output() -> impl Strategy<Value = (Vec<Element>, Vec<Port>)> {
    (1u64..4, any::<bool>()).prop_map(|(count, port)| {
        let children = (0..count)
            .map(|i| rect_element(30 + i, 20 * i as i32, 0).with_name(format!("cell{i}")))
            .collect();
        let ports = if port {
            vec![Port {
                name: "input".to_string(),
                at: PortAt::Anchor {
                    child: vec!["cell0".to_string()],
                    anchor: fairyflow_core::Anchor::Left,
                },
            }]
        } else {
            vec![]
        };
        (children, ports)
    })
}

fn any_element_id() -> impl Strategy<Value = ElementId> + Clone {
    prop_oneof![
        (0u64..8).prop_map(|n| ElementId::new("rect", n)),
        (10u64..13).prop_map(|n| ElementId::new("rect", n)),
        (1u64..3).prop_map(|n| ElementId::new("group", n)),
        Just(ElementId::new("row", 1)),
        Just(ElementId::new("path", 11)),
        Just(ElementId::new("path", 1)),
        Just(ElementId::new("component", 1)),
        (30u64..32).prop_map(|n| ElementId::new("rect", n)),
    ]
}

fn any_parent() -> impl Strategy<Value = Option<ElementId>> {
    prop_oneof![
        Just(None),
        (1u64..3).prop_map(|n| Some(ElementId::new("group", n))),
        Just(Some(ElementId::new("row", 1))),
        Just(Some(ElementId::new("rect", 1))),
        Just(Some(ElementId::new("component", 1))),
    ]
}

fn any_placement() -> impl Strategy<Value = Placement> {
    prop_oneof![
        (any::<i32>(), any::<i32>()).prop_map(|(x, y)| at(x, y)),
        Just(Placement::Auto { align: None }),
        (-1i32..12000, any::<i16>()).prop_map(|(x, y)| Placement::Auto {
            align: Some((
                Ratio::from_ten_thousandths(x),
                Ratio::from_ten_thousandths(i32::from(y)),
            )),
        }),
    ]
}

/// The project colors of the base document; `nosuch` is never defined, so ops using it are refused.
fn palette() -> Vec<(String, ConstValue)> {
    let color = |r, g, b| ConstValue::Color(Color::from_rgba8(r, g, b, 255));
    vec![
        ("accent".to_string(), color(255, 165, 0)),
        ("muted".to_string(), color(168, 164, 200)),
    ]
}

/// A valid gradient fill in its wire form (feature 033): 1–4 stops at sorted positions, some
/// equal, colors literal or constants, a few angles.
fn any_gradient_json() -> impl Strategy<Value = serde_json::Value> + Clone {
    let position = proptest::sample::select(vec![0.0f64, 0.25, 0.3, 0.5, 1.0]);
    let color = prop_oneof![
        any::<u8>().prop_map(|v| format!("#{v:02x}8000ff")),
        Just("accent".to_string()),
        Just("muted".to_string()),
    ];
    let angle = proptest::sample::select(vec![0, 90, 135, 450]);
    (prop::collection::vec((position, color), 1..5), angle).prop_map(|(mut stops, angle)| {
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        let stops: Vec<_> = stops.into_iter().map(|(p, c)| json!([p, c])).collect();
        json!({"linear": {"angle": angle, "stops": stops}})
    })
}

/// A few properties set to literal values that are valid, whatever kind they are set on.
fn any_own() -> impl Strategy<Value = StyleProps> {
    let property = prop_oneof![
        Just(("fill", json!("none"))),
        any::<u8>().prop_map(|v| ("fill", json!(format!("#{v:02x}0000ff")))),
        Just(("fill", json!("accent"))),
        // About a third of fills are gradients.
        any_gradient_json().prop_map(|g| ("fill", g)),
        any_gradient_json().prop_map(|g| ("fill", g)),
        Just(("stroke_color", json!("muted"))),
        Just(("stroke_color", json!("nosuch"))),
        (0u32..9).prop_map(|w| ("stroke_width", json!(w))),
        prop::collection::vec(0u32..20, 0..3).prop_map(|d| ("dash", json!(d))),
        (0u32..9).prop_map(|v| ("dash_offset", json!(v))),
        Just(("line_cap", json!("round"))),
        (0u32..9).prop_map(|v| ("corner_radius", json!(v))),
        Just(("end_head", json!("dot"))),
        (1u32..30).prop_map(|v| ("start_head_size", json!(v))),
        Just(("font", json!("DejaVu Sans"))),
        (1u32..90).prop_map(|v| ("size", json!(v))),
        Just(("weight", json!("bold"))),
        any::<bool>().prop_map(|v| ("italic", json!(v))),
        Just(("color", json!("accent"))),
        Just(("theme", json!("InspiredGitHub"))),
    ];
    prop::collection::vec(property, 0..3).prop_map(|properties| {
        let mut own = StyleProps::default();
        for (member, value) in properties {
            own.set(member, value).unwrap();
        }
        own
    })
}

fn any_style_name() -> impl Strategy<Value = Option<String>> {
    proptest::option::of(
        proptest::sample::select(vec!["shape", "line", "arrow", "hot", "cool", "nosuch"])
            .prop_map(str::to_string),
    )
}

/// The built-in styles, some of them changed, and up to two more with bases that may form a
/// cycle or name nothing.
fn any_styles() -> impl Strategy<Value = Vec<(String, Style)>> {
    let extra =
        (any_style_name(), any_own(), any::<bool>()).prop_map(|(base, mut props, named)| {
            if named {
                props.stroke_width = Some(NumberRef::Named("thick".to_string()));
            }
            Style { base, props }
        });
    (any_own(), prop::collection::vec(extra, 0..3)).prop_map(|(shape, extra)| {
        let mut styles = fairyflow_core::style::theme_styles(Theme::Dark);
        styles[0].1.props = shape.merge_over(&styles[0].1.props);
        styles.extend(["hot", "cool"].map(str::to_string).into_iter().zip(extra));
        styles
    })
}

fn any_color_ref() -> impl Strategy<Value = fairyflow_core::ColorRef> + Clone {
    prop_oneof![
        any::<u8>().prop_map(|v| fairyflow_core::ColorRef::from(Color::from_rgba8(v, 0, 0, 255))),
        Just(fairyflow_core::ColorRef::Named("accent".to_string())),
        Just(fairyflow_core::ColorRef::Named("muted".to_string())),
        Just(fairyflow_core::ColorRef::Named("nosuch".to_string())),
    ]
}

/// Complete text styles, valid or not (feature 015).
fn any_text_style() -> impl Strategy<Value = fairyflow_core::TextStyle> {
    (
        prop_oneof![Just("sans-serif"), Just("DejaVu Sans"), Just(" ")],
        prop_oneof![Just(-100i32), Just(50), Just(4800)],
        prop_oneof![Just(0u16), Just(1), Just(400), Just(1000), Just(1001)],
        any::<bool>(),
        any_color_ref(),
    )
        .prop_map(
            |(font, size, weight, italic, color)| fairyflow_core::TextStyle {
                font: font.to_string(),
                size: Coord::from_hundredths(size),
                weight,
                italic,
                color,
            },
        )
}

fn any_lengths() -> impl Strategy<Value = Vec<Coord>> {
    prop::collection::vec((0i32..5000).prop_map(Coord::from_hundredths), 0..=6)
}

/// A kind from `plain_kind`, whose stroke, if it has one, is sometimes dashed, offset and
/// capped (feature 027).
fn any_kind() -> impl Strategy<Value = ElementKind> {
    let dressing = (
        any_lengths(),
        prop_oneof![Just(0i32), -5000i32..5000],
        proptest::sample::select(fairyflow_core::LineCap::ALL.to_vec()),
    );
    (plain_kind(), proptest::option::of(dressing)).prop_map(|(kind, dressing)| {
        let dressed =
            dressing
                .zip(kind.stroke().cloned())
                .and_then(|((dash, offset, line_cap), stroke)| {
                    kind.with_stroke(Some(Stroke {
                        dash,
                        dash_offset: Coord::from_hundredths(offset),
                        line_cap,
                        ..stroke
                    }))
                });
        dressed.unwrap_or(kind)
    })
}

/// A `dash` track (empty patterns included) or a `dash_offset` track.
fn any_dash_track() -> impl Strategy<Value = (Property, Vec<Key>)> {
    let lengths = any_lengths().prop_map(|lengths| Value::Dash(lengths.into()));
    let offset = (-50_000i32..50_000).prop_map(|v| Value::Number(Ratio::from_ten_thousandths(v)));
    let keys = |value: BoxedStrategy<Value>| {
        prop::collection::vec((1u64..3, 0u32..2000, value), 0..4).prop_map(|mut keys| {
            keys.sort_by_key(|(segment, at, _)| (*segment, *at));
            keys.dedup_by_key(|(segment, at, _)| (*segment, *at));
            keys.into_iter()
                .map(|(segment, at, v)| Key {
                    seg: SegmentId::new(segment),
                    at,
                    v,
                    ease: Ease::Linear,
                })
                .collect::<Vec<_>>()
        })
    };
    prop_oneof![
        keys(lengths.boxed()).prop_map(|track| (Property::Dash, track)),
        keys(offset.boxed()).prop_map(|track| (Property::DashOffset, track)),
    ]
}

fn plain_kind() -> impl Strategy<Value = ElementKind> {
    let stroke = Stroke::solid(Color::from_rgba8(1, 1, 1, 255), Coord::from_pixels(1));
    prop_oneof![
        (-3i32..500).prop_map(rect_kind),
        (-3i32..500).prop_map(|w| ElementKind::Ellipse(Ellipse::new(
            (Coord::from_hundredths(w), Coord::from_pixels(5)),
            None,
            None,
        ))),
        any::<i16>().prop_map(move |dx| ElementKind::Path(Path::line(
            (Coord::from_hundredths(i32::from(dx)), Coord::ZERO),
            stroke.clone(),
        ))),
        (
            prop_oneof![
                Just("«t:ok»"),
                Just("a < b"),
                Just(""),
                Just("<text color='accent'>x</text>"),
                Just("<text color='nosuch'>x</text>")
            ],
            any_text_style(),
            any::<bool>()
        )
            .prop_map(|(m, style, rich)| ElementKind::Text(Text::new(m, style).with_rich(rich))),
        (
            prop_oneof![
                Just("fn «t:x»"),
                Just("«bad"),
                Just("fn <text weight='800'>x</text>"),
                Just("a <text")
            ],
            prop_oneof![Just("base16-ocean.dark"), Just("")],
            any_text_style(),
            any::<bool>()
        )
            .prop_map(|(m, theme, style, rich)| ElementKind::Code(
                Code::new(m, "rust", theme, style).with_rich(rich)
            )),
        any_color_ref().prop_map(|fill| ElementKind::Rect(Rect::new(
            (Coord::from_pixels(5), Coord::from_pixels(5)),
            fill,
            None,
            Coord::ZERO,
        ))),
        // Core does not typeset, so any source must round-trip (feature 031, FR-030).
        (
            prop_oneof![
                Just(String::new()),
                Just("x^2 + sqrt(y)".to_string()),
                Just("a \\ \"b\" {c}\n&= \u{3b1}$".to_string()),
                any::<String>(),
            ],
            any_text_style()
        )
            .prop_map(
                |(source, style)| ElementKind::Math(fairyflow_core::Math::new(source, style))
            ),
        Just(ElementKind::Image(Image::new("a.png", None, None))),
        any::<bool>().prop_map(|stretch| ElementKind::Image(
            Image::new(
                "a.png",
                Some(Coord::from_pixels(40)),
                Some(Coord::from_pixels(30))
            )
            .with_stretch(stretch)
        )),
        Just(group_kind()),
        Just(column_kind()),
        any_group(),
        (-5000i32..5000, any::<bool>()).prop_map(|(bend, closed)| path_kind(bend, closed)),
        any_path(),
        Just(ElementKind::Rect(Rect::new(
            (Coord::from_pixels(5), Coord::from_pixels(5)),
            None::<fairyflow_core::Paint>,
            None,
            Coord::ZERO,
        ))),
        (
            prop_oneof![Just(0i32), Just(-2500), Just(7)],
            prop_oneof![
                Just(HeadStyle::None),
                Just(HeadStyle::Triangle),
                Just(HeadStyle::Chevron),
                Just(HeadStyle::Dot)
            ],
            (any::<i16>(), any::<i16>()),
        )
            .prop_map(|(bend, head, (x, y))| arrow_kind(
                (i32::from(x), i32::from(y)),
                bend,
                head
            )),
    ]
}

/// Groups with every combination of direction, alignment, size and padding, valid or not.
fn any_group() -> impl Strategy<Value = ElementKind> {
    let direction = prop_oneof![
        Just(None),
        Just(Some(fairyflow_core::Direction::Row)),
        Just(Some(fairyflow_core::Direction::Column)),
    ];
    let length = prop_oneof![
        Just(None),
        (-100i32..90000).prop_map(|v| Some(Coord::from_hundredths(v))),
    ];
    (
        direction,
        -1i32..10001,
        length.clone(),
        length,
        -100i32..5000,
        -1i32..3000,
        any::<bool>(),
        // Zoom (feature 036): sometimes 0 or less, which is refused.
        prop_oneof![Just(10_000i32), -1i32..40_000],
        prop_oneof![
            Just(None),
            (-5000i32..5000, -5000i32..5000).prop_map(|(x, y)| Some((
                Coord::from_hundredths(x * 10),
                Coord::from_hundredths(y * 10)
            ))),
        ],
        any::<bool>(),
    )
        .prop_map(
            |(direction, align, w, h, padding, gap, reserve, zoom, focus, zoom_clip)| {
                let mut group = Group::default()
                    .with_direction(direction)
                    .with_align((
                        Ratio::from_ten_thousandths(align),
                        Ratio::from_ten_thousandths(5000),
                    ))
                    .with_size(w, h)
                    .with_padding(Coord::from_hundredths(padding));
                if let Some(direction) = direction {
                    let cross = group.cross_align();
                    group = Group::run(direction, cross, Coord::from_hundredths(gap), reserve)
                        .with_align(group.align())
                        .with_size(w, h)
                        .with_padding(Coord::from_hundredths(padding));
                }
                ElementKind::Group(
                    group
                        .with_zoom(Ratio::from_ten_thousandths(zoom))
                        .with_focus(focus)
                        .with_zoom_clip(zoom_clip),
                )
            },
        )
}

fn any_transform() -> impl Strategy<Value = Transform> {
    // Clips may be out of range now and then, and opposite sides may add up to 1 or more.
    let clip = || prop_oneof![Just(0i32), 0i32..=10_000, Just(-1), Just(10_001)];
    (
        -1i32..3,
        -1i32..11000,
        any::<i16>(),
        (clip(), clip(), clip(), clip()),
    )
        .prop_map(|(s, o, r, (left, top, right, bottom))| {
            Transform::new(
                Ratio::from_ten_thousandths(s * 5000),
                Ratio::ONE,
                Coord::from_hundredths(i32::from(r)),
                Ratio::from_ten_thousandths(o),
            )
            .with_clip(
                Ratio::from_ten_thousandths(left),
                Ratio::from_ten_thousandths(top),
                Ratio::from_ten_thousandths(right),
                Ratio::from_ten_thousandths(bottom),
            )
        })
}

fn any_cue() -> impl Strategy<Value = Option<String>> {
    prop_oneof![
        Just(None),
        Just(Some("reveal".to_string())),
        Just(Some("bad name".to_string())),
    ]
}

fn any_segment() -> impl Strategy<Value = Option<SegmentId>> {
    prop_oneof![Just(None), (1u64..5).prop_map(|n| Some(SegmentId::new(n)))]
}

fn any_lifetime() -> impl Strategy<Value = Lifetime> {
    (any_segment(), any_segment()).prop_map(|(from, to)| Lifetime { from, to })
}

fn any_property() -> impl Strategy<Value = Property> {
    (0usize..Property::ALL.len()).prop_map(|i| Property::ALL[i])
}

fn any_track() -> impl Strategy<Value = Vec<Key>> {
    let value = prop_oneof![
        (0i32..10000).prop_map(|v| Value::Number(Ratio::from_ten_thousandths(v))),
        any_color_ref().prop_map(Value::Color),
        any_gradient_json()
            .prop_map(|g| Value::Linear(Arc::new(serde_json::from_value(g).unwrap()))),
        prop_oneof![Just(0i32), Just(-3000), Just(1500)]
            .prop_map(|b| Value::Shape(Arc::new(shape(b)))),
        Just(Value::Shape(Arc::new(
            straight_body().subdivide(0, 0.5).unwrap()
        ))),
        // A focus point (feature 036).
        (-5000i32..5000, -5000i32..5000).prop_map(|(x, y)| Value::Point(
            Coord::from_hundredths(x * 10),
            Coord::from_hundredths(y * 10)
        )),
    ];
    prop::collection::vec((1u64..4, 0u32..2000, value), 0..4).prop_map(|keys| {
        keys.into_iter()
            .map(|(segment, at, v)| Key {
                seg: SegmentId::new(segment),
                at,
                v,
                ease: Ease::Linear,
            })
            .collect()
    })
}

fn scene_id(n: u8) -> SceneId {
    SceneId::parse(&format!("s{}", n % 4)).unwrap()
}

fn base_document() -> Document {
    let scenes = (0..3u8)
        .map(|n| {
            Scene::new(scene_id(n), format!("name{n}"), nested_elements()).with_segments(vec![
                Segment::new(SegmentId::new(1), Some("first".to_string())),
                Segment::new(SegmentId::new(2), None),
            ])
        })
        .collect();
    let settings = Settings {
        constants: palette(),
        ..Settings::default()
    };
    Document::new(settings, scenes).unwrap()
}

const PROP_KEYS: [PropKey; 25] = [
    PropKey::X,
    PropKey::Y,
    PropKey::ScaleX,
    PropKey::ScaleY,
    PropKey::Rotation,
    PropKey::Opacity,
    PropKey::Fill,
    PropKey::StrokeColor,
    PropKey::StrokeWidth,
    PropKey::EndX,
    PropKey::EndY,
    PropKey::W,
    PropKey::H,
    PropKey::AlignX,
    PropKey::AlignY,
    PropKey::Gap,
    PropKey::Padding,
    PropKey::Pos,
    PropKey::End,
    PropKey::Pivot,
    PropKey::DashOffset,
    PropKey::ClipLeft,
    PropKey::ClipTop,
    PropKey::ClipRight,
    PropKey::ClipBottom,
];

/// Expressions that parse for a key of the given type. Some read each other, so a few
/// combinations close a cycle and are refused, which the property must survive too.
fn any_expression(key: PropKey) -> BoxedStrategy<Expr> {
    let (texts, fallback): (Vec<&'static str>, Value) = match key.value_type() {
        ValueType::Number => (
            vec![
                "10",
                "rect1.x + 10",
                "rect2.w / 2",
                "group1.w * 0.5",
                "rect3.x + rect3.y",
                "rect1.y",
                "rect2.x",
                "if(rect1.x > 5, 1, 2)",
            ],
            Value::Number(Ratio::from_ten_thousandths(120_000)),
        ),
        ValueType::Color => (
            vec!["#f80", "mix(#000000, #ffffff, 0.5)", "rect1.fill", "accent"],
            Value::Color(Color::from_rgba8(1, 2, 3, 255).into()),
        ),
        ValueType::Point => (
            vec![
                "(10, 20)",
                "rect1.center",
                "rect1.top_left + (5, 5)",
                "rect2.pos",
            ],
            Value::Point(Coord::from_pixels(3), Coord::from_pixels(4)),
        ),
    };
    proptest::sample::select(texts)
        .prop_map(move |text| {
            Expr::parse(text, key)
                .expect("the listed expressions parse")
                .with_fallback(fallback.clone())
        })
        .boxed()
}

fn any_set_expression(
    scene: impl Strategy<Value = SceneId> + Clone + 'static,
) -> impl Strategy<Value = Op> {
    (
        scene,
        any_element_id(),
        0usize..PROP_KEYS.len(),
        any::<bool>(),
    )
        .prop_flat_map(|(scene, element, index, bound)| {
            let key = PROP_KEYS[index];
            let expr: BoxedStrategy<Option<Expr>> = if bound {
                any_expression(key).prop_map(Some).boxed()
            } else {
                Just(None).boxed()
            };
            expr.prop_map(move |expr| Op::SetExpression {
                scene: scene.clone(),
                element,
                key,
                expr,
            })
        })
}

fn number_keys() -> impl Strategy<Value = Vec<Key>> {
    prop::collection::vec((1u64..3, 0u32..2000, 0i32..100_000), 0..4).prop_map(|keys| {
        keys.into_iter()
            .map(|(segment, at, v)| Key {
                seg: SegmentId::new(segment),
                at,
                v: Value::Number(Ratio::from_ten_thousandths(v)),
                ease: Ease::Linear,
            })
            .collect()
    })
}

fn any_variable() -> impl Strategy<Value = Option<Variable>> {
    let number = Value::Number(Ratio::from_ten_thousandths(30_000));
    prop_oneof![
        Just(None),
        Just(Some(Variable::constant(VarType::Number, number.clone()))),
        Just(Some(Variable::constant(
            VarType::Point,
            Value::Point(Coord::from_pixels(1), Coord::from_pixels(2)),
        ))),
        Just(Some(Variable::constant(VarType::Bool, Value::Bool(true)))),
        Just(Some(Variable::constant(
            VarType::Str,
            Value::Str("hello".to_string())
        ))),
        number_keys().prop_map(|keys| Some(Variable {
            ty: VarType::Number,
            value: VarValue::Keys(keys),
        })),
        proptest::sample::select(vec!["rect1.x * 2", "speed + 1", "group1.w", "v / 2"]).prop_map(
            move |text| {
                Some(Variable {
                    ty: VarType::Number,
                    value: VarValue::Expr(
                        Expr::parse_for_variable(text, number.clone()).expect("parses"),
                    ),
                })
            }
        ),
    ]
}

fn any_var_owner() -> impl Strategy<Value = Option<ElementId>> {
    prop_oneof![
        Just(None),
        Just(Some(ElementId::new("group", 1))),
        Just(Some(ElementId::new("group", 2))),
        Just(Some(ElementId::new("rect", 1))),
    ]
}

fn any_var_name() -> impl Strategy<Value = String> {
    proptest::sample::select(vec!["v", "speed", "rect1", "x"]).prop_map(str::to_string)
}

/// Output values of every type an output can hold, sorted by name as stored ones are.
fn any_output_values() -> impl Strategy<Value = Vec<fairyflow_core::OutputValue>> {
    use fairyflow_core::{OutputValue, Ratio, Value};
    let value = prop_oneof![
        (-1000i32..1000).prop_map(|n| Value::Number(Ratio::from_f64(f64::from(n) / 4.0).unwrap())),
        any::<bool>().prop_map(Value::Bool),
        prop_oneof![Just("a b"), Just("|+>"), Just("")].prop_map(|s| Value::Str(s.to_string())),
    ];
    proptest::collection::btree_map(
        prop_oneof![Just("theta"), Just("phi"), Just("label"), Just("on_axis")],
        value,
        0..4,
    )
    .prop_map(|map| {
        map.into_iter()
            .map(|(name, value)| OutputValue::new(name, value))
            .collect()
    })
}

fn any_op() -> impl Strategy<Value = Op> {
    let scene = any::<u8>().prop_map(scene_id);
    let element = any_element_id();
    let name = prop_oneof![
        Just("title".to_string()),
        Just("rect1".to_string()),
        Just("class".to_string()),
        Just("x".to_string()),
    ];
    let scene_name = prop_oneof![
        Just("name0".to_string()),
        Just("other".to_string()),
        Just("bad name".to_string()),
    ];
    prop_oneof![
        (
            scene.clone(),
            any_component_output(),
            any::<bool>(),
            any_output_values()
        )
            .prop_map(|(scene, (children, ports), baked, outputs)| {
                Op::SetComponentOutput {
                    scene,
                    id: ElementId::new("component", 1),
                    children,
                    ports,
                    outputs,
                    bake: baked.then(fairyflow_core::component::ComponentBake::default),
                }
            }),
        (
            scene.clone(),
            any_parent(),
            0usize..8,
            0u64..8,
            any_placement(),
            any_kind()
        )
            .prop_map(|(scene, parent, index, n, placement, kind)| {
                Op::InsertElement {
                    scene,
                    parent,
                    index,
                    element: Element::new(ElementId::new("rect", n), placement, kind),
                }
            }),
        (scene.clone(), element.clone()).prop_map(|(scene, id)| Op::RemoveElement { scene, id }),
        (scene.clone(), element.clone(), any_parent(), 0usize..4).prop_map(
            |(scene, id, parent, index)| Op::ReparentElement {
                scene,
                id,
                parent,
                index,
            }
        ),
        (scene.clone(), element.clone(), any_placement()).prop_map(|(scene, id, placement)| {
            Op::SetPlacement {
                scene,
                id,
                placement,
            }
        }),
        (scene.clone(), element.clone(), any_kind())
            .prop_map(|(scene, id, kind)| Op::SetElementKind { scene, id, kind }),
        (scene.clone(), element.clone(), any_transform()).prop_map(|(scene, id, transform)| {
            Op::SetTransform {
                scene,
                id,
                transform,
            }
        }),
        (scene.clone(), element.clone(), any_lifetime()).prop_map(|(scene, id, lifetime)| {
            Op::SetLifetime {
                scene,
                id,
                lifetime,
            }
        }),
        (scene.clone(), element.clone(), any_property(), any_track()).prop_map(
            |(scene, id, property, track)| Op::SetTrack {
                scene,
                id,
                property,
                track,
            }
        ),
        (scene.clone(), element.clone(), any_dash_track()).prop_map(
            |(scene, id, (property, track))| Op::SetTrack {
                scene,
                id,
                property,
                track,
            }
        ),
        (scene.clone(), 0usize..4, 1u64..5, any_cue()).prop_map(|(scene, index, n, cue)| {
            Op::InsertSegment {
                scene,
                index,
                segment: Segment::new(SegmentId::new(n), cue),
            }
        }),
        (scene.clone(), 1u64..5).prop_map(|(scene, n)| Op::RemoveSegment {
            scene,
            id: SegmentId::new(n),
        }),
        // The slide camera (feature 036): any zoom, focus and tracks, valid or not.
        (
            scene.clone(),
            -100i32..40000,
            proptest::option::of((0i32..2000, 0i32..2000)),
            any_track(),
            any_track()
        )
            .prop_map(|(scene, zoom, focus, zooms, focuses)| Op::SetSceneCamera {
                scene,
                camera: fairyflow_core::SceneCamera {
                    zoom: Ratio::from_ten_thousandths(zoom),
                    focus: focus.map(|(x, y)| (Coord::from_pixels(x), Coord::from_pixels(y))),
                    tracks: [(Property::Zoom, zooms), (Property::Focus, focuses)]
                        .into_iter()
                        .filter(|(_, keys)| !keys.is_empty())
                        .collect(),
                    exprs: Default::default(),
                },
            }),
        (scene.clone(), 1u64..5, proptest::option::of(0u32..5000)).prop_map(
            |(scene, n, min_ms)| {
                Op::SetSegmentLength {
                    scene,
                    id: SegmentId::new(n),
                    min_ms,
                }
            }
        ),
        (scene.clone(), 1u64..5, any_cue()).prop_map(|(scene, n, name)| Op::RenameCue {
            scene,
            id: SegmentId::new(n),
            name,
        }),
        (scene.clone(), element, name).prop_map(|(scene, id, name)| Op::RenameElement {
            scene,
            id,
            name: Some(name)
        }),
        any_set_expression(scene.clone()),
        (
            scene.clone(),
            any_var_owner(),
            any_var_name(),
            any_variable()
        )
            .prop_map(|(scene, owner, name, var)| Op::SetVariable {
                scene,
                owner,
                name,
                var,
            }),
        (
            scene.clone(),
            any_var_owner(),
            any_var_name(),
            number_keys()
        )
            .prop_map(|(scene, owner, name, track)| Op::SetVariableTrack {
                scene,
                owner,
                name,
                track,
            }),
        (0usize..5, any::<u8>()).prop_map(|(index, n)| Op::InsertScene {
            index,
            scene: Scene::new(
                SceneId::parse(&format!("n{}", n % 3)).unwrap(),
                format!("new{}", n % 3),
                vec![rect_element(1, 0, 0)],
            ),
        }),
        scene.clone().prop_map(|id| Op::RemoveScene { id }),
        (scene.clone(), 0usize..5).prop_map(|(id, index)| Op::MoveScene { id, index }),
        (scene.clone(), scene_name).prop_map(|(id, name)| Op::RenameScene { id, name }),
        (scene.clone(), proptest::option::of(any::<u8>())).prop_map(|(id, shade)| {
            Op::SetSceneBackground {
                id,
                background: shade.map(|v| Color::from_rgba8(v, v, v, 255).into()),
            }
        }),
        (any::<u8>(), any::<i32>()).prop_map(|(n, x)| Op::ReplaceScene {
            scene: Scene::new(
                scene_id(n),
                format!("name{}", n % 4),
                vec![rect_element(9, x, 9)],
            ),
        }),
        (scene.clone(), any_element_id(), any_style_name(), any_own()).prop_map(
            |(scene, id, style, own)| Op::SetElementStyle {
                scene,
                id,
                style,
                own,
            }
        ),
        (
            1u32..5000,
            0u8..3,
            0usize..3,
            any_styles(),
            proptest::option::of(1u32..9)
        )
            .prop_map(|(w, e, kept, styles, thick)| Op::SetProjectSettings {
                settings: Settings {
                    resolution: (w, 1080),
                    fonts: fairyflow_core::FontSettings {
                        paths: vec![format!("/fonts/{w}")],
                        aliases: [("monospace".to_string(), format!("Mono {w}"))].into(),
                    },
                    // Dropping a color still in use is refused, which the inverse must survive.
                    constants: palette()
                        .into_iter()
                        .take(kept)
                        .chain((0..e).map(|i| (format!("const{i}"), ConstValue::Bool(i == 0))))
                        .chain(thick.map(|t| {
                            let t = Ratio::from_f64(f64::from(t)).unwrap();
                            ("thick".to_string(), ConstValue::Number(t))
                        }))
                        .collect(),
                    editors: (0..e)
                        .map(|i| (format!("ext{i}"), vec![format!("program{w}")]))
                        .collect(),
                    styles,
                    ..Settings::default()
                },
            }),
    ]
}

fn serialized(document: &Document) -> Vec<String> {
    document.scenes().iter().map(write_scene).collect()
}

proptest! {
    #[test]
    fn op_roundtrip_inverses_restore_the_document(ops in prop::collection::vec(any_op(), 1..30)) {
        let mut document = base_document();
        let original = document.clone();
        let original_text = serialized(&document);
        let mut inverses = Vec::new();
        for op in ops {
            let before = document.clone();
            match document.apply(op) {
                Ok(inverse) => inverses.push(inverse),
                Err(_) => prop_assert_eq!(&document, &before, "a failed op changed the document"),
            }
        }
        for inverse in inverses.into_iter().rev() {
            document.revert(inverse).unwrap();
        }
        prop_assert_eq!(&document, &original);
        prop_assert_eq!(serialized(&document), original_text);
    }

    #[test]
    fn op_roundtrip_through_history(batches in prop::collection::vec(
        prop::collection::vec(any_op(), 1..4), 1..12)
    ) {
        let mut document = base_document();
        let original = document.clone();
        let mut history = History::new();
        let mut commits = 0;
        for ops in batches {
            let before = document.clone();
            match history.commit(&mut document, Transaction::new(ops)) {
                Ok(()) => commits += 1,
                Err(_) => prop_assert_eq!(&document, &before, "a failed transaction left changes"),
            }
        }
        let finished = document.clone();
        for _ in 0..commits {
            history.undo(&mut document).unwrap().unwrap();
        }
        prop_assert_eq!(&document, &original);
        prop_assert!(!history.can_undo());
        for _ in 0..commits {
            history.redo(&mut document).unwrap().unwrap();
        }
        prop_assert_eq!(&document, &finished);
    }
}

/// A scene whose two rects have opacity and x tracks over three segments.
fn keyed_document(keys: &[(u64, u32)]) -> Document {
    let track = |scale: f64| -> Vec<Key> {
        let mut keys: Vec<(u64, u32)> = keys.to_vec();
        keys.sort();
        keys.dedup();
        keys.into_iter()
            .map(|(segment, at)| Key {
                seg: SegmentId::new(segment),
                at,
                v: Value::Number(Ratio::from_f64((f64::from(at) * scale) % 1.0).unwrap()),
                ease: Ease::Linear,
            })
            .collect()
    };
    let elements = vec![
        rect_element(1, 0, 0)
            .with_track(Property::Opacity, track(0.001))
            .with_track(Property::X, track(0.002)),
        rect_element(2, 0, 0).with_track(Property::Opacity, track(0.003)),
    ];
    let scene = Scene::new(scene_id(0), "keys".to_string(), elements).with_segments(vec![
        Segment::new(SegmentId::new(1), Some("a".to_string())),
        Segment::new(SegmentId::new(2), Some("b".to_string())),
        Segment::new(SegmentId::new(3), None),
    ]);
    Document::new(Settings::default(), vec![scene]).unwrap()
}

fn any_key_edit() -> impl Strategy<Value = fairyflow_core::KeyEdit> {
    use fairyflow_core::KeyEdit;
    prop_oneof![
        (-2000i64..2000).prop_map(|by_ms| KeyEdit::Shift { by_ms }),
        (0.25f64..4.0, 0u32..1500)
            .prop_map(|(factor, about_ms)| KeyEdit::Stretch { factor, about_ms }),
        prop_oneof![
            Just(Ease::Linear),
            Just(Ease::EaseIn),
            Just(Ease::EaseOut),
            Just(Ease::EaseInOut),
            Just(Ease::Step)
        ]
        .prop_map(|ease| KeyEdit::Ease { ease }),
        Just(KeyEdit::Delete),
    ]
}

proptest! {
    /// Timeline edits become `SetTrack` ops whose inverses restore the scene, and
    /// whose tracks are always valid.
    #[test]
    fn key_edit_roundtrip_restores_the_scene(
        keys in prop::collection::vec((1u64..4, 0u32..1500), 1..6),
        chosen in prop::collection::vec((0usize..3, 0usize..6), 1..5),
        edit in any_key_edit(),
    ) {
        use fairyflow_core::KeyPick;
        let mut document = keyed_document(&keys);
        let original = document.clone();
        let scene = document.scene(&scene_id(0)).unwrap().clone();
        let tracks = [
            (ElementId::new("rect", 1), Property::Opacity),
            (ElementId::new("rect", 1), Property::X),
            (ElementId::new("rect", 2), Property::Opacity),
        ];
        let picks: Vec<KeyPick> = chosen
            .iter()
            .filter_map(|(track, index)| {
                let (id, property) = &tracks[*track];
                let keys = scene.element(id)?.track(*property)?;
                let key = keys.get(index % keys.len())?;
                Some(KeyPick { element: *id, property: *property, variable: None, segment: key.seg, at: key.at })
            })
            .collect();
        let Ok(result) = fairyflow_core::key_edit::apply(&scene, &[], &picks, &edit) else {
            return Ok(());
        };
        let mut inverses = Vec::new();
        for op in result.ops {
            inverses.push(document.apply(op).expect("key edits give valid tracks"));
        }
        for inverse in inverses.into_iter().rev() {
            document.apply(inverse).unwrap();
        }
        prop_assert_eq!(document, original);
    }
}
