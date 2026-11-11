#!/bin/bash
# Builds a wheel containing the Rust extension and the web frontend.
# Output: target/wheels/ff2-*.whl
set -euo pipefail
cd "$(dirname "$0")/.."

npm --prefix web ci
npm --prefix web run build
rm -rf python/ff2/web
cp -r web/dist python/ff2/web
uvx --from 'maturin[patchelf]' maturin build --release
