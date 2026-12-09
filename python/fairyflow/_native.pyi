"""The Rust extension. Only what the `fairyflow` command uses is declared here
(specs/030-fairyflow-rename-cli/contracts/native-api.md)."""

from collections.abc import Callable
from pathlib import Path
from typing import Any

VERSION: str  # e.g. "2.0.0", from the workspace version


class EventFeed:
    """Editor events queued by the server for the terminal."""

    def __init__(self) -> None: ...
    def poll(self) -> list[tuple[float, str, str]]:
        """Every queued event, oldest first, as (unix_time, kind, text). Never blocks."""
    def request_stop(self) -> None:
        """Asks the editor to save and stop, as Ctrl+C does."""


def serve(
    project: Path,
    web_dist: Path,
    on_ready: Callable[[str, bool, int | None], None],
    events: EventFeed | None = None,
) -> None:
    """Serves `project` until SIGINT or SIGTERM. Calls `on_ready(url, already_running, pid)`
    once. When already running, returns right after `on_ready`. Raises RuntimeError on
    failure."""


def init_project(folder: Path, theme: str) -> None:
    """Creates a project in `folder`, with the "light" or "dark" theme."""


def __getattr__(name: str) -> Any: ...
