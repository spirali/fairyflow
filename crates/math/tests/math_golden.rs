//! Formulas look the same from release to release (feature 031, FR-031). The golden image is
//! reviewed by eye when it is written: run with `UPDATE_GOLDEN=1`.

mod support;

use fairyflow_math::TypstTypesetter;
use fairyflow_raster::Typesetter;
use std::path::PathBuf;
use support::{Project, context, draw, math};
use tiny_skia::Pixmap;

fn assert_golden(name: &str, actual: &Pixmap) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/goldens")
        .join(format!("{name}.png"));
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        actual.save_png(&path).expect("write golden image");
        return;
    }
    let expected =
        Pixmap::load_png(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    if expected.data() != actual.data() {
        let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.actual.png"));
        actual.save_png(&out).expect("write actual image");
        panic!(
            "{name} differs from its golden image; actual written to {}",
            out.display()
        );
    }
}

#[test]
fn formulas_match_their_golden_image() {
    let mut inner = math(6, "text(fill: #rgb(\"#ff3b30\"), a) + b", (700, 300), 56);
    inner["color"] = "#4aa3ff".into();
    let styled = serde_json::json!({
        "id": "math7", "kind": "math", "source": "sum_(k=1)^n k = (n(n+1))/2",
        "x": 700, "y": 430, "style": "body",
    });
    let elements = vec![
        math(
            1,
            "x = (-b plus.minus sqrt(b^2 - 4 a c)) / (2 a)",
            (60, 40),
            48,
        ),
        math(2, "x_1^2 + y_(i j)^(n+1) = root(3, z)", (60, 190), 48),
        math(3, "mat(a, b; c, d)", (60, 300), 48),
        math(4, "a &= b + c \\ &= d", (60, 470), 48),
        math(5, "alpha beta Gamma Omega", (60, 620), 48),
        inner,
        styled,
        // A character the math font does not have shows its placeholder.
        math(8, "a 😀 b", (700, 40), 56),
    ];
    let project = Project::new(
        "[styles.body]\nbase = \"text\"\ncolor = \"#1f3a93\"\nsize = 40\n",
        &[elements],
    );
    let mut document = project.document();
    // On white, so that the style's dark blue shows.
    let mut settings = document.settings().clone();
    settings.background = fairyflow_core::Color::from_rgba8(0xf4, 0xf4, 0xf6, 0xff).into();
    for element in [1, 2, 3, 4, 5, 8] {
        let id = fairyflow_core::ElementId::new("math", element);
        let scene = document.scenes()[0].id().clone();
        let found = document.scenes()[0].element(&id).unwrap();
        let mut own = found.own().clone();
        own.color = Some(fairyflow_core::Color::from_rgba8(0x15, 0x16, 0x1a, 0xff).into());
        let style = found.style().map(str::to_string);
        document
            .apply(fairyflow_core::Op::SetElementStyle {
                scene,
                id,
                style,
                own,
            })
            .unwrap();
    }
    document
        .apply(fairyflow_core::Op::SetProjectSettings { settings })
        .unwrap();
    let drawn = draw(&context(), &document, &document.scenes()[0]);
    assert_golden("formulas", &drawn);
}

#[test]
fn the_same_source_always_gives_the_same_drawing() {
    let source = "integral_0^1 sqrt(x) dif x = 2/3";
    let typeset = || {
        TypstTypesetter::new()
            .typeset(source, Box::new(|_| {}))
            .unwrap()
    };
    assert_eq!(typeset(), typeset());
}
