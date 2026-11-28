#!/bin/bash
# Builds the frontend and installs the editor into the project's virtualenv.
set -euo pipefail
cd "$(dirname "$0")/.."

npm --prefix web run build
rm -rf python/fairyflow/web
cp -r web/dist python/fairyflow/web
uv sync --no-install-project
uv run --no-sync maturin develop "$@"
ln -sfn ../../web/node_modules tests/e2e/node_modules
