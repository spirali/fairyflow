#[path = "support/golden.rs"]
mod golden;

use ff2_core::{
    Code, Color, Coord, Element, ElementId, ElementKind, Ellipse, Group, Image, Line, Placement,
    Ratio, Rect, ResolvedScene, Scene, SceneId, Settings, Stroke, Text, evaluate,
};
use ff2_raster::{Region, frame_size, render};
use golden::{assert_golden, test_context};

fn resolved(scene: &Scene) -> ResolvedScene {
    evaluate(scene, &Settings::default(), 0, 0.0, &test_context())
}

fn rect(number: u64, x: i32, y: i32, w: i32, h: i32, stroke: bool, radius: i32) -> Element {
    let fill = Color::from_rgba8(150, 138, 224, 220);
    let stroke = stroke.then_some(Stroke {
        color: Color::from_rgba8(231, 229, 254, 255),
        width: Coord::from_pixels(6),
    });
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
    settings.defaults.font = Some("DejaVu Sans".to_string());
    settings.defaults.code_font = Some("DejaVu Sans Mono".to_string());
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
        ElementKind::Text(Text::new(markup)),
    )
}

fn code(number: u64, x: i32, y: i32, source: &str, language: &str) -> Element {
    Element::new(
        ElementId::new("code", number),
        at(x, y),
        ElementKind::Code(Code::new(source, language, None, None, None)),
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
fn unknown_languages_are_plain() {
    assert_scene_golden(
        "code_plain",
        vec![code(1, 100, 100, RUST_SOURCE, "klingon")],
    );
}

fn stroke(width: i32, color: &str) -> Stroke {
    Stroke {
        color: Color::parse(color).unwrap(),
        width: px(width),
    }
}

#[test]
fn ellipses_and_lines() {
    let ellipse = |n, x, fill: Option<&str>, line| {
        Element::new(
            ElementId::new("ellipse", n),
            at(x, 100),
            ElementKind::Ellipse(Ellipse::new(
                (px(300), px(200)),
                fill.map(|f| Color::parse(f).unwrap()),
                line,
            )),
        )
    };
    let line = |n, y, dx, dy, color| {
        Element::new(
            ElementId::new("line", n),
            at(200, y),
            ElementKind::Line(Line::new((px(dx), px(dy)), stroke(8, color))),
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

fn image(n: u64, x: i32, y: i32, path: &str, w: i32, h: i32) -> Element {
    Element::new(
        ElementId::new("img", n),
        at(x, y),
        ElementKind::Image(Image::new(path, Some(px(w)), Some(px(h)))),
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
        image(1, 80, 80, "gradient.png", 400, 300),
        image(2, 560, 80, "shape.svg", 400, 200),
        image(3, 1040, 80, "drawing.kra", 400, 300),
        image(4, 80, 560, "missing.png", 400, 300),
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

fn group(n: u64, x: i32, y: i32, kind: Group, children: Vec<Element>) -> Element {
    Element::new(
        ElementId::new("group", n),
        at(x, y),
        ElementKind::Group(kind),
    )
    .with_children(children)
}

#[test]
fn groups_scale_rotate_and_fade() {
    let doubled = Group::new(
        Ratio::from_f64(1.5).unwrap(),
        Ratio::from_f64(1.5).unwrap(),
        Coord::ZERO,
        Ratio::ONE,
    );
    let turned = Group::new(Ratio::ONE, Ratio::ONE, px(25), Ratio::ONE);
    let faded = || {
        Group::new(
            Ratio::ONE,
            Ratio::ONE,
            Coord::ZERO,
            Ratio::from_f64(0.4).unwrap(),
        )
    };
    let outer = Group::new(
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
