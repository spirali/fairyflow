//! What a window was last sent, so that an unchanged value is not sent again.

use crate::protocol::{PanelView, Problem, StyleSummary, StyleView, Swatch, Tool};
use std::collections::BTreeMap;

/// What the editor's window was last sent. The default is a new window's: nothing yet.
#[derive(Default)]
pub(crate) struct Sent {
    pub problems: Option<Vec<Problem>>,
    pub properties: Option<PanelView>,
    pub swatches: Option<BTreeMap<String, Swatch>>,
    pub tool_styles: Option<BTreeMap<Tool, String>>,
    pub styles: Option<Vec<StyleSummary>>,
    pub style_rows: Option<Option<Box<StyleView>>>,
}

/// Whether `value` differs from the one sent last; if it does, it is recorded as sent.
pub(crate) fn changed<T: PartialEq + Clone>(last: &mut Option<T>, value: &T) -> bool {
    if last.as_ref() == Some(value) {
        return false;
    }
    *last = Some(value.clone());
    true
}
