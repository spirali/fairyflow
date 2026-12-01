//! Typeset formulas are kept and shared (feature 031, US4): what typesets, how much is held, and
//! that what is drawn never depends on it.

mod support;

use fairyflow_core::{Calls, Coord, Document, ElementId, ElementKind, NoCalls, Op, Placement};
use fairyflow_export::{Request, export_package};
use fairyflow_math::TypstTypesetter;
use fairyflow_raster::formula::{FORMULA_CACHE_BYTES, FORMULA_CACHE_ENTRIES};
use fairyflow_raster::{RenderContext, TypesetFormula};
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::Duration;
use support::{Project, context, draw, math};

fn thirty() -> Vec<serde_json::Value> {
    (0..30)
        .map(|i| {
            let source = format!("sum_(k=1)^({}) k^2", i + 2);
            let at = (20 + (i % 6) * 200, 20 + (i / 6) * 120);
            math(i as usize + 1, &source, at, 24)
        })
        .collect()
}

fn draw_first(context: &RenderContext, document: &Document) -> tiny_skia::Pixmap {
    draw(context, document, &document.scenes()[0])
}

#[test]
fn moving_playing_and_restyling_typeset_nothing() {
    let project = Project::new("", &[thirty()]);
    let mut document = project.document();
    let context = context();
    draw_first(&context, &document);
    assert_eq!(context.formula_typeset_count(), 30);
    let scene = document.scenes()[0].id().clone();
    let id = ElementId::new("math", 1);
    for step in 0..5 {
        let at = |v: i32| Coord::from_f64(f64::from(v + step * 7)).unwrap();
        document
            .apply(Op::SetPlacement {
                scene: scene.clone(),
                id,
                placement: Placement::at(at(100), at(80)),
            })
            .unwrap();
        let mut own = document.scenes()[0].element(&id).unwrap().own().clone();
        own.color = Some(fairyflow_core::Color::from_rgba8(200, step as u8, 0, 255).into());
        own.size = Some(fairyflow_core::NumberRef::Literal(at(30)));
        document
            .apply(Op::SetElementStyle {
                scene: scene.clone(),
                id,
                style: None,
                own,
            })
            .unwrap();
        // A moment of playback, as scrubbing reaches it.
        let resolved = fairyflow_core::evaluate(
            &document.scenes()[0],
            document.settings(),
            0,
            f64::from(step * 100),
            &context,
        );
        fairyflow_raster::render(&context, &resolved, document.settings(), 640, None);
    }
    assert_eq!(context.formula_typeset_count(), 30);
}

#[test]
fn one_source_is_typeset_once_whatever_its_color_size_and_scene() {
    let mut large = math(1, "e^(i pi) + 1 = 0", (10, 10), 96);
    large["color"] = "red".into();
    let project = Project::new(
        "",
        &[vec![math(1, "e^(i pi) + 1 = 0", (10, 10), 24)], vec![large]],
    );
    let document = project.document();
    let context = context();
    for scene in document.scenes() {
        draw(&context, &document, scene);
    }
    assert_eq!(context.formula_typeset_count(), 1);
}

#[test]
fn a_new_source_is_typeset_and_shown_and_a_broken_one_only_once() {
    let project = Project::new("", &[vec![math(1, "x^2", (10, 10), 96)]]);
    let mut document = project.document();
    let context = context();
    let before = draw_first(&context, &document);
    let scene = document.scenes()[0].id().clone();
    let id = ElementId::new("math", 1);
    let set = |document: &mut Document, source: &str| {
        let ElementKind::Math(math) = document.scenes()[0].element(&id).unwrap().kind() else {
            panic!("a formula");
        };
        let kind = ElementKind::Math(math.with_source(source));
        document
            .apply(Op::SetElementKind {
                scene: scene.clone(),
                id,
                kind,
            })
            .unwrap();
    };
    set(&mut document, "x^3");
    assert_ne!(draw_first(&context, &document).data(), before.data());
    assert_eq!(context.formula_typeset_count(), 2);
    // What a file may hold, though no edit can make it.
    set(&mut document, "foo(3)");
    for _ in 0..10 {
        draw_first(&context, &document);
    }
    assert_eq!(context.formula_typeset_count(), 3);
}

#[test]
fn a_cold_cache_a_warm_one_and_a_late_result_draw_the_same() {
    let project = Project::new("", &[vec![math(1, "integral_0^1 x dif x", (10, 10), 96)]]);
    let document = project.document();
    let cold = draw_first(&context(), &document);
    let (release, gate) = channel();
    let slow = RenderContext::new(&[], false);
    slow.set_typesetter(Some(Arc::new(TypstTypesetter::with_gate(
        Duration::from_millis(20),
        gate,
    ))));
    let (landed, ready) = channel();
    slow.set_formula_listener(Some(Arc::new(move || {
        let _ = landed.send(());
    })));
    // The placeholder, while the formula is pending.
    assert_ne!(draw_first(&slow, &document).data(), cold.data());
    release.send(()).unwrap();
    ready.recv_timeout(Duration::from_secs(60)).unwrap();
    assert_eq!(draw_first(&slow, &document).data(), cold.data());
    assert_eq!(draw_first(&slow, &document).data(), cold.data());
}

#[test]
fn the_cache_stays_within_its_bounds_and_drops_what_was_not_used() {
    let context = context();
    let pinned = TypesetFormula {
        svg: "<svg xmlns='http://www.w3.org/2000/svg' width='1' height='1'/>".to_string(),
        width: 1.0,
        height: 1.0,
        baseline: 1.0,
    };
    context.pin_formula("pinned".to_string(), pinned).unwrap();
    let source = |i: usize| format!("x_({i})");
    const KEPT: &str = "y = k";
    context.formula(KEPT);
    for i in 0..10_000 {
        context.formula(&source(i));
        if i % 500 == 0 {
            context.formula(KEPT);
        }
    }
    let (entries, bytes) = context.formula_cache_size();
    assert!(entries <= FORMULA_CACHE_ENTRIES, "{entries} entries");
    assert!(bytes <= FORMULA_CACHE_BYTES, "{bytes} bytes");
    let typeset = context.formula_typeset_count();
    assert_eq!(typeset, 10_001);
    context.formula(KEPT);
    assert!(context.formula("pinned").is_ok());
    assert_eq!(context.formula_typeset_count(), typeset);
    context.formula(&source(1));
    assert_eq!(context.formula_typeset_count(), typeset + 1);
}

#[test]
fn export_typesets_and_stores_each_formula_once() {
    let sources = ["a", "b^2", "sqrt(c)"];
    let scene = |offset: usize| -> Vec<serde_json::Value> {
        (0..6)
            .map(|i| {
                math(
                    i + 1,
                    sources[(i + offset) % 3],
                    (10, 10 + 100 * i as i32),
                    40,
                )
            })
            .collect()
    };
    let project = Project::new("", &[scene(0), scene(1)]);
    let document = project.document();
    let calls: &dyn Calls = &NoCalls;
    let report = export_package(&Request {
        document: &document,
        root: &project.root,
        target: None,
        calls,
        stale: &[],
        interrupted: &|| false,
        system_fonts: false,
    })
    .unwrap();
    assert_eq!(report.formulas_typeset, 3);
    let package = fairyflow_package::read(&std::fs::read(report.path).unwrap()).unwrap();
    assert_eq!(package.manifest.formulas.len(), 3);
    assert_eq!(package.formulas.len(), 3);
}
