//! Styles (feature 028): where each appearance property of an element comes from (FR-005), what
//! is drawn from it, and that every appearance edit is a change of the element's style link.

use fairyflow_core::edit::{MemberValue, SetContext, set_member};
use fairyflow_core::style::{self, ChainProblem};
use fairyflow_core::{
    Color, ColorRef, ConstValue, Coord, Document, Element, ElementId, ElementKind, Fill, Head,
    HeadStyle, NumberRef, Op, Path, Placement, Property, Ratio, Rect, Scene, SceneId, Settings,
    Shape, Style, StyleProps, Text, TextStyle,
};
use serde_json::{Value as Json, json};

fn props(values: &[(&str, Json)]) -> StyleProps {
    let mut props = StyleProps::default();
    for (member, value) in values {
        props.set(member, value.clone()).unwrap();
    }
    props
}

fn styled(base: Option<&str>, values: &[(&str, Json)]) -> Style {
    Style {
        base: base.map(str::to_string),
        props: props(values),
    }
}

/// Dark settings plus the given styles.
fn settings(styles: &[(&str, Style)]) -> Settings {
    let mut settings = Settings::default();
    for (name, style) in styles {
        match settings.styles.iter_mut().find(|(n, _)| n == name) {
            Some((_, old)) => *old = style.clone(),
            None => settings.styles.push((name.to_string(), style.clone())),
        }
    }
    settings
}

fn rect_kind() -> ElementKind {
    ElementKind::Rect(Rect::new(
        (Coord::from_pixels(10), Coord::from_pixels(10)),
        None::<fairyflow_core::Paint>,
        None,
        Coord::ZERO,
    ))
}

fn path_kind(closed: bool) -> ElementKind {
    let node = |x, y| fairyflow_core::Node::corner(Coord::from_pixels(x), Coord::from_pixels(y));
    let shape = Shape::new(vec![node(0, 0), node(100, 0), node(50, 80)], closed);
    ElementKind::Path(Path::new(shape, None::<fairyflow_core::Paint>, None))
}

fn text_kind() -> ElementKind {
    ElementKind::Text(Text::new("hi", TextStyle::default()))
}

fn linked(kind: ElementKind, style: Option<&str>, own: StyleProps) -> Element {
    Element::linked(
        ElementId::new(kind.id_prefix(), 1),
        Placement::at(Coord::ZERO, Coord::ZERO),
        kind,
        style.map(str::to_string),
        own,
    )
}

fn document(settings: Settings, element: Element) -> Document {
    let scene = Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), vec![element]);
    Document::new(settings, vec![scene]).unwrap()
}

fn drawn(settings: Settings, element: Element) -> ElementKind {
    document(settings, element).scenes()[0].elements()[0]
        .kind()
        .clone()
}

fn width(kind: &ElementKind) -> Option<i32> {
    kind.stroke().map(|s| s.width.hundredths() / 100)
}

#[test]
fn each_layer_overrides_the_ones_below_it() {
    let settings = settings(&[
        (
            "shape",
            styled(
                None,
                &[
                    ("stroke_width", json!(1)),
                    ("corner_radius", json!(1)),
                    ("dash_offset", json!(1)),
                    ("line_cap", json!("round")),
                ],
            ),
        ),
        (
            "base",
            styled(
                None,
                &[
                    ("stroke_width", json!(2)),
                    ("corner_radius", json!(2)),
                    ("dash_offset", json!(2)),
                ],
            ),
        ),
        (
            "top",
            styled(
                Some("base"),
                &[("stroke_width", json!(3)), ("corner_radius", json!(3))],
            ),
        ),
    ]);
    let own = props(&[("stroke_width", json!(4))]);
    let kind = rect_kind();
    let found = style::resolved_props(&settings, Some("top"), &own, &kind);
    let number = |n: i32| Some(NumberRef::Literal(Coord::from_pixels(n)));
    assert_eq!(found.stroke_width, number(4), "own");
    assert_eq!(found.corner_radius, number(3), "style");
    assert_eq!(found.dash_offset, number(2), "base");
    assert_eq!(
        found.line_cap,
        Some(fairyflow_core::LineCap::Round),
        "built-in"
    );
    assert_eq!(found.italic, Some(false), "the editor's built-in value");
}

#[test]
fn an_unknown_style_falls_back_to_the_built_in_style_of_the_kind() {
    let settings = settings(&[("shape", styled(None, &[("corner_radius", json!(7))]))]);
    let element = linked(rect_kind(), Some("gone"), StyleProps::default());
    let ElementKind::Rect(rect) = drawn(settings, element) else {
        panic!("a rect");
    };
    assert_eq!(rect.corner_radius(), Coord::from_pixels(7));
}

#[test]
fn a_cycle_stops_before_a_style_repeats() {
    let settings = settings(&[
        ("a", styled(Some("b"), &[("stroke_width", json!(5))])),
        (
            "b",
            styled(
                Some("a"),
                &[("stroke_width", json!(9)), ("corner_radius", json!(4))],
            ),
        ),
    ]);
    let (chain, problem) = style::chain(&settings, "a");
    assert_eq!(chain, ["a", "b"]);
    assert_eq!(
        problem,
        Some(ChainProblem::Cycle(
            ["a", "b", "a"].map(str::to_string).to_vec()
        ))
    );
    let kind = drawn(
        settings,
        linked(rect_kind(), Some("a"), StyleProps::default()),
    );
    assert_eq!(width(&kind), Some(5));
}

#[test]
fn an_unknown_base_continues_with_the_built_in_style() {
    let settings = settings(&[
        ("shape", styled(None, &[("corner_radius", json!(6))])),
        ("a", styled(Some("nowhere"), &[("stroke_width", json!(5))])),
    ]);
    assert_eq!(
        style::chain(&settings, "a"),
        (
            vec!["a".to_string()],
            Some(ChainProblem::Unknown("nowhere".to_string()))
        )
    );
    let ElementKind::Rect(rect) = drawn(
        settings,
        linked(rect_kind(), Some("a"), StyleProps::default()),
    ) else {
        panic!("a rect");
    };
    assert_eq!(rect.corner_radius(), Coord::from_pixels(6));
}

#[test]
fn width_0_draws_no_stroke_and_no_heads() {
    let own = props(&[("stroke_width", json!(0)), ("end_head", json!("dot"))]);
    let ElementKind::Path(path) = drawn(Settings::default(), linked(path_kind(false), None, own))
    else {
        panic!("a path");
    };
    assert!(path.stroke().is_none());
    assert_eq!(path.end_head(), Head::none());
}

#[test]
fn fill_can_be_none() {
    let own = props(&[("fill", json!("none"))]);
    assert_eq!(own.fill, Some(Fill::None));
    let kind = drawn(Settings::default(), linked(rect_kind(), None, own));
    assert_eq!(kind.fill(), None);
}

#[test]
fn a_style_may_name_constants_and_colors_stay_names() {
    let mut settings = settings(&[(
        "c",
        styled(
            None,
            &[
                ("stroke_width", json!("thick")),
                ("dash", json!("dashed")),
                ("stroke_color", json!("accent")),
                // No such constant: the next layer decides.
                ("corner_radius", json!("round")),
                // No such color: kept, and drawn in the unknown color.
                ("fill", json!("nosuch")),
            ],
        ),
    )]);
    settings.constants = vec![
        (
            "thick".to_string(),
            ConstValue::Number(Ratio::from_f64(6.0).unwrap()),
        ),
        (
            "dashed".to_string(),
            ConstValue::Dash(vec![Coord::from_pixels(12), Coord::from_pixels(6)]),
        ),
        (
            "accent".to_string(),
            ConstValue::Color(Color::from_rgba8(1, 2, 3, 255)),
        ),
    ];
    let ElementKind::Rect(rect) = drawn(
        settings,
        linked(rect_kind(), Some("c"), StyleProps::default()),
    ) else {
        panic!("a rect");
    };
    let stroke = rect.stroke().unwrap();
    assert_eq!(stroke.width, Coord::from_pixels(6));
    assert_eq!(stroke.dash.len(), 2);
    assert_eq!(stroke.color, ColorRef::Named("accent".to_string()));
    assert_eq!(
        rect.fill().and_then(fairyflow_core::Paint::color),
        Some(&ColorRef::Named("nosuch".to_string()))
    );
    assert_eq!(rect.corner_radius(), Coord::ZERO);
}

#[test]
fn properties_of_other_kinds_are_ignored() {
    let settings = settings(&[(
        "any",
        styled(None, &[("font", json!("Serif")), ("fill", json!("red"))]),
    )]);
    let rect = drawn(
        settings.clone(),
        linked(rect_kind(), Some("any"), StyleProps::default()),
    );
    assert!(rect.fill().is_some());
    let text = drawn(
        settings,
        linked(text_kind(), Some("any"), StyleProps::default()),
    );
    assert_eq!(text.text_style().unwrap().font, "Serif");
}

#[test]
fn closing_a_path_moves_it_from_the_line_style_to_the_shape_style() {
    let settings = settings(&[
        ("line", styled(None, &[("stroke_width", json!(3))])),
        ("shape", styled(None, &[("stroke_width", json!(8))])),
    ]);
    let element = linked(path_kind(false), None, StyleProps::default());
    let id = *element.id();
    let mut document = document(settings, element);
    let kind = |d: &Document| d.scenes()[0].elements()[0].kind().clone();
    assert_eq!(width(&kind(&document)), Some(3));
    assert_eq!(kind(&document).fill(), None, "a line has no fill");
    let ElementKind::Path(path) = kind(&document) else {
        panic!("a path");
    };
    let mut closed = path.clone();
    closed.set_shape(Shape::new(path.shape().nodes().to_vec(), true));
    document
        .apply(Op::SetElementKind {
            scene: SceneId::parse("a").unwrap(),
            id,
            kind: ElementKind::Path(closed),
        })
        .unwrap();
    assert_eq!(width(&kind(&document)), Some(8));
    assert!(kind(&document).fill().is_some());
}

#[test]
fn an_arrow_keeps_its_heads_under_a_style_without_a_base() {
    let settings = settings(&[("connector", styled(None, &[("stroke_width", json!(4))]))]);
    let ElementKind::Path(path) = path_kind(false) else {
        panic!("a path");
    };
    let arrow = ElementKind::Path(path.as_arrow());
    let ElementKind::Path(path) = drawn(
        settings,
        linked(arrow, Some("connector"), StyleProps::default()),
    ) else {
        panic!("a path");
    };
    assert_eq!(path.end_head().style, HeadStyle::Triangle);
    assert_eq!(path.stroke().unwrap().width, Coord::from_pixels(4));
}

#[test]
fn every_appearance_edit_changes_the_style_link() {
    let number = MemberValue::Number(3.0);
    let color = MemberValue::Text("red".to_string());
    let name = |n: &str| MemberValue::Text(n.to_string());
    let cases: [(ElementKind, &str, MemberValue); 13] = [
        (rect_kind(), "fill", color.clone()),
        (rect_kind(), "stroke_color", color.clone()),
        (rect_kind(), "stroke_width", number.clone()),
        (rect_kind(), "dash_offset", number.clone()),
        (rect_kind(), "corner_radius", number.clone()),
        (rect_kind(), "line_cap", name("round")),
        (path_kind(false), "end_head", name("dot")),
        (path_kind(false), "start_head_size", number.clone()),
        (text_kind(), "font", name("serif")),
        (text_kind(), "size", number.clone()),
        (text_kind(), "weight", name("bold")),
        (text_kind(), "italic", MemberValue::Bool(true)),
        (text_kind(), "color", color.clone()),
    ];
    let settings = Settings::default();
    for (kind, member, value) in cases {
        let document = document(
            settings.clone(),
            linked(kind.clone(), None, StyleProps::default()),
        );
        let scene = &document.scenes()[0];
        let context = SetContext {
            playhead: (0, 0.0),
            record: false,
            settings: &settings,
            resolved: None,
            preview: false,
        };
        let id = *scene.elements()[0].id();
        let outcome = set_member(scene, &[id], member, &value, &context).unwrap();
        assert!(
            outcome.edit.ops.iter().all(|op| matches!(
                op,
                Op::SetElementStyle { own, .. } if own.set_names().contains(&member)
            )),
            "{member}: {:?}",
            outcome.edit.ops
        );
    }
}

#[test]
fn a_stroke_color_on_a_shape_without_a_stroke_gives_it_the_line_width() {
    let settings = settings(&[("line", styled(None, &[("stroke_width", json!(5))]))]);
    let mut document = document(settings, linked(rect_kind(), None, StyleProps::default()));
    let scene = document.scenes()[0].clone();
    let op = fairyflow_core::timeline::static_op_with(
        &scene,
        &scene.elements()[0],
        Property::StrokeColor,
        fairyflow_core::Value::Color(Color::from_rgba8(255, 0, 0, 255).into()),
        style::line_width(document.settings()),
    )
    .unwrap();
    document.apply(op).unwrap();
    assert_eq!(width(document.scenes()[0].elements()[0].kind()), Some(5));
}

/// The style of an element is fixed for its whole life (FR-004a).
#[test]
fn the_style_cannot_be_keyed_or_bound() {
    assert!(fairyflow_core::member::by_name("style").is_none());
    assert!(Property::from_name("style").is_none());
    assert!(
        fairyflow_core::PropKey::ALL
            .iter()
            .all(|key| key.name() != "style")
    );
}

/// Removing a color constant that a gradient stop names turns that stop into the literal, and
/// leaves the other stops alone (feature 033, R-13).
#[test]
fn removing_a_constant_turns_gradient_stops_into_literals() {
    let gradient = json!({"linear": {"angle": 90, "stops": [[0, "accent"], [1, "white"]]}});
    let element = linked(rect_kind(), None, props(&[("fill", gradient)]));
    let scene = Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), vec![element]);
    let accent = Color::parse("#123456").unwrap();
    let (ops, counts) =
        fairyflow_core::palette::replace_removed_colors(&[scene], &[("accent".into(), accent)]);
    assert_eq!(counts, [1]);
    let [Op::SetElementStyle { own, .. }] = ops.as_slice() else {
        panic!("expected one style edit, got {ops:?}");
    };
    let gradient = own.fill.as_ref().and_then(Fill::gradient).unwrap();
    let colors: Vec<String> = gradient.colors().map(ToString::to_string).collect();
    assert_eq!(colors, ["#123456ff", "#ffffffff"]);
}
