#[path = "support/golden.rs"]
mod golden;

use fairyflow_core::{
    Code, Color, Coord, Element, ElementId, ElementKind, Ellipse, Group, Image, Path, Placement,
    Ratio, Rect, ResolvedScene, Scene, SceneId, Settings, Stroke, Text, Transform, evaluate,
};
use fairyflow_raster::{Region, frame_size, render};
use golden::{assert_golden, test_context};

fn resolved(scene: &Scene) -> ResolvedScene {
    evaluate(scene, &Settings::default(), 0, 0.0, &test_context())
}

fn rect(number: u64, x: i32, y: i32, w: i32, h: i32, stroke: bool, radius: i32) -> Element {
    let fill = Color::from_rgba8(150, 138, 224, 220);
    let stroke = stroke.then_some(Stroke::solid(
        Color::from_rgba8(231, 229, 254, 255),
        Coord::from_pixels(6),
    ));
    Element::new(
        ElementId::new("rect", number),
        Placement::at(Coord::from_pixels(x), Coord::from_pixels(y)),
        ElementKind::Rect(Rect::new(
            (Coord::from_pixels(w), Coord::from_pixels(h)),
            fill,
            stroke,
            Coord::from_pixels(radius),
        )),
    )
}

fn reference_scene() -> Scene {
    Scene::new(
        SceneId::parse("reference").unwrap(),
        "reference".to_string(),
        vec![
            rect(1, 200, 150, 700, 400, false, 0),
            rect(2, 600, 350, 900, 500, true, 48),
            rect(3, -100, 900, 500, 400, true, 0),
        ],
    )
}

#[test]
fn repeated_renders_are_identical() {
    let context = test_context();
    let settings = Settings::default();
    let resolved = resolved(&reference_scene());
    let first = render(&context, &resolved, &settings, 1280, None);
    for _ in 0..3 {
        let again = render(&context, &resolved, &settings, 1280, None);
        assert!(first.data() == again.data());
    }
}

#[test]
fn reference_scene_matches_its_golden_image() {
    let context = test_context();
    let resolved = resolved(&reference_scene());
    let pixmap = render(&context, &resolved, &Settings::default(), 960, None);
    assert_golden("resolved_rectangles", &pixmap);
}

#[test]
fn empty_scene_matches_its_golden_image() {
    let context = test_context();
    let scene = Scene::new(
        SceneId::parse("empty").unwrap(),
        "empty".to_string(),
        Vec::new(),
    );
    let pixmap = render(&context, &resolved(&scene), &Settings::default(), 320, None);
    assert_golden("empty_scene", &pixmap);
}

#[test]
fn region_equals_the_same_area_of_a_full_render() {
    let context = test_context();
    let settings = Settings::default();
    let resolved = resolved(&reference_scene());
    let (width, _) = frame_size(&settings, 1280);
    let full = render(&context, &resolved, &settings, 1280, None);
    let region = Region {
        x: 300,
        y: 200,
        width: 400,
        height: 300,
    };
    let part = render(&context, &resolved, &settings, 1280, Some(region));
    let row_bytes = region.width as usize * 4;
    for row in 0..region.height as usize {
        let start = (region.y as usize + row) * width as usize * 4 + region.x as usize * 4;
        assert!(
            full.data()[start..start + row_bytes] == part.data()[row * row_bytes..][..row_bytes]
        );
    }
}

fn text_settings() -> Settings {
    let mut settings = Settings::default();
    for (name, style) in &mut settings.styles {
        match name.as_str() {
            "text" => style.props.font = Some("DejaVu Sans".to_string()),
            "code" => style.props.font = Some("DejaVu Sans Mono".to_string()),
            _ => {}
        }
    }
    settings
}

fn px(value: i32) -> Coord {
    Coord::from_pixels(value)
}

fn at(x: i32, y: i32) -> Placement {
    Placement::at(px(x), px(y))
}

fn scene_of(elements: Vec<Element>) -> Scene {
    Scene::new(SceneId::parse("a").unwrap(), "a".to_string(), elements)
}

fn assert_scene_golden(name: &str, elements: Vec<Element>) {
    let context = test_context();
    let settings = text_settings();
    let scene = scene_of(elements);
    let resolved = evaluate(&scene, &settings, 0, 0.0, &context);
    assert_golden(name, &render(&context, &resolved, &settings, 960, None));
}

fn text(number: u64, x: i32, y: i32, markup: &str) -> Element {
    Element::new(
        ElementId::new("text", number),
        at(x, y),
        ElementKind::Text(Text::new(markup, golden::text_style())),
    )
}

fn code(number: u64, x: i32, y: i32, source: &str, language: &str) -> Element {
    Element::new(
        ElementId::new("code", number),
        at(x, y),
        ElementKind::Code(Code::new(
            source,
            language,
            fairyflow_core::model::BUILTIN_THEME,
            golden::code_style(),
        )),
    )
}

#[test]
fn styled_text() {
    assert_scene_golden(
        "text_styled",
        vec![
            text(1, 100, 80, "Default text"),
            text(
                2,
                100,
                200,
                "Mixed <text color='#ee9933' size='72'>big</text> and <text weight='bold'>bold</text> \
                 <text italic='true' color='#88ccff'>italic</text>",
            ),
            text(3, 100, 400, "Two lines\nbroken here\n\nafter a blank"),
            text(
                4,
                900,
                400,
                "<text font='DejaVu Sans Mono' size='60'>mono</text>",
            ),
        ],
    );
}

const RUST_SOURCE: &str =
    "fn main() {\n    let v: Vec<u8> = vec![1, 2];\n    println!(\"{:?}\", v);\n}";

#[test]
fn highlighted_code() {
    assert_scene_golden("code_rust", vec![code(1, 100, 100, RUST_SOURCE, "rust")]);
}

#[test]
fn a_tag_does_not_change_how_code_renders() {
    let tagged = RUST_SOURCE.replace("main", "«name:main»");
    let render_of = |source: &str| {
        let context = test_context();
        let settings = text_settings();
        let scene = scene_of(vec![code(1, 100, 100, source, "rust")]);
        let resolved = evaluate(&scene, &settings, 0, 0.0, &context);
        render(&context, &resolved, &settings, 960, None)
    };
    assert!(render_of(RUST_SOURCE).data() == render_of(&tagged).data());
}

#[test]
fn runs_in_rich_code_override_the_highlighting() {
    let element = Element::new(
        ElementId::new("code", 1),
        at(100, 100),
        ElementKind::Code(
            Code::new(
                "fn <text weight='800' color='#ff6b6b'>main</text>() {}",
                "rust",
                fairyflow_core::model::BUILTIN_THEME,
                golden::code_style(),
            )
            .with_rich(true),
        ),
    );
    assert_scene_golden("code_runs", vec![element]);
}

#[test]
fn a_run_replaces_the_themes_bold_and_italic_and_only_the_fields_it_has() {
    let code =
        |rich: bool| code_with("fn main() {}", "rust", "InspiredGitHub", "#000000").with_rich(rich);
    // The theme makes `fn` bold; a run can lower it and keeps the theme's color.
    let plain = code_spans(&code(false));
    let source = "<text weight='300' italic='true'>fn</text> main() {}";
    let styled = code_spans(
        &Code::new(source, "rust", "InspiredGitHub", code(true).style()).with_rich(true),
    );
    let keyword = |spans: &[(String, String, f64, bool)]| {
        spans
            .iter()
            .find(|(text, ..)| text.trim() == "fn")
            .cloned()
            .unwrap()
    };
    let (before, after) = (keyword(&plain), keyword(&styled));
    assert!(before.2 >= 700.0 && !before.3, "{plain:?}");
    assert_eq!((after.2, after.3), (300.0, true), "{styled:?}");
    assert_eq!(before.1, after.1, "the color is the theme's");
}

#[test]
fn unknown_languages_are_plain() {
    assert_scene_golden(
        "code_plain",
        vec![code(1, 100, 100, RUST_SOURCE, "klingon")],
    );
}

fn stroke(width: i32, color: &str) -> Stroke {
    Stroke::solid(Color::parse(color).unwrap(), px(width))
}

#[test]
fn ellipses_and_lines() {
    let ellipse = |n, x, fill: Option<&str>, line| {
        Element::new(
            ElementId::new("ellipse", n),
            at(x, 100),
            ElementKind::Ellipse(Ellipse::new(
                (px(300), px(200)),
                fill.map(|f| fairyflow_core::ColorRef::from(Color::parse(f).unwrap())),
                line,
            )),
        )
    };
    let line = |n: u64, y, dx, dy, color| {
        Element::new(
            ElementId::new("path", n + 20),
            at(200, y),
            ElementKind::Path(Path::line((px(dx), px(dy)), stroke(8, color))),
        )
    };
    assert_scene_golden(
        "shapes",
        vec![
            ellipse(1, 100, Some("#968ae0"), None),
            ellipse(2, 500, None, Some(stroke(10, "#e7e5fe"))),
            ellipse(3, 900, Some("#225588"), Some(stroke(4, "#ee9933"))),
            line(1, 500, 800, 0, "#ffffff"),
            line(2, 600, 600, 300, "#ee9933"),
            line(3, 900, 400, -250, "#88ccff"),
        ],
    );
}

fn image(n: u64, x: i32, y: i32, path: &str, w: i32, h: i32, stretch: bool) -> Element {
    Element::new(
        ElementId::new("img", n),
        at(x, y),
        ElementKind::Image(Image::new(path, Some(px(w)), Some(px(h))).with_stretch(stretch)),
    )
}

#[test]
fn images_of_every_format_and_a_placeholder() {
    let root =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/content");
    let context = test_context();
    context.set_project_root(root);
    let settings = text_settings();
    let scene = scene_of(vec![
        // Stretched: its area must stay pixel-identical to the golden before feature 020.
        image(1, 80, 80, "gradient.png", 400, 300, true),
        image(2, 560, 80, "shape.svg", 400, 200, false),
        image(3, 1040, 80, "drawing.kra", 400, 300, false),
        image(4, 80, 560, "missing.png", 400, 300, false),
    ]);
    let resolved = evaluate(&scene, &settings, 0, 0.0, &context);
    assert_golden("images", &render(&context, &resolved, &settings, 960, None));
}

fn shape(n: u64, x: i32, y: i32, color: &str) -> Element {
    Element::new(
        ElementId::new("rect", n),
        at(x, y),
        ElementKind::Rect(Rect::new(
            (px(200), px(120)),
            Color::parse(color).unwrap(),
            None,
            Coord::ZERO,
        )),
    )
}

fn group(n: u64, x: i32, y: i32, transform: Transform, children: Vec<Element>) -> Element {
    Element::new(
        ElementId::new("group", n),
        at(x, y),
        ElementKind::Group(Group::default()),
    )
    .with_transform(transform)
    .with_children(children)
}

#[test]
fn groups_scale_rotate_and_fade() {
    let doubled = Transform::new(
        Ratio::from_f64(1.5).unwrap(),
        Ratio::from_f64(1.5).unwrap(),
        Coord::ZERO,
        Ratio::ONE,
    );
    let turned = Transform::new(Ratio::ONE, Ratio::ONE, px(25), Ratio::ONE);
    let faded = || {
        Transform::new(
            Ratio::ONE,
            Ratio::ONE,
            Coord::ZERO,
            Ratio::from_f64(0.4).unwrap(),
        )
    };
    let outer = Transform::new(
        Ratio::from_f64(0.8).unwrap(),
        Ratio::ONE,
        px(-10),
        Ratio::from_f64(0.8).unwrap(),
    );
    assert_scene_golden(
        "groups",
        vec![
            group(
                1,
                100,
                100,
                doubled,
                vec![shape(1, 0, 0, "#968ae0"), shape(2, 120, 80, "#ee9933")],
            ),
            group(
                2,
                900,
                100,
                turned,
                vec![shape(3, 0, 0, "#968ae0"), text(1, 20, 20, "turned")],
            ),
            group(
                3,
                100,
                650,
                faded(),
                vec![shape(4, 0, 0, "#ffffff"), shape(5, 100, 60, "#ee9933")],
            ),
            group(
                4,
                1000,
                600,
                outer,
                vec![
                    group(5, 0, 0, faded(), vec![shape(6, 0, 0, "#88ccff")]),
                    shape(7, 150, 120, "#968ae0"),
                ],
            ),
        ],
    );
}

fn timed_settings() -> Settings {
    text_settings()
}

fn two_cues() -> Vec<fairyflow_core::Segment> {
    vec![
        fairyflow_core::Segment::new(fairyflow_core::SegmentId::new(1), Some("a".to_string())),
        fairyflow_core::Segment::new(fairyflow_core::SegmentId::new(2), Some("b".to_string())),
        fairyflow_core::Segment::new(fairyflow_core::SegmentId::new(3), None),
    ]
}

fn at_moment(name: &str, elements: Vec<Element>, segment: usize, t: f64) {
    let context = test_context();
    let settings = timed_settings();
    let scene = scene_of(elements).with_segments(two_cues());
    let resolved = evaluate(&scene, &settings, segment, t, &context);
    assert_golden(name, &render(&context, &resolved, &settings, 960, None));
}

fn bullets() -> Vec<Element> {
    let item = |n: u64, from: u64| {
        text(n, 0, 0, &format!("Bullet line {n}")).with_lifetime(fairyflow_core::Lifetime {
            from: Some(fairyflow_core::SegmentId::new(from)),
            to: None,
        })
    };
    vec![
        Element::new(
            ElementId::new("column", 1),
            at(200, 200),
            ElementKind::Group(fairyflow_core::Group::run(
                fairyflow_core::Direction::Column,
                fairyflow_core::Ratio::from_ten_thousandths(0),
                px(16),
                true,
            )),
        )
        .with_children(vec![item(1, 1), item(2, 2), item(3, 3)]),
    ]
}

#[test]
fn a_revealed_column_at_each_cue() {
    at_moment("reveal_cue1", bullets(), 0, 0.0);
    at_moment("reveal_cue2", bullets(), 1, 0.0);
    at_moment("reveal_cue3", bullets(), 2, 0.0);
}

fn number_key(segment: u64, ms: u32, value: f64) -> fairyflow_core::Key {
    fairyflow_core::Key {
        seg: fairyflow_core::SegmentId::new(segment),
        at: ms,
        v: fairyflow_core::Value::Number(Ratio::from_f64(value).unwrap()),
        ease: fairyflow_core::Ease::Linear,
    }
}

#[test]
fn a_transition_midway_on_elements_that_are_not_groups() {
    use fairyflow_core::Property;
    let turned = shape(1, 300, 300, "#968ae0").with_track(
        Property::Rotation,
        vec![number_key(1, 0, 0.0), number_key(1, 1000, 60.0)],
    );
    let faded = text(1, 1000, 300, "fading").with_track(
        Property::Opacity,
        vec![number_key(1, 0, 0.0), number_key(1, 1000, 1.0)],
    );
    let scaled = shape(2, 300, 700, "#ee9933").with_track(
        Property::ScaleX,
        vec![number_key(1, 0, 1.0), number_key(1, 1000, 2.0)],
    );
    at_moment("transition_midway", vec![turned, faded, scaled], 0, 500.0);
}

mod paths_and_arrows {
    use super::*;
    use fairyflow_core::expr::Expr;
    use fairyflow_core::path_end::{Head, HeadStyle, PathEnd, straight_body};
    use fairyflow_core::{Node, PropKey, Shape};

    fn arrow(
        n: u64,
        start: (i32, i32),
        end: (i32, i32),
        heads: (Head, Head),
        body: Shape,
    ) -> Element {
        Element::new(
            ElementId::new("path", n + 10),
            at(start.0, start.1),
            ElementKind::Path(Path::arrow(
                PathEnd::at(px(end.0), px(end.1)),
                body,
                stroke(6, "#e7e5fe"),
                heads.0,
                heads.1,
            )),
        )
    }

    fn head(style: HeadStyle, size: i32) -> Head {
        Head {
            style,
            size: px(size),
        }
    }

    /// A body bending to the left of its direction.
    fn bent() -> Shape {
        Shape::new(
            vec![
                Node::new((px(0), px(0)), None, Some((px(300), px(-250))), false),
                Node::new((px(1000), px(0)), Some((px(-300), px(-250))), None, false),
            ],
            false,
        )
    }

    #[test]
    fn an_attached_arrow_is_clipped_at_its_target() {
        let target = rect(1, 1100, 350, 400, 250, true, 16);
        // The end stops 8 pixels short of the target, on the line from the start to its center.
        let clipped = arrow(
            1,
            (200, 200),
            (1300, 475),
            (Head::none(), Head::triangle()),
            straight_body(),
        )
        .with_expr(
            PropKey::End,
            Expr::parse("ids.rect1.edge_toward((200, 200), 8)", PropKey::End)
                .unwrap()
                .with_fallback(fairyflow_core::Value::Point(px(1300), px(475))),
        );
        assert_scene_golden("arrow_clipped", vec![target, clipped]);
    }

    #[test]
    fn four_head_styles_on_curved_arrows() {
        let styles = [
            HeadStyle::None,
            HeadStyle::Triangle,
            HeadStyle::Chevron,
            HeadStyle::Dot,
        ];
        let arrows = styles
            .iter()
            .enumerate()
            .map(|(i, style)| {
                let y = 400 + 200 * i as i32;
                arrow(
                    i as u64 + 1,
                    (200, y),
                    (1700, y),
                    (head(*style, 36), head(*style, 36)),
                    bent(),
                )
            })
            .collect();
        assert_scene_golden("arrow_heads", arrows);
    }

    #[test]
    fn open_and_closed_paths() {
        let open = Element::new(
            ElementId::new("path", 1),
            at(150, 200),
            ElementKind::Path(Path::new(
                Shape::new(
                    vec![
                        Node::corner(px(0), px(300)),
                        Node::new(
                            (px(250), px(0)),
                            Some((px(-120), px(0))),
                            Some((px(120), px(0))),
                            true,
                        ),
                        Node::corner(px(500), px(300)),
                    ],
                    false,
                ),
                // An open path is never filled, even with a fill set.
                Some(Color::parse("#968ae0").unwrap().into()),
                Some(stroke(8, "#ee9933")),
            )),
        );
        // A five-pointed star crosses itself; non-zero fills its middle.
        let star: Vec<Node> = (0..5)
            .map(|i| {
                let a =
                    std::f64::consts::TAU * f64::from(i * 2) / 5.0 - std::f64::consts::FRAC_PI_2;
                Node::corner(
                    Coord::from_f64(250.0 + 230.0 * a.cos()).unwrap(),
                    Coord::from_f64(250.0 + 230.0 * a.sin()).unwrap(),
                )
            })
            .collect();
        let closed = Element::new(
            ElementId::new("path", 2),
            at(1000, 150),
            ElementKind::Path(Path::new(
                Shape::new(star, true),
                Some(Color::parse("#968ae0").unwrap().into()),
                Some(stroke(6, "#e7e5fe")),
            )),
        );
        assert_scene_golden("paths", vec![open, closed]);
    }
}

fn render_one(kind: Text) -> (fairyflow_core::Bounds, Vec<u8>) {
    let context = test_context();
    let settings = text_settings();
    let scene = scene_of(vec![Element::new(
        ElementId::new("text", 1),
        at(100, 100),
        ElementKind::Text(kind),
    )]);
    let resolved = evaluate(&scene, &settings, 0, 0.0, &context);
    let bounds = resolved.elements[0].local_bounds;
    let pixels = render(&context, &resolved, &settings, 480, None)
        .data()
        .to_vec();
    (bounds, pixels)
}

#[test]
fn a_base_style_matches_the_same_span() {
    let base = Text::new(
        "Hello <text color='#88ccff'>there</text>",
        fairyflow_core::TextStyle {
            color: Color::parse("#ee9933").unwrap().into(),
            font: "DejaVu Sans Mono".to_string(),
            size: px(72),
            ..golden::text_style()
        },
    );
    let span = Text::new(
        "<text color='#ee9933' font='DejaVu Sans Mono' size='72'>Hello \
         <text color='#88ccff'>there</text></text>",
        golden::text_style(),
    );
    let (base_bounds, base_pixels) = render_one(base);
    let (span_bounds, span_pixels) = render_one(span);
    assert_eq!(base_bounds, span_bounds);
    assert!(
        base_pixels == span_pixels,
        "a base style renders like a wrapping span"
    );
    let (plain_bounds, _) = render_one(Text::new(
        "Hello <text color='#88ccff'>there</text>",
        golden::text_style(),
    ));
    assert!(
        plain_bounds.h < base_bounds.h,
        "the base size changes the measured box"
    );
}

#[test]
fn a_scene_background_overrides_the_project_one() {
    let context = test_context();
    let settings = Settings::default();
    let green = Color::parse("#00ff00").unwrap();
    let scene = scene_of(vec![]).with_background(Some(green.into()));
    let resolved = evaluate(&scene, &settings, 0, 0.0, &context);
    let pixmap = render(&context, &resolved, &settings, 96, None);
    assert_eq!(&pixmap.data()[..4], &[0, 255, 0, 255]);
    let plain = evaluate(&scene_of(vec![]), &settings, 0, 0.0, &context);
    let pixmap = render(&context, &plain, &settings, 96, None);
    assert_ne!(&pixmap.data()[..4], &[0, 255, 0, 255]);
}

// ---- Feature 011: automatic placement ------------------------------------------------------

fn auto() -> Placement {
    Placement::Auto { align: None }
}

#[test]
fn centered_column_and_row() {
    let half = fairyflow_core::Ratio::from_ten_thousandths(5000);
    let column = Element::new(
        ElementId::new("column", 1),
        auto(),
        ElementKind::Group(fairyflow_core::Group::run(
            fairyflow_core::Direction::Column,
            half,
            px(16),
            true,
        )),
    )
    .with_children(vec![
        Element::new(
            ElementId::new("text", 1),
            auto(),
            ElementKind::Text(Text::new(
                "<text size='64'>Hello</text>",
                golden::text_style(),
            )),
        ),
        Element::new(
            ElementId::new("text", 2),
            auto(),
            ElementKind::Text(Text::new(
                "<text size='64'>World, centered</text>",
                golden::text_style(),
            )),
        ),
    ]);
    let row = Element::new(
        ElementId::new("row", 1),
        Placement::Auto {
            align: Some((half, fairyflow_core::Ratio::from_ten_thousandths(9000))),
        },
        ElementKind::Group(fairyflow_core::Group::run(
            fairyflow_core::Direction::Row,
            half,
            px(40),
            true,
        )),
    )
    .with_children(vec![
        shape(1, 0, 0, "#e0a050"),
        shape(2, 0, 0, "#50a0e0"),
        shape(3, 0, 0, "#a0e050"),
    ]);
    let corner = Element::new(
        ElementId::new("text", 3),
        Placement::Auto {
            align: Some((
                fairyflow_core::Ratio::from_ten_thousandths(10000),
                fairyflow_core::Ratio::from_ten_thousandths(0),
            )),
        },
        ElementKind::Text(Text::new("top right", golden::text_style())),
    );
    assert_scene_golden("auto_centered", vec![column, row, corner]);
}

fn fraction(value: f64) -> fairyflow_core::Ratio {
    fairyflow_core::Ratio::from_f64(value).unwrap()
}

fn card(children: Vec<Element>, align: (f64, f64)) -> Element {
    let group = fairyflow_core::Group::default()
        .with_size(Some(px(800).into()), Some(px(440).into()))
        .with_padding(px(40))
        .with_align((fraction(align.0), fraction(align.1)));
    let background = Element::new(
        ElementId::new("rect", 9),
        at(0, 0),
        ElementKind::Rect(Rect::new(
            (px(800), px(440)),
            Color::parse("#2a2b3d").unwrap(),
            None,
            px(24),
        )),
    );
    let mut all = vec![background];
    all.extend(children);
    Element::new(
        ElementId::new("group", 1),
        at(560, 320),
        ElementKind::Group(group),
    )
    .with_children(all)
}

#[test]
fn sized_card_with_padding_and_aligned_children() {
    let corner = |n: u64, fx: f64, fy: f64, label: &str| {
        Element::new(
            ElementId::new("text", n),
            Placement::Auto {
                align: Some((fraction(fx), fraction(fy))),
            },
            ElementKind::Text(Text::new(
                format!("<text size='36'>{label}</text>"),
                golden::text_style(),
            )),
        )
    };
    assert_scene_golden(
        "card_aligned",
        vec![card(
            vec![
                Element::new(
                    ElementId::new("text", 1),
                    auto(),
                    ElementKind::Text(Text::new(
                        "<text size='64'>Centered</text>",
                        golden::text_style(),
                    )),
                ),
                corner(2, 0.0, 0.0, "top left"),
                corner(3, 1.0, 1.0, "bottom right"),
            ],
            (0.5, 0.5),
        )],
    );
}

#[test]
fn sized_column_aligned_to_the_top() {
    let column = fairyflow_core::Group::run(
        fairyflow_core::Direction::Column,
        fraction(0.5),
        px(16),
        true,
    )
    .with_align((fraction(0.5), fraction(0.0)))
    .with_size(Some(px(600).into()), Some(px(900).into()))
    .with_padding(px(30));
    let frame = Element::new(
        ElementId::new("rect", 9),
        at(660, 90),
        ElementKind::Rect(Rect::new(
            (px(600), px(900)),
            Color::parse("#2a2b3d").unwrap(),
            None,
            Coord::ZERO,
        )),
    );
    let element = Element::new(
        ElementId::new("column", 1),
        at(660, 90),
        ElementKind::Group(column),
    )
    .with_children(vec![shape(1, 0, 0, "#e0a050"), shape(2, 0, 0, "#50a0e0")]);
    assert_scene_golden("column_top", vec![frame, element]);
}

#[test]
fn a_group_halfway_through_growing_and_realigning() {
    let keys = |from: f64, to: f64| {
        vec![
            fairyflow_core::Key {
                seg: fairyflow_core::SegmentId::new(2),
                at: 0,
                v: fairyflow_core::Value::Number(fraction(from)),
                ease: fairyflow_core::Ease::Linear,
            },
            fairyflow_core::Key {
                seg: fairyflow_core::SegmentId::new(2),
                at: 1000,
                v: fairyflow_core::Value::Number(fraction(to)),
                ease: fairyflow_core::Ease::Linear,
            },
        ]
    };
    let group =
        fairyflow_core::Group::default().with_size(Some(px(300).into()), Some(px(200).into()));
    let element = Element::new(
        ElementId::new("group", 1),
        at(100, 400),
        ElementKind::Group(group),
    )
    .with_children(vec![Element::new(
        ElementId::new("rect", 1),
        auto(),
        shape(1, 0, 0, "#50a0e0").kind().clone(),
    )])
    .with_track(fairyflow_core::Property::W, keys(300.0, 1500.0))
    .with_track(fairyflow_core::Property::AlignX, keys(0.0, 1.0));
    at_moment("group_growing_halfway", vec![element], 1, 500.0);
}

#[test]
fn relative_widths_in_a_sized_group() {
    let group = fairyflow_core::Group::default()
        .with_size(Some(px(1200)), Some(px(600)))
        .with_padding(px(40))
        .with_align((fraction(0.0), fraction(0.0)));
    // A bar's width is a share of the content box (1120 px) plus an offset, written as an
    // expression: `fill`, `rel(0.5)` and `fill - 200`.
    let bar = |n: u64, text: &str, width: i32, y: i32, color: &str| {
        Element::new(
            ElementId::new("rect", n),
            Placement::Auto {
                align: Some((fraction(0.0), fraction(y as f64 / 100.0))),
            },
            ElementKind::Rect(Rect::new(
                (px(width), px(80)),
                Color::parse(color).unwrap(),
                None,
                Coord::ZERO,
            )),
        )
        .with_expr(
            fairyflow_core::PropKey::W,
            fairyflow_core::expr::Expr::parse(text, fairyflow_core::PropKey::W)
                .unwrap()
                .with_fallback(fairyflow_core::Value::Number(
                    fairyflow_core::Ratio::from_f64(f64::from(width)).unwrap(),
                )),
        )
    };
    let frame = Element::new(
        ElementId::new("rect", 9),
        at(360, 240),
        ElementKind::Rect(Rect::new(
            (px(1200), px(600)),
            Color::parse("#2a2b3d").unwrap(),
            None,
            Coord::ZERO,
        )),
    );
    let element = Element::new(
        ElementId::new("group", 1),
        at(360, 240),
        ElementKind::Group(group),
    )
    .with_children(vec![
        bar(1, "fill", 1120, 0, "#e0a050"),
        bar(2, "rel(0.5)", 560, 50, "#50a0e0"),
        bar(3, "fill - 200", 920, 100, "#a0e050"),
    ]);
    assert_scene_golden("relative_widths", vec![frame, element]);
}

/// Feature 012, FR-022: a rectangle without fill draws only its outline.
#[test]
fn a_rectangle_without_fill_draws_only_its_outline() {
    let outlined = Element::new(
        ElementId::new("rect", 1),
        at(300, 200),
        ElementKind::Rect(Rect::new(
            (px(600), px(300)),
            None::<fairyflow_core::ColorRef>,
            Some(stroke(8, "#e7e5fe")),
            px(24),
        )),
    );
    assert_scene_golden("rect_without_fill", vec![outlined]);
}

/// The spans of prepared code as (text, css color, weight, italic).
fn code_spans(code: &Code) -> Vec<(String, String, f64, bool)> {
    use fairyflow_raster::{Inheritable, Paint, TextChild};
    let context = test_context();
    let prepared = context.prepared_code(code, &Settings::default());
    let own = |v: &Inheritable<f64>| match v {
        Inheritable::Own(v) | Inheritable::Inherited(v) => *v,
    };
    let mut out = Vec::new();
    for line in prepared.lines.iter() {
        let TextChild::Group(group) = line else {
            continue;
        };
        for child in &group.children {
            let TextChild::Span(span) = child else {
                continue;
            };
            let style = &span.text_style;
            let color = match &style.fill_color {
                Inheritable::Own(Paint::Solid(c)) | Inheritable::Inherited(Paint::Solid(c)) => {
                    let (r, g, b, _) = c.to_rgba_f32();
                    let byte = |v: f32| (v * 255.0).round() as u8;
                    format!("#{:02x}{:02x}{:02x}", byte(r), byte(g), byte(b))
                }
                _ => String::new(),
            };
            let italic = match &style.italic {
                Inheritable::Own(v) | Inheritable::Inherited(v) => *v,
            };
            out.push((
                span.text.to_string(),
                color,
                own(&style.font_weight),
                italic,
            ));
        }
    }
    out
}

fn code_with(source: &str, language: &str, theme: &str, color: &str) -> Code {
    Code::new(
        source,
        language,
        theme,
        fairyflow_core::TextStyle {
            color: Color::parse(color).unwrap().into(),
            ..golden::code_style()
        },
    )
}

#[test]
fn plain_text_code_takes_its_own_color_and_highlighted_code_keeps_the_theme() {
    let plain = code_spans(&code_with(
        "plain words",
        "text",
        "base16-ocean.dark",
        "#ff0000",
    ));
    assert!(
        plain
            .iter()
            .all(|(_, color, _, _)| color.contains("#ff0000")),
        "{plain:?}"
    );
    let rust = code_spans(&code_with(
        "fn main() {}",
        "rust",
        "base16-ocean.dark",
        "#00ff00",
    ));
    assert!(!rust.is_empty());
    assert!(
        rust.iter()
            .all(|(_, color, _, _)| !color.contains("#00ff00")),
        "{rust:?}"
    );
}

#[test]
fn the_theme_bold_and_italic_apply_on_top_of_the_code_style() {
    let spans = code_spans(&code_with(
        "fn main() {}",
        "rust",
        "InspiredGitHub",
        "#000000",
    ));
    let keyword = spans
        .iter()
        .find(|(text, ..)| text.trim() == "fn")
        .expect("a fn span");
    assert!(
        keyword.2 >= 700.0,
        "the theme makes keywords bold: {spans:?}"
    );
    let mut italic = code_with("x = 1 # note", "python", "InspiredGitHub", "#000000");
    italic.clone_from(&Code::new(
        italic.source(),
        italic.language(),
        italic.theme(),
        fairyflow_core::TextStyle {
            italic: true,
            weight: 300,
            ..italic.style()
        },
    ));
    let spans = code_spans(&italic);
    assert!(
        spans.iter().all(|(_, _, _, italic)| *italic),
        "the element is italic: {spans:?}"
    );
    assert!(
        spans.iter().any(|(_, _, weight, _)| *weight == 300.0),
        "{spans:?}"
    );
}

/// Feature 024 (SC-009): every kind with a size keys its width; halfway between keys at 100 and
/// 200 pixels it is drawn 150 wide, also inside a row.
#[test]
fn keyed_size() {
    use fairyflow_core::{Component, Direction, Ease, Key, Property, SegmentId, Value};
    let root =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/content");
    let context = test_context();
    context.set_project_root(root);
    let settings = text_settings();
    let key = |at: u32, w: f64| Key {
        seg: SegmentId::new(1),
        at,
        v: Value::Number(Ratio::from_f64(w).unwrap()),
        ease: Ease::Linear,
    };
    let keyed =
        |element: Element| element.with_track(Property::W, vec![key(0, 100.0), key(1000, 200.0)]);
    let fill = Color::from_rgba8(150, 138, 224, 255);
    let component = Element::new(
        ElementId::new("component", 1),
        at(80, 560),
        ElementKind::Component(Component::new("stack", px(100), px(100))),
    )
    .with_children(vec![rect(10, 0, 0, 100, 100, false, 0)]);
    let row = Element::new(
        ElementId::new("group", 2),
        at(560, 560),
        ElementKind::Group(Group::default().with_direction(Some(Direction::Row))),
    )
    .with_children(vec![
        keyed(rect(11, 0, 0, 100, 80, false, 0)),
        rect(12, 0, 0, 80, 80, true, 0),
    ]);
    let scene = scene_of(vec![
        keyed(rect(1, 80, 80, 100, 100, true, 8)),
        keyed(Element::new(
            ElementId::new("ellipse", 1),
            at(400, 80),
            ElementKind::Ellipse(Ellipse::new((px(100), px(100)), fill, None)),
        )),
        keyed(image(1, 720, 80, "gradient.png", 100, 75, true)),
        keyed(
            Element::new(
                ElementId::new("group", 1),
                at(1040, 80),
                ElementKind::Group(Group::default().with_size(Some(px(100)), Some(px(100)))),
            )
            .with_children(vec![rect(13, 0, 0, 60, 60, false, 0)]),
        ),
        keyed(component),
        row,
    ]);
    let resolved = evaluate(&scene, &settings, 0, 500.0, &context);
    let width = |id: ElementId| resolved.bounds_of(&id).unwrap().w;
    assert_eq!(width(ElementId::new("rect", 1)), 150.0);
    assert_eq!(width(ElementId::new("ellipse", 1)), 150.0);
    assert_eq!(width(ElementId::new("img", 1)), 150.0);
    assert_eq!(width(ElementId::new("rect", 11)), 150.0);
    assert_golden(
        "keyed_size",
        &render(&context, &resolved, &settings, 960, None),
    );
}
