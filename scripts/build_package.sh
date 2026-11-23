#!/bin/bash
# Builds a wheel containing the Rust extension and the web frontend.
# Output: target/wheels/ff2-*.whl
set -euo pipefail
cd "$(dirname "$0")/.."

npm --prefix web ci
# The wheel ships the licenses of what it contains (needs web/node_modules, so after `npm ci`).
python3 scripts/third_party_licenses.py
npm --prefix web run build
rm -rf python/ff2/web
cp -r web/dist python/ff2/web
uvx --from 'maturin[patchelf]' maturin build --release
