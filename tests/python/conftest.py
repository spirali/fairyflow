"""Starts the editor as a real process for tests."""

import atexit
import contextlib
import json
import os
import re
import signal
import subprocess
import sys
import time
from dataclasses import dataclass
from pathlib import Path

import pytest

# Text measures the same on every machine: the editors started here, and what runs in this
# process, see only the fonts in tests/fixtures/fonts.
os.environ["FONTCONFIG_FILE"] = str(Path(__file__).parent.parent / "fixtures" / "fonts.conf")


@dataclass
class Editor:
    process: subprocess.Popen
    project: Path
    url: str
    stderr_path: Path

    @property
    def port(self) -> int:
        return int(re.search(r":(\d+)/", self.url).group(1))

    @property
    def secret(self) -> str:
        return self.url.split("#secret=")[1]


_running: list[subprocess.Popen] = []


@atexit.register
def _stop_leftover_editors() -> None:
    for process in _running:
        if process.poll() is None:
            process.kill()


def start_editor(
    project: Path, data_home: Path | None = None, extra_environment: dict | None = None
) -> Editor:
    environment = dict(os.environ)
    # Never the user's own data folder (trusted projects are recorded there).
    environment["XDG_DATA_HOME"] = str(data_home or project.parent / "data")
    # Plain output, whatever the shell running the tests forces.
    environment["FORCE_COLOR"] = ""
    environment.update(extra_environment or {})
    # A file, not a pipe: nothing reads while the editor runs, and a full pipe would stop it.
    stderr_path = project.parent / f"{project.name}-stderr.txt"
    stderr_path.parent.mkdir(parents=True, exist_ok=True)
    with stderr_path.open("w") as stderr:
        command = [sys.executable, "-m", "fairyflow", "open", str(project), "--no-browser"]
        process = subprocess.Popen(
            # A new project is dark here: the tests that look at colors are written for it.
            [*command, "--yes", "--theme", "dark"],
            stdout=subprocess.PIPE,
            stderr=stderr,
            text=True,
            env=environment,
        )
    line = process.stdout.readline()
    _running.append(process)
    match = re.search(r"http://\S+", line)
    if not match:
        process.kill()
        process.wait()
        raise RuntimeError(f"editor printed no URL: {line!r}\n{stderr_path.read_text()}")
    return Editor(process, project, match.group(0), stderr_path)


def stop_editor(editor: Editor) -> None:
    if editor.process.poll() is None:
        os.kill(editor.process.pid, signal.SIGTERM)
    editor.process.wait(timeout=10)


@pytest.fixture
def editor(tmp_path):
    instance = start_editor(tmp_path / "talk", tmp_path / "data")
    yield instance
    stop_editor(instance)


class ConsoleClient:
    """Talks to a running editor the way the editor window does."""

    def __init__(self, editor: Editor):
        from websockets.sync.client import connect

        url = f"ws://127.0.0.1:{editor.port}/ws?secret={editor.secret}"
        self.socket = connect(url, origin=f"http://127.0.0.1:{editor.port}", max_size=None)
        self.messages: list[dict] = []
        self.notices: list[str] = []
        # The properties panel's last view, and the outcome of each panel change.
        self.panel: dict | None = None
        self.panel_outcomes: dict[int, dict] = {}
        self._next_request = 1
        self.state = self.wait_for("state")
        self.wait_for("console_state")

    def send(self, **message) -> None:
        self.socket.send(json.dumps(message))

    def _next(self, timeout: float) -> dict | None:
        message = self.socket.recv(timeout=timeout)
        if isinstance(message, bytes):
            # A frame can be several messages, and only the last is acknowledged.
            if int.from_bytes(message[20:24], "little") == 0:
                self.send(type="frame_ack", seq=int.from_bytes(message[:4], "little"))
            return None
        parsed = json.loads(message)
        if parsed["type"] == "state":
            self.state = parsed
        if parsed["type"] == "selection" and self.state is not None:
            # Only the selection changed (feature 024): sent instead of a whole state.
            self.state = {**self.state, "selection": parsed["selection"]}
        if parsed["type"] == "notice":
            self.notices.append(parsed["text"])
        if parsed["type"] == "properties":
            self.panel = parsed["view"]
        if parsed["type"] in ("property_applied", "property_error"):
            self.panel_outcomes[parsed["request"]] = parsed
        self.messages.append(parsed)
        return parsed

    def wait_for(self, kind: str, timeout: float = 10) -> dict:
        deadline = time.monotonic() + timeout
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError(f"no {kind} message")
            message = self._next(remaining)
            if message and message["type"] == kind:
                return message

    def run(self, text: str, timeout: float = 10) -> list[dict]:
        """Runs a cell and returns its log lines."""
        self.messages.clear()
        self.send(type="console_run", text=text)
        deadline = time.monotonic() + timeout
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError(f"command did not finish: {text}")
            message = self._next(remaining)
            if message is None:
                continue
            if message["type"] == "console_state" and message["state"] == "idle":
                break
        return [m for m in self.messages if m["type"] == "console_line"]

    def value(self, text: str) -> str:
        """Prints an expression's repr and returns it."""
        lines = self.ok(f"print(repr({text}))")
        return [line["text"] for line in lines if line["kind"] == "output"][-1]

    @staticmethod
    def error_texts(lines: list[dict]) -> list[str]:
        """The texts of the error lines among a cell's log lines."""
        return [line["text"] for line in lines if line["kind"] == "error"]

    def errors(self, text: str, timeout: float = 10) -> list[str]:
        """Runs a cell and returns the texts of its error lines."""
        return self.error_texts(self.run(text, timeout))

    def ok(self, text: str) -> list[dict]:
        lines = self.run(text)
        errors = self.error_texts(lines)
        assert not errors, errors
        return lines

    def panel_edit(self, targets: list[str], change: dict, timeout: float = 10, target: dict | None = None) -> dict:
        """Sends a properties-panel change and returns its outcome message. `target` is what it
        edits, such as `{"type": "style", "name": "hero"}`; the selection when not given."""
        request = self._next_request
        self._next_request += 1
        extra = {} if target is None else {"target": target}
        self.send(type="panel_edit", request=request, targets=targets, change=change, **extra)
        deadline = time.monotonic() + timeout
        while request not in self.panel_outcomes:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError(f"no outcome for panel change {change}")
            with contextlib.suppress(TimeoutError):
                self._next(min(remaining, 0.5))
        # The view that follows the change.
        with contextlib.suppress(TimeoutError):
            while True:
                self._next(0.2)
        return self.panel_outcomes[request]

    def view(self, *ids: str) -> dict:
        """Selects elements and returns what the properties panel shows for them."""
        self.send(type="select", ids=[])
        with contextlib.suppress(TimeoutError):
            while True:
                self._next(0.15)
        self.send(type="select", ids=list(ids))
        deadline = time.monotonic() + 5
        while True:
            with contextlib.suppress(TimeoutError):
                self._next(0.15)
                continue
            view = self.panel or {}
            shown = (view.get("single") or {}).get("id") if len(ids) == 1 else (view.get("multi") or {}).get("ids")
            if shown == (ids[0] if len(ids) == 1 else list(ids)) or not ids:
                return view
            if time.monotonic() > deadline:
                raise TimeoutError(f"the panel did not show {ids}")

    def wait_for_notice(self, words: str, timeout: float = 5) -> str:
        """Waits for a notice containing `words`, whenever it arrived."""
        deadline = time.monotonic() + timeout
        while True:
            for notice in self.notices:
                if words in notice:
                    return notice
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError(f"no notice about {words}: {self.notices}")
            with contextlib.suppress(TimeoutError):
                self._next(min(remaining, 0.2))

    def close(self) -> None:
        self.socket.close()


@pytest.fixture
def console(editor):
    client = ConsoleClient(editor)
    yield client
    client.close()


def read_scene(project: Path, name: str) -> dict:
    return json.loads((project / "scenes" / f"{name}.json").read_text())


def files_of(project: Path) -> dict[str, bytes]:
    return {
        str(path.relative_to(project)): path.read_bytes()
        for path in project.rglob("*")
        if path.is_file() and ".history" not in path.parts
    }


def wait_saved() -> None:
    time.sleep(0.5)


def wait_for_rows(client: ConsoleClient, count: int) -> None:
    """Waits until the element tree has `count` rows."""
    deadline = time.monotonic() + 5
    while len(client.state["tree"]) != count:
        if time.monotonic() > deadline:
            raise TimeoutError("element tree did not update")
        client._next(1)
