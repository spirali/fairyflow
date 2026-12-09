//! Ranges the results of bound properties are kept in.

use super::{EvalValue, PropKey};

/// Keeps a result in the range its property accepts; the second value says it was out of range.
pub(super) fn clamp(key: PropKey, value: EvalValue) -> (EvalValue, bool) {
    let EvalValue::Number(n) = value else {
        return (value, false);
    };
    let clamped = match key {
        PropKey::Opacity
        | PropKey::AlignX
        | PropKey::AlignY
        | PropKey::ClipLeft
        | PropKey::ClipTop
        | PropKey::ClipRight
        | PropKey::ClipBottom => n.clamp(0.0, 1.0),
        PropKey::ScaleX | PropKey::ScaleY | PropKey::Zoom => n.max(0.0001),
        PropKey::StrokeWidth | PropKey::Gap | PropKey::Padding => n.max(0.0),
        _ => n,
    };
    (EvalValue::Number(clamped), clamped != n)
}
