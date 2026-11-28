"""The Rust extension. Only what the `fairyflow` command uses is declared here
(specs/030-fairyflow-rename-cli/contracts/native-api.md)."""

from collections.abc import Callable
from pathlib import Path
from typing import Any

VERSION: str  # e.g. "2.0.0", from the workspace version


def serve(
    project: Path,
    web_dist: Path,
    on_ready: Callable[[str, bool], None],
) -> None:
    """Serves `project` until SIGINT or SIGTERM. Calls `on_ready(url, already_running)` once.
    When already running, returns right after `on_ready`. Raises RuntimeError on failure."""


def init_project(folder: Path, theme: str) -> None:
    """Creates a project in `folder`, with the "light" or "dark" theme."""


def __getattr__(name: str) -> Any: ...
