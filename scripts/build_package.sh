#!/bin/bash
# Builds a wheel containing the Rust extension and the web frontend.
# Output: target/wheels/fairyflow-*.whl
set -euo pipefail
cd "$(dirname "$0")/.."

npm --prefix web ci
# The wheel ships the licenses of what it contains (needs web/node_modules, so after `npm ci`).
"${PYTHON:-python3}" scripts/third_party_licenses.py
npm --prefix web run build
rm -rf python/fairyflow/web
cp -r web/dist python/fairyflow/web
uvx --from 'maturin[patchelf]' maturin build --release
