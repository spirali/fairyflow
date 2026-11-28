//! Styled elements draw the same pixels from release to release (feature 028, SC-004). The golden
//! image is reviewed by eye when it is first written.

#[path = "support/golden.rs"]
#[allow(dead_code)]
mod golden;
#[path = "support/styled.rs"]
mod styled;

use fairyflow_core::evaluate;
use fairyflow_raster::render;
use golden::{assert_golden, test_context};

#[test]
fn styled_elements_match_their_golden_image() {
    let (context, settings) = (test_context(), styled::settings());
    let resolved = evaluate(&styled::scene(), &settings, 0, 0.0, &context);
    let drawn = render(&context, &resolved, &settings, 960, None);
    assert_golden("styles", &drawn);
}
