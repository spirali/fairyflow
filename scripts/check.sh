#!/bin/bash
# Runs every automated check for the project. Stops at the first failure.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo fmt --check
uvx ruff check docs-tools tests/docs
cargo clippy --workspace -- -D warnings
cargo test --workspace
cargo check -p ff2-core -p ff2-raster -p ff2-assets --target wasm32-unknown-unknown --no-default-features
PROPTEST_CASES=10000 cargo test -p ff2-core op_roundtrip
npm --prefix web test
uv run --no-sync pytest tests/python
npm --prefix web run playwright -- test
# The present window also runs in Firefox (one-time setup: npm --prefix web run playwright -- install firefox).
npm --prefix web run playwright -- test present.spec.ts --browser=firefox
uv run --no-sync pytest tests/docs
uv run --no-sync ff2-docs check
