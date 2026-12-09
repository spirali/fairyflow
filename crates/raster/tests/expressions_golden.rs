//! Scenes built from expressions and variables render the same pixels from release to release
//! (feature 017, SC-003). Each golden image is reviewed by eye when it is first written.

#[path = "support/golden.rs"]
#[allow(dead_code)]
mod golden;

use fairyflow_core::expr::Expr;
use fairyflow_core::{
    Color, Coord, Ease, Element, ElementId, ElementKind, Ellipse, Group, Image, Key, Node, Path,
    Placement, PropKey, Ratio, Rect, Scene, SceneId, Segment, SegmentId, Settings, Shape, Stroke,
    Text, Transform, Value, VarType, VarValue, Variable, evaluate,
};
use fairyflow_raster::render;
use golden::{assert_golden, test_context};

fn c(v: i32) -> Coord {
    Coord::from_pixels(v)
}

fn number(v: f64) -> Value {
    Value::Number(Ratio::from_f64(v).unwrap())
}

fn bound(element: Element, key: PropKey, text: &str) -> Element {
    element.with_expr(
        key,
        Expr::parse(text, key).unwrap().with_fallback(number(0.0)),
    )
}

/// A clock: a face, an hour hand and a minute hand turned about their bottom centers by a
/// variable that goes from 3 to 6 hours in a second, and a readout of it.
fn clock() -> Element {
    let face = Element::new(
        ElementId::new("ellipse", 1),
        Placement::at(c(0), c(0)),
        ElementKind::Ellipse(Ellipse::new(
            (c(400), c(400)),
            Color::from_rgba8(240, 240, 240, 255),
            None,
        )),
    );
    let hand = |n: u64, w: i32, h: i32, shade: u8, rotation: &str| {
        bound(
            Element::new(
                ElementId::new("rect", n),
                Placement::at(c(200 - w / 2), c(200 - h)),
                ElementKind::Rect(Rect::new(
                    (c(w), c(h)),
                    Color::from_rgba8(shade, shade, shade, 255),
                    None,
                    c(0),
                )),
            )
            .with_transform(
                Transform::identity().with_pivot((Ratio::from_f64(0.5).unwrap(), Ratio::ONE)),
            ),
            PropKey::Rotation,
            rotation,
        )
    };
    let readout = Element::new(
        ElementId::new("text", 1),
        Placement::at(c(150), c(430)),
        ElementKind::Text(Text::new(
            "{hours:.0f}:00",
            fairyflow_core::TextStyle {
                size: c(40),
                ..golden::text_style()
            },
        )),
    );
    let hours = Variable {
        ty: VarType::Number,
        value: VarValue::Keys(vec![
            Key {
                seg: SegmentId::new(1),
                at: 0,
                v: number(3.0),
                ease: Ease::Linear,
            },
            Key {
                seg: SegmentId::new(1),
                at: 1000,
                v: number(6.0),
                ease: Ease::Linear,
            },
        ]),
    };
    Element::new(
        ElementId::new("group", 1),
        Placement::at(c(100), c(40)),
        ElementKind::Group(Group::default()),
    )
    .with_name("clock")
    .with_var("hours", hours)
    .with_children(vec![
        face,
        hand(1, 14, 110, 40, "hours * 30"),
        hand(2, 8, 170, 120, "hours * 360"),
        readout,
    ])
}

fn scene() -> Scene {
    Scene::new(
        SceneId::parse("clock").unwrap(),
        "clock".to_string(),
        vec![clock()],
    )
    .with_segments(vec![Segment::new(SegmentId::new(1), None)])
}

#[test]
fn the_clock_reads_its_variable_at_the_start_middle_and_end() {
    let context = test_context();
    let settings = Settings::default();
    let scene = scene();
    for (name, ms) in [
        ("clock_start", 0.0),
        ("clock_middle", 500.0),
        ("clock_end", 1000.0),
    ] {
        let resolved = evaluate(&scene, &settings, 0, ms, &context);
        assert!(
            resolved.diagnostics.is_empty(),
            "{:?}",
            resolved.diagnostics
        );
        assert_golden(name, &render(&context, &resolved, &settings, 960, None));
    }
}

// ---- attached arrows and a dot on a path --------------------------------------------

fn stroke() -> Option<Stroke> {
    Some(Stroke::solid(Color::from_rgba8(230, 230, 230, 255), c(3)))
}

fn pair(element: Element, key: PropKey, text: &str) -> Element {
    element.with_expr(
        key,
        Expr::parse(text, key)
            .unwrap()
            .with_fallback(Value::Point(Coord::ZERO, Coord::ZERO)),
    )
}

fn arrow() -> Element {
    let path = Path::new(
        Shape::new(
            vec![Node::corner(c(0), c(0)), Node::corner(c(10), c(10))],
            false,
        ),
        None::<fairyflow_core::Paint>,
        stroke(),
    )
    .with_heads(
        fairyflow_core::path_end::Head::none(),
        fairyflow_core::path_end::Head::triangle(),
    )
    .with_end(Some(fairyflow_core::path_end::PathEnd::at(c(10), c(10))));
    let arrow = Element::new(
        ElementId::new("path", 1),
        Placement::at(c(0), c(0)),
        ElementKind::Path(path),
    )
    .with_name("arrow");
    let arrow = pair(
        arrow,
        PropKey::Pos,
        "holder.box.edge_toward(circle.center, 8)",
    );
    pair(
        arrow,
        PropKey::End,
        "circle.edge_toward(holder.box.center, 8)",
    )
}

fn attached(box_x: i32, box_y: i32, turn: i32) -> Scene {
    let boxed = Element::new(
        ElementId::new("rect", 1),
        Placement::at(c(box_x), c(box_y)),
        ElementKind::Rect(Rect::new(
            (c(160), c(90)),
            Color::from_rgba8(40, 138, 224, 255),
            None,
            c(8),
        )),
    )
    .with_name("box");
    let circle = Element::new(
        ElementId::new("ellipse", 1),
        Placement::at(c(560), c(120)),
        ElementKind::Ellipse(Ellipse::new(
            (c(160), c(160)),
            Color::from_rgba8(224, 138, 40, 255),
            None,
        )),
    )
    .with_name("circle");
    // The box sits in a group that may be turned; the arrow reads it in the slide's space.
    let holder = Element::new(
        ElementId::new("group", 1),
        Placement::at(c(0), c(0)),
        ElementKind::Group(Group::default()),
    )
    .with_name("holder")
    .with_transform(Transform::new(Ratio::ONE, Ratio::ONE, c(turn), Ratio::ONE))
    .with_children(vec![boxed]);
    Scene::new(
        SceneId::parse("attach").unwrap(),
        "attach".to_string(),
        vec![holder, circle, arrow()],
    )
}

#[test]
fn an_arrow_stays_short_of_both_outlines_wherever_the_box_is() {
    let context = test_context();
    let settings = Settings::default();
    for (name, scene) in [
        ("attach_left", attached(80, 130, 0)),
        ("attach_below", attached(260, 330, 0)),
        ("attach_turned", attached(180, 120, 30)),
    ] {
        let resolved = evaluate(&scene, &settings, 0, 0.0, &context);
        assert!(
            resolved.diagnostics.is_empty(),
            "{name}: {:?}",
            resolved.diagnostics
        );
        assert_golden(name, &render(&context, &resolved, &settings, 960, None));
    }
}

fn riding() -> Scene {
    let route = Element::new(
        ElementId::new("path", 1),
        Placement::at(c(120), c(100)),
        ElementKind::Path(Path::new(
            Shape::new(
                vec![
                    Node::corner(c(0), c(0)),
                    Node::new(
                        (c(400), c(0)),
                        Some((c(-120), c(0))),
                        Some((c(120), c(0))),
                        true,
                    ),
                    Node::corner(c(400), c(300)),
                ],
                false,
            ),
            None::<fairyflow_core::Paint>,
            stroke(),
        )),
    )
    .with_name("route");
    let dot = pair(
        Element::new(
            ElementId::new("ellipse", 1),
            Placement::at(c(0), c(0)),
            ElementKind::Ellipse(Ellipse::new(
                (c(24), c(24)),
                Color::from_rgba8(224, 80, 80, 255),
                None,
            )),
        )
        .with_name("dot")
        .with_transform(
            Transform::identity().with_origin(Some(fairyflow_core::Origin::Fraction(
                Ratio::from_f64(0.5).unwrap(),
                Ratio::from_f64(0.5).unwrap(),
            ))),
        ),
        PropKey::Pos,
        "route.at(progress)",
    );
    let progress = Variable {
        ty: VarType::Number,
        value: VarValue::Keys(vec![
            Key {
                seg: SegmentId::new(1),
                at: 0,
                v: number(0.0),
                ease: Ease::Linear,
            },
            Key {
                seg: SegmentId::new(1),
                at: 1000,
                v: number(1.0),
                ease: Ease::Linear,
            },
        ]),
    };
    Scene::new(
        SceneId::parse("ride").unwrap(),
        "ride".to_string(),
        vec![route, dot],
    )
    .with_vars([("progress".to_string(), progress)].into())
    .with_segments(vec![Segment::new(SegmentId::new(1), None)])
}

#[test]
fn a_dot_rides_the_path_as_progress_goes_from_zero_to_one() {
    let context = test_context();
    let settings = Settings::default();
    let scene = riding();
    for (name, ms) in [
        ("path_dot_start", 0.0),
        ("path_dot_middle", 500.0),
        ("path_dot_end", 1000.0),
    ] {
        let resolved = evaluate(&scene, &settings, 0, ms, &context);
        assert!(
            resolved.diagnostics.is_empty(),
            "{name}: {:?}",
            resolved.diagnostics
        );
        assert_golden(name, &render(&context, &resolved, &settings, 960, None));
    }
}

// ---- a caption under an image ----------------------------------------------------------

/// A text placed under an image by an expression on the image's bottom center (the former
/// relation scene "text under image").
#[test]
fn a_caption_follows_the_bottom_of_an_image() {
    let root =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/content");
    let context = test_context();
    context.set_project_root(root);
    let settings = Settings::default();
    let image = Element::new(
        ElementId::new("img", 1),
        Placement::at(c(200), c(100)),
        ElementKind::Image(Image::new("gradient.png", Some(c(400)), Some(c(300)))),
    );
    let caption = pair(
        Element::new(
            ElementId::new("text", 1),
            Placement::at(c(0), c(0)),
            ElementKind::Text(Text::new("Caption", golden::text_style())),
        ),
        PropKey::Pos,
        "ids.img1.bottom_left + (0, 20)",
    );
    let scene = Scene::new(
        SceneId::parse("caption").unwrap(),
        "caption".to_string(),
        vec![image, caption],
    )
    .with_segments(vec![Segment::new(SegmentId::new(1), None)]);
    let resolved = evaluate(&scene, &settings, 0, 0.0, &context);
    assert!(
        resolved.diagnostics.is_empty(),
        "{:?}",
        resolved.diagnostics
    );
    assert_golden(
        "caption_under_image",
        &render(&context, &resolved, &settings, 960, None),
    );
}

// ---- a Python function, rendered from its baked results (feature 021) ------------------

/// `double(x)` is `2 * x`, standing in for a Python function.
struct Double;

impl fairyflow_core::Calls for Double {
    fn call(
        &self,
        _: &fairyflow_core::CallSite,
        name: &str,
        args: &[fairyflow_core::expr::EvalValue],
        _: fairyflow_core::Moment,
        _: &mut dyn fairyflow_core::Reader,
    ) -> Result<fairyflow_core::expr::EvalValue, fairyflow_core::expr::Problem> {
        match (name, args) {
            ("double", [fairyflow_core::expr::EvalValue::Number(n)]) => {
                Ok(fairyflow_core::expr::EvalValue::Number(n * 2.0))
            }
            _ => Err(fairyflow_core::expr::Problem::MissingFunction(
                name.to_string(),
            )),
        }
    }
    fn has(&self, name: &str) -> bool {
        name == "double"
    }
}

fn function_scene() -> Scene {
    let swatch = |n: u64, name: &str, x: i32, y: i32, shade: [u8; 3]| {
        Element::new(
            ElementId::new("rect", n),
            Placement::at(c(x), c(y)),
            ElementKind::Rect(Rect::new(
                (c(120), c(120)),
                Color::from_rgba8(shade[0], shade[1], shade[2], 255),
                None,
                c(12),
            )),
        )
        .with_name(name)
    };
    let driver = swatch(2, "driver", 0, 300, [90, 90, 110]).with_track(
        fairyflow_core::Property::X,
        vec![
            Key {
                seg: SegmentId::new(1),
                at: 0,
                v: number(0.0),
                ease: Ease::Linear,
            },
            Key {
                seg: SegmentId::new(1),
                at: 1000,
                v: number(300.0),
                ease: Ease::Linear,
            },
        ],
    );
    let mover = bound(
        swatch(1, "mover", 0, 80, [226, 120, 60]),
        PropKey::X,
        "double(driver.x) + 40",
    );
    Scene::new(
        SceneId::parse("fn").unwrap(),
        "fn".to_string(),
        vec![mover, driver],
    )
    .with_segments(vec![Segment::new(SegmentId::new(1), None)])
}

#[test]
fn a_function_bound_property_renders_from_its_bake_at_a_cue() {
    use fairyflow_core::bake::{BakedCalls, bake_scene};
    let context = test_context();
    let settings = Settings::default();
    let scene = function_scene();
    let place = fairyflow_core::Place::alone(&scene);
    let (baked, report) = bake_scene(&scene, &settings, &context, &Double, &place, &mut |_, _| {});
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let baked_calls = BakedCalls { baked: &baked };
    let resolved = fairyflow_core::evaluate_with(
        &scene,
        &settings,
        0,
        500.0,
        &context,
        &baked_calls,
        &place,
        false,
    );
    assert!(
        resolved.diagnostics.is_empty(),
        "{:?}",
        resolved.diagnostics
    );
    // Half way: the driver is at 150, so the mover is at 2 * 150 + 40.
    let mover = resolved.get(&ElementId::new("rect", 1)).unwrap();
    assert_eq!(mover.local.x, 340.0);
    // The live host gives the same picture.
    let live = fairyflow_core::evaluate_with(
        &scene, &settings, 0, 500.0, &context, &Double, &place, false,
    );
    assert_eq!(live, resolved);
    assert_golden(
        "function_bake_middle",
        &render(&context, &resolved, &settings, 960, None),
    );
}
