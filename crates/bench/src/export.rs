//! Exporting a 30-scene talk and starting the player on it (feature 014; SC-002, SC-003).

use anyhow::{Context, Result};
use fairyflow_core::bake::{bake_scene, has_calls};
use fairyflow_core::expr::{EvalValue, Problem};
use fairyflow_core::{
    CallSite, Calls, Code, Color, Coord, Document, Ease, Element, ElementId, ElementKind, Expr,
    Image, Key, Moment, Placement, PropKey, Property, Ratio, Reader, Rect, Scene, SceneId, Segment,
    SegmentId, Settings, Text, TextStyle, Value,
};
use fairyflow_export::{Request, export_package, export_pdf};
use fairyflow_player::{LoadedTalk, Player};
use fairyflow_raster::RenderContext;
use serde_json::{Value as Json, json};
use std::path::Path;
use std::time::Instant;

const SCENES: u64 = 30;
const CUES: u64 = 3;
const PACKAGE_LIMIT_S: f64 = 30.0;
const PDF_LIMIT_S: f64 = 60.0;
const START_LIMIT_S: f64 = 3.0;

/// A function as quick as one in Rust.
struct Sine;

impl Calls for Sine {
    fn call(
        &self,
        _: &CallSite,
        _: &str,
        args: &[EvalValue],
        _: Moment,
        _: &mut dyn Reader,
    ) -> Result<EvalValue, Problem> {
        match args {
            [EvalValue::Number(x)] => Ok(EvalValue::Number(300.0 + 100.0 * (x / 50.0).sin())),
            _ => Err(Problem::Type("sine takes a number".to_string())),
        }
    }

    fn has(&self, _: &str) -> bool {
        true
    }
}

fn px(value: i32) -> Coord {
    Coord::from_pixels(value)
}

fn number(value: f64) -> Value {
    Value::Number(Ratio::from_f64(value).expect("a finite number"))
}

fn key(segment: u64, at: u32, value: f64) -> Key {
    Key {
        seg: SegmentId::new(segment),
        at,
        v: number(value),
        ease: Ease::EaseInOut,
    }
}

fn element(prefix: &str, n: u64, (x, y): (i32, i32), kind: ElementKind) -> Element {
    Element::new(ElementId::new(prefix, n), Placement::at(px(x), px(y)), kind)
}

fn scene(index: u64) -> Result<Scene> {
    let style = TextStyle {
        font: "DejaVu Sans".to_string(),
        size: px(64),
        ..TextStyle::default()
    };
    let code: String = (0..16)
        .map(|i| format!("let value{i} = {};\n", index * 100 + i))
        .collect();
    let mut moving = element(
        "rect",
        1,
        (100, 500),
        ElementKind::Rect(Rect::new(
            (px(80), px(80)),
            Color::from_rgba8(150, 138, 224, 255),
            None,
            px(8),
        )),
    );
    let keys = (1..=CUES)
        .flat_map(|s| {
            let from = 100.0 + 400.0 * (s - 1) as f64;
            [key(s, 0, from), key(s, 1000, from + 400.0)]
        })
        .collect();
    moving = moving.with_track(Property::X, keys);
    if index.is_multiple_of(3) {
        let expr = Expr::parse("sine(ids.rect1.x)", PropKey::Y)
            .context("the binding parses")?
            .with_fallback(number(500.0));
        let follower = element(
            "rect",
            2,
            (900, 500),
            ElementKind::Rect(Rect::new(
                (px(80), px(80)),
                Color::from_rgba8(233, 196, 106, 255),
                None,
                Coord::ZERO,
            )),
        )
        .with_expr(PropKey::Y, expr);
        return Ok(finish(index, vec![moving, follower], style, code));
    }
    Ok(finish(index, vec![moving], style, code))
}

fn finish(index: u64, mut elements: Vec<Element>, style: TextStyle, code: String) -> Scene {
    elements.extend([
        element(
            "text",
            1,
            (100, 60),
            ElementKind::Text(Text::new(format!("Scene number {index}"), style)),
        ),
        element(
            "code",
            1,
            (100, 180),
            ElementKind::Code(Code::new(
                code,
                "rust",
                fairyflow_core::model::BUILTIN_THEME,
                TextStyle {
                    font: "DejaVu Sans Mono".to_string(),
                    size: px(18),
                    ..TextStyle::default()
                },
            )),
        ),
        element(
            "img",
            1,
            (1200, 80),
            ElementKind::Image(Image::new("background.png", Some(px(600)), None)),
        ),
        element(
            "img",
            2,
            (1200, 600),
            ElementKind::Image(Image::new("shape.svg", Some(px(500)), None)),
        ),
    ]);
    let name = format!("scene{index}");
    Scene::new(SceneId::parse(&name).expect("a valid ID"), name, elements).with_segments(
        (1..=CUES + 1)
            .map(|n| Segment::new(SegmentId::new(n), (n <= CUES).then(|| format!("c{n}"))))
            .collect(),
    )
}

pub fn run(fixtures: &Path) -> Result<Json> {
    let folder = tempfile::tempdir()?;
    let root = folder.path();
    std::fs::copy(
        fixtures.join("bench/background.png"),
        root.join("background.png"),
    )?;
    std::fs::copy(fixtures.join("content/shape.svg"), root.join("shape.svg"))?;
    let mut settings = Settings::default();
    settings.fonts.paths = vec![
        fixtures
            .join("fonts")
            .canonicalize()?
            .to_string_lossy()
            .into_owned(),
    ];
    let scenes = (0..SCENES).map(scene).collect::<Result<Vec<_>>>()?;
    let document = Document::new(settings, scenes)?;
    let request = Request {
        document: &document,
        root,
        target: None,
        calls: &Sine,
        stale: &[],
        interrupted: &|| false,
        system_fonts: true,
    };

    let (context, _) = RenderContext::for_project(root, &document.settings().fonts, true);
    let start = Instant::now();
    let mut baked = 0;
    for scene in document.scenes().iter().filter(|s| has_calls(s)) {
        let (_, report) = bake_scene(
            scene,
            document.settings(),
            &context,
            &Sine,
            &document.place_for(scene),
            &mut |_, _| {},
        );
        anyhow::ensure!(
            report.failures.is_empty(),
            "the bake failed: {:?}",
            report.failures.first()
        );
        baked += 1;
    }
    let bake_s = start.elapsed().as_secs_f64();

    let start = Instant::now();
    let package = export_package(&request)?;
    let package_s = start.elapsed().as_secs_f64();
    let start = Instant::now();
    let pdf = export_pdf(&request)?;
    let pdf_s = start.elapsed().as_secs_f64();

    // Reading the file, loading the talk and drawing its first frame, as `fairyflow play` does
    // before the window shows the slide.
    let start = Instant::now();
    let talk = LoadedTalk::from_bytes(&std::fs::read(&package.path)?)?;
    let player = Player::new(talk, 0);
    std::hint::black_box(player.talk.still(player.frame_moment(), 1920, 1080));
    let start_s = start.elapsed().as_secs_f64();

    Ok(json!({
        "scenes": package.scenes,
        "stops": package.stops,
        "scenes_with_calls": baked,
        "calls": package.calls,
        "bake_s": bake_s,
        "package_s": package_s,
        "package_bytes": package.bytes,
        "pdf_s": pdf_s,
        "pdf_pages": pdf.stops,
        "pdf_bytes": pdf.bytes,
        "player_first_frame_s": start_s,
        "gate": {
            "package_s": PACKAGE_LIMIT_S,
            "pdf_s": PDF_LIMIT_S,
            "player_first_frame_s": START_LIMIT_S,
            "passed": package_s < PACKAGE_LIMIT_S
                && pdf_s < PDF_LIMIT_S
                && start_s < START_LIMIT_S,
        },
    }))
}
