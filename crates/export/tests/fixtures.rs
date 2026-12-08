//! The fixture projects of feature 014, `tests/fixtures/export_talk/` and
//! `tests/fixtures/export_extras/`. They are generated here, so they always hold the current
//! scene schema. Run with `UPDATE_FIXTURES=1` to rewrite them.

use fairyflow_core::format::{SCHEMA_VERSION, write_scene};
use fairyflow_core::{
    Code, Color, ColorRef, Component, Coord, Document, Ease, Element, ElementId, ElementKind,
    Ellipse, Expr, Group, Image, Key, Param, Placement, PropKey, Property, Ratio, Rect, Scene,
    SceneId, Segment, SegmentId, Settings, Text, TextStyle, Value, VarType, VarValue, Variable,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

type Files = BTreeMap<String, Vec<u8>>;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

fn px(value: i32) -> Coord {
    Coord::from_pixels(value)
}

fn number(value: f64) -> Value {
    Value::Number(Ratio::from_f64(value).unwrap())
}

fn key(segment: u64, at: u32, value: f64) -> Key {
    Key {
        seg: SegmentId::new(segment),
        at,
        v: number(value),
        ease: Ease::Linear,
    }
}

/// `cues` segments that end at a cue, then the last one.
fn segments(cues: u64) -> Vec<Segment> {
    (1..=cues + 1)
        .map(|n| Segment::new(SegmentId::new(n), (n <= cues).then(|| format!("c{n}"))))
        .collect()
}

fn element(kind: &str, n: u64, name: &str, (x, y): (i32, i32), body: ElementKind) -> Element {
    Element::new(ElementId::new(kind, n), Placement::at(px(x), px(y)), body).with_name(name)
}

fn style(font: &str, size: i32, weight: u16) -> TextStyle {
    TextStyle {
        font: font.to_string(),
        size: px(size),
        weight,
        ..TextStyle::default()
    }
}

fn text(n: u64, name: &str, at: (i32, i32), markup: &str, style: TextStyle) -> Element {
    element(
        "text",
        n,
        name,
        at,
        ElementKind::Text(Text::new(markup, style)),
    )
}

fn rect(n: u64, name: &str, at: (i32, i32), size: (i32, i32), fill: ColorRef) -> Element {
    element(
        "rect",
        n,
        name,
        at,
        ElementKind::Rect(Rect::new((px(size.0), px(size.1)), fill, None, Coord::ZERO)),
    )
}

fn bound(element: Element, key: PropKey, text: &str, fallback: f64) -> Element {
    let expr = Expr::parse(text, key)
        .unwrap()
        .with_fallback(number(fallback));
    element.with_expr(key, expr)
}

fn image(n: u64, name: &str, at: (i32, i32), path: &str, width: i32) -> Element {
    element(
        "img",
        n,
        name,
        at,
        ElementKind::Image(Image::new(path, Some(px(width)), None)),
    )
}

fn scene(name: &str, cues: u64, elements: Vec<Element>) -> Scene {
    Scene::new(SceneId::parse(name).unwrap(), name.to_string(), elements)
        .with_segments(segments(cues))
}

fn literal(r: u8, g: u8, b: u8) -> ColorRef {
    Color::from_rgba8(r, g, b, 255).into()
}

fn talk_scenes() -> Vec<Scene> {
    let title = text(
        1,
        "title",
        (160, 140),
        "Export and play",
        style("DejaVu Sans", 96, 700),
    )
    .with_track(
        Property::X,
        vec![key(1, 0, 160.0), key(1, 800, 220.0), key(3, 500, 400.0)],
    );
    let bar = bound(
        rect(
            1,
            "bar",
            (96, 400),
            (600, 48),
            ColorRef::Named("accent".to_string()),
        ),
        PropKey::X,
        "spacing * 4",
        0.0,
    )
    .with_track(Property::Y, vec![key(2, 0, 400.0), key(2, 600, 600.0)]);
    let intro = scene("intro", 2, vec![title, bar]);

    let code = element(
        "code",
        1,
        "listing",
        (160, 160),
        ElementKind::Code(Code::new(
            "# Příliš žluťoučký kůň\ndef area(w, h):\n    return w * h  # \u{27ff}\n",
            "python",
            "base16-ocean.dark",
            TextStyle {
                font: "monospace".to_string(),
                size: px(48),
                ..TextStyle::default()
            },
        )),
    )
    .with_track(Property::Opacity, vec![key(1, 0, 0.0), key(1, 500, 1.0)]);
    let marker = rect(1, "marker", (120, 160), (12, 200), literal(150, 138, 224))
        .with_track(Property::Y, vec![key(2, 0, 160.0), key(2, 400, 400.0)]);
    let code = scene("code", 1, vec![marker, code]);

    let outro = scene(
        "outro",
        0,
        vec![
            image(1, "logo", (160, 160), "../export_talk_shared/logo.svg", 600),
            image(2, "drawing", (900, 160), "assets/drawing1.kra", 600),
            image(
                3,
                "again",
                (160, 700),
                "../export_talk_shared/logo.svg",
                300,
            )
            .with_track(Property::X, vec![key(1, 0, 160.0), key(1, 1000, 1200.0)]),
        ],
    );
    vec![intro, code, outro]
}

fn extras_scenes() -> Vec<Scene> {
    // The tests read these keys as `PHASE_END` and `PHASE_END_MS` (tests/support/mod.rs).
    // 6.283 is the fixture's number, close to τ but not τ.
    #[allow(clippy::approx_constant)]
    let phase = Variable {
        ty: VarType::Number,
        value: VarValue::Keys(vec![key(1, 0, 0.0), key(1, 3000, 6.283)]),
    };
    let dot = bound(
        element(
            "ellipse",
            1,
            "dot",
            (0, 0),
            ElementKind::Ellipse(Ellipse::new((px(60), px(60)), literal(233, 196, 106), None)),
        ),
        PropKey::Y,
        "wave(phase, 3)",
        0.0,
    );
    let group = element(
        "group",
        1,
        "g",
        (400, 500),
        ElementKind::Group(Group::default()),
    )
    .with_var("phase", phase)
    .with_children(vec![dot]);

    let sans = |size| style("DejaVu Sans", size, 400);
    let mut stack = Component::new("stack", px(300), px(200));
    stack.params = vec![
        Param::list(
            "items",
            VarType::Str,
            vec![Value::Str("one".into()), Value::Str("two".into())],
        ),
        Param::constant("gap", VarType::Number, number(10.0)),
    ];
    let cells = ["one", "two"]
        .iter()
        .enumerate()
        .flat_map(|(i, item)| {
            let n = i as u64;
            let y = 50 * i as i32;
            [
                rect(
                    2 + n,
                    &format!("cell{i}"),
                    (0, y),
                    (300, 40),
                    literal(63, 66, 77),
                ),
                text(2 + n, &format!("label{i}"), (12, y + 4), item, sans(28)),
            ]
        })
        .collect();
    let component = element(
        "component",
        1,
        "s",
        (1300, 300),
        ElementKind::Component(stack),
    )
    .with_children(cells);
    let step = text(1, "step", (160, 120), "Step {scene.step}", sans(64));
    // A bar over the whole talk, on both slides.
    let progress_bar = || {
        bound(
            rect(1, "bar", (160, 900), (10, 40), literal(150, 138, 224)),
            PropKey::W,
            "deck.progress * 1600",
            10.0,
        )
    };
    let waves = scene("waves", 1, vec![group, component, step, progress_bar()]);

    let progress = scene("progress", 0, vec![progress_bar()]);
    vec![waves, progress]
}

/// An animated component (feature 023, US5): `bars` with `n` stepping from 3 to 5 at one second
/// and the bars growing over two seconds, with the bake the editor stores for it.
fn animated_scenes() -> Vec<Scene> {
    use fairyflow_core::bake::{TimePoint, segment_points};
    use fairyflow_core::component::Output;
    use fairyflow_core::component::bake::{SegmentSamples, build_bake};
    let bars = |n: usize, h: f64| Output {
        children: (0..n)
            .map(|i| {
                Element::new(
                    ElementId::new("rect", i as u64 + 1),
                    Placement::at(px(i as i32 * 120), Coord::from_f64(400.0 - h).unwrap()),
                    ElementKind::Rect(Rect::new(
                        (px(100), Coord::from_f64(h).unwrap()),
                        literal(150, 138, 224),
                        None,
                        Coord::ZERO,
                    )),
                )
                .with_name(format!("bar{i}"))
            })
            .collect(),
        ports: Vec::new(),
        values: Vec::new(),
    };
    let points: Vec<TimePoint> = segment_points(2000, &[1000].into_iter().collect());
    let outputs: Vec<Output> = points
        .iter()
        .map(|p| {
            let t = p.ms();
            bars(if t < 1000.0 { 3 } else { 5 }, 100.0 + 200.0 * t / 2000.0)
        })
        .collect();
    let refs: Vec<&Output> = outputs.iter().collect();
    let mut component = Component::new("bars", px(600), px(400));
    component.params = vec![
        Param {
            name: "n".into(),
            ty: fairyflow_core::model::ParamType::Number,
            value: fairyflow_core::model::ParamValue::Scalar(VarValue::Keys(vec![
                key(1, 0, 3.0),
                Key {
                    ease: Ease::Step,
                    ..key(1, 1000, 5.0)
                },
            ])),
            choices: Vec::new(),
            carry: None,
        },
        Param {
            name: "grow".into(),
            ty: fairyflow_core::model::ParamType::Number,
            value: fairyflow_core::model::ParamValue::Scalar(VarValue::Keys(vec![
                key(1, 0, 100.0),
                key(1, 2000, 300.0),
            ])),
            choices: Vec::new(),
            carry: None,
        },
    ];
    component.bake = Some(build_bake(&[SegmentSamples {
        points: &points,
        outputs: &refs,
    }]));
    let element = element(
        "component",
        1,
        "b",
        (300, 300),
        ElementKind::Component(component),
    )
    .with_children(outputs[0].children.clone());
    vec![
        Scene::new(
            SceneId::parse("bars").unwrap(),
            "bars".to_string(),
            vec![element],
        )
        .with_segments(vec![
            Segment::new(SegmentId::new(1), None).with_min_ms(Some(2000)),
        ]),
    ]
}

fn project_files(scenes: Vec<Scene>, manifest_rest: &str) -> Files {
    // The fixtures must be a valid document.
    Document::new(Settings::default(), scenes.clone()).unwrap();
    let names: Vec<String> = scenes.iter().map(|s| format!("\"{}\"", s.name())).collect();
    let manifest = format!(
        "# Generated by crates/export/tests/fixtures.rs (UPDATE_FIXTURES=1).\n\
         schema_version = {SCHEMA_VERSION}\n\
         resolution = [1920, 1080]\n\
         scenes = [{}]\n{manifest_rest}",
        names.join(", ")
    );
    let mut files = Files::new();
    files.insert("project.toml".to_string(), manifest.into_bytes());
    for scene in &scenes {
        files.insert(
            format!("scenes/{}.json", scene.name()),
            write_scene(scene).into_bytes(),
        );
    }
    files
}

fn photo_png() -> Vec<u8> {
    let mut pixmap = tiny_skia::Pixmap::new(64, 64).unwrap();
    for (index, pixel) in pixmap.pixels_mut().iter_mut().enumerate() {
        let (x, y) = ((index % 64) as u8, (index / 64) as u8);
        *pixel = tiny_skia::ColorU8::from_rgba(x * 4, y * 4, 160, 255).premultiply();
    }
    pixmap.encode_png().unwrap()
}

const LOGO_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 200 100">
  <rect width="200" height="100" rx="12" fill="#225588"/>
  <circle cx="150" cy="40" r="26" fill="#ee9933"/>
  <image href="photo.png" x="18" y="14" width="56" height="56"/>
  <text x="18" y="90" font-family="DejaVu Sans Mono" font-size="16" fill="#ffffff">logo</text>
</svg>
"##;

const PROLOGUE: &str = r##"import math
from typing import Annotated

import fairyflow as ff
from fairyflow import Rect, Text


@ff.function
def wave(phase, n):
    return math.sin(phase * n) * 100


@ff.component
def stack(c, items: list[str] = ["one", "two"], gap: Annotated[float, ff.range(0, 80)] = 10.0):
    y = 0
    for i, item in enumerate(items):
        c.add(Rect(w=c.w, h=40, fill="#3f424d", name=f"cell{i}"), at=(0, y))
        c.add(Text(item, name=f"label{i}"), at=(12, y + 4))
        y += 40 + gap
"##;

/// Every generated file, relative to the fixtures folder.
fn generated() -> Files {
    let read = |path: &str| std::fs::read(fixtures().join(path)).unwrap();
    let mut talk = project_files(
        talk_scenes(),
        "\n[fonts]\npaths = [\"fonts\"]\nmonospace = \"DejaVu Sans Mono\"\n\
         \n[constants]\naccent = { color = \"#e9c46aff\" }\nspacing = 24\n",
    );
    for font in ["DejaVuSans-Bold.ttf", "DejaVuSansMono.ttf"] {
        talk.insert(format!("fonts/{font}"), read(&format!("fonts/{font}")));
    }
    talk.insert(
        "assets/drawing1.kra".to_string(),
        read("content/drawing.kra"),
    );

    let mut extras = project_files(extras_scenes(), "\n[fonts]\npaths = [\"../fonts\"]\n");
    extras.insert("prologue.py".to_string(), PROLOGUE.as_bytes().to_vec());

    let animated = project_files(animated_scenes(), "\n[fonts]\npaths = [\"../fonts\"]\n");

    let mut all = Files::new();
    for (path, bytes) in animated {
        all.insert(format!("export_animated/{path}"), bytes);
    }
    for (path, bytes) in talk {
        all.insert(format!("export_talk/{path}"), bytes);
    }
    for (path, bytes) in extras {
        all.insert(format!("export_extras/{path}"), bytes);
    }
    all.insert(
        "export_talk_shared/logo.svg".to_string(),
        LOGO_SVG.as_bytes().to_vec(),
    );
    all.insert("export_talk_shared/photo.png".to_string(), photo_png());
    all
}

#[test]
fn the_committed_fixtures_are_current() {
    let update = std::env::var_os("UPDATE_FIXTURES").is_some();
    for (path, bytes) in generated() {
        let file = fixtures().join(&path);
        if update {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, &bytes).unwrap();
        } else {
            let found = std::fs::read(&file).unwrap_or_default();
            assert!(
                found == bytes,
                "{path} is out of date; run with UPDATE_FIXTURES=1"
            );
        }
    }
}
