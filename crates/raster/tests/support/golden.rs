//! Pixel-exact comparison against reference images in tests/fixtures/golden/.
//! Run with `UPDATE_GOLDEN=1` to rewrite references, then review the images.

use fairyflow_raster::RenderContext;
use std::path::PathBuf;
use tiny_skia::Pixmap;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

/// A context using only the fixture fonts, so results never depend on the machine.
pub fn test_context() -> RenderContext {
    RenderContext::new(&[fixtures().join("fonts")], false)
}

pub fn assert_golden(name: &str, actual: &Pixmap) {
    let path = fixtures().join("golden").join(format!("{name}.png"));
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

/// The style of test texts: the fixture's sans font, as project defaults used to give.
#[allow(dead_code)]
pub fn text_style() -> fairyflow_core::TextStyle {
    fairyflow_core::TextStyle {
        font: "DejaVu Sans".to_string(),
        ..fairyflow_core::TextStyle::default()
    }
}

/// The style of test code: the fixture's monospaced font.
#[allow(dead_code)]
pub fn code_style() -> fairyflow_core::TextStyle {
    fairyflow_core::TextStyle {
        font: "DejaVu Sans Mono".to_string(),
        ..fairyflow_core::style::code_text_style()
    }
}
