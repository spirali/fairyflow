#!/bin/bash
# Runs every automated check for the project. Stops at the first failure.
set -euo pipefail
# The whole check runs under one memory cap (see scripts/capped.sh); FAIRYFLOW_TEST_MEMORY changes it.
self="$(realpath "$0")"
[ "${FAIRYFLOW_CAPPED:-}" = 1 ] || exec "$(dirname "$self")/capped.sh" "$self" "$@"
cd "$(dirname "$0")/.."

cargo fmt --check
scripts/line_report.sh
uvx ruff check docs-tools tests/docs
cargo clippy --workspace -- -D warnings
cargo test --workspace
cargo check -p fairyflow-core -p fairyflow-raster -p fairyflow-assets -p fairyflow-package --target wasm32-unknown-unknown --no-default-features
# The native test writes target/bit_cases.json; the wasm32 build must give the same bits.
cargo test -p fairyflow-core --test expr writes_bit_cases
cargo build -p wasm-bits --release --target wasm32-unknown-unknown
node scripts/wasm-bits.mjs
PROPTEST_CASES=10000 cargo test -p fairyflow-core op_roundtrip
npm --prefix web test
# Tests marked `timing` assert on wall-clock time, so they run alone after the parallel run.
uv run --no-sync pytest tests/python -n auto -m "not timing"
uv run --no-sync pytest tests/python -m timing
# Runs in parallel, then the @timing tests alone. The present window also runs in Firefox
# (one-time setup: npm --prefix web run playwright -- install firefox).
npm --prefix web run playwright -- test
uv run --no-sync pytest tests/docs
uv run --no-sync fairyflow-docs check
