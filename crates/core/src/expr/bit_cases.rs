//! Math results that must be bit-identical on every target, native and `wasm32` alike (FR-016).
//! Each case is an expression and the bits of the `f64` it must produce. `crates/wasm-bits`
//! evaluates the same table in a WebAssembly build and `scripts/wasm-bits.mjs` compares.

pub const BIT_CASES: &[(&str, u64)] = &[
    ("sin(1.234)", 0x3fee33c23ed44442),
    ("cos(1.234)", 0x3fd526571fe8c7a5),
    ("tan(0.7)", 0x3feaf406c2fc78ae),
    ("asin(0.3)", 0x3fd380159e14f6ff),
    ("acos(0.3)", 0x3ff441f5ecbeef59),
    ("atan(2.5)", 0x3ff30b6d796a4da8),
    ("atan2(1, 3)", 0x3fd4978fa3269ee1),
    ("pow(2.5, 1.7)", 0x4012fdcf53f3e6f3),
    ("sqrt(2)", 0x3ff6a09e667f3bcd),
    ("sin(pi / 7) * 100", 0x4045b1b63c80ce2f),
    ("polar(2, 1).x", 0x3ff14a280fb5068c),
    ("rotate((1, 0), (0, 0), 0.3).y", 0x3fd2e9cd95baba33),
];

/// The bits of the number that `text` evaluates to, or `None` if it is not a number.
pub fn bits_of(text: &str) -> Option<u64> {
    match super::eval_const(text) {
        Ok(super::EvalValue::Number(n)) => Some(n.to_bits()),
        _ => None,
    }
}
