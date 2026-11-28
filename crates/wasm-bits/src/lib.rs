//! Exports the expression bit cases to WebAssembly, so `scripts/wasm-bits.mjs` can check
//! that math is bit-identical to the native build (FR-016).

use fairyflow_core::expr::bit_cases::{BIT_CASES, bits_of};

#[unsafe(no_mangle)]
pub extern "C" fn case_count() -> u32 {
    BIT_CASES.len() as u32
}

/// The bits of case `i`, or 0 if the case does not evaluate to a number.
#[unsafe(no_mangle)]
pub extern "C" fn case_bits(i: u32) -> u64 {
    BIT_CASES
        .get(i as usize)
        .and_then(|(text, _)| bits_of(text))
        .unwrap_or(0)
}
