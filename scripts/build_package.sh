#!/bin/bash
# Builds a wheel containing the Rust extension and the web frontend.
# Output: target/wheels/fairyflow-*.whl
set -euo pipefail
cd "$(dirname "$0")/.."

# FAIRYFLOW_PREBUILT_WEB=1 takes web/dist and THIRD_PARTY_LICENSES.md as they are (CI builds them
# once, for every platform's wheel).
if [ "${FAIRYFLOW_PREBUILT_WEB:-}" != 1 ]; then
    npm --prefix web ci
    # The wheel ships the licenses of what it contains (needs web/node_modules, so after `npm ci`).
    "${PYTHON:-python3}" scripts/third_party_licenses.py
    npm --prefix web run build
fi
rm -rf python/fairyflow/web
cp -r web/dist python/fairyflow/web
uvx --from 'maturin[patchelf]' maturin build --release
