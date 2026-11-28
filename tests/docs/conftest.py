"""A temporary documentation root, so tests never write into the real docs/."""

import shutil
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]


@pytest.fixture
def docs_root(tmp_path, monkeypatch):
    docs = tmp_path / "docs"
    for part in ("example-project", "fonts", "assets/samples", "javascripts"):
        shutil.copytree(REPO / "docs" / part, docs / part)
    monkeypatch.setenv("FAIRYFLOW_DOCS_ROOT", str(tmp_path))
    from fairyflow_docs import cache

    cached = (cache.tooling_hash, cache.template_hash)
    for function in cached:
        function.cache_clear()
    yield tmp_path
    for function in cached:
        function.cache_clear()
