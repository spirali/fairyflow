"""Where the documentation's files live."""

from __future__ import annotations

import os
from pathlib import Path


def root() -> Path:
    """The repository root, or `FAIRYFLOW_DOCS_ROOT` when set (used by tests)."""
    override = os.environ.get("FAIRYFLOW_DOCS_ROOT")
    if override:
        return Path(override).resolve()
    return Path(__file__).resolve().parents[3]


def docs() -> Path:
    return root() / "docs"


def generated() -> Path:
    return docs() / "assets" / "generated"


def failures() -> Path:
    return generated() / "_failures"


def samples() -> Path:
    return docs() / "assets" / "samples"


def tooling() -> Path:
    return Path(__file__).resolve().parent
