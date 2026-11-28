"""Runs an example's commands in a real editor (research R2, R13)."""

from __future__ import annotations

import atexit
import json
import os
import re
import select
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass, field
from pathlib import Path

from fairyflow_docs import cache, paths

START_TIMEOUT = 30
RUN_TIMEOUT = 60
_running: set[subprocess.Popen] = set()


@atexit.register
def _kill_leftovers() -> None:
    for process in list(_running):
        if process.poll() is None:
            process.kill()


class ExampleFailure(Exception):
    def __init__(self, stage: str, message: str):
        super().__init__(f"{stage}: {message}")
        self.stage = stage
        self.message = message


@dataclass
class Session:
    """A running editor with an example's commands applied."""

    process: subprocess.Popen
    url: str
    folder: Path  # temporary folder holding the project and its fonts
    project: Path
    scene: str = ""
    segments: list = field(default_factory=list)
    lines: list = field(default_factory=list)
    _socket: object = None

    @property
    def port(self) -> int:
        return int(re.search(r":(\d+)/", self.url).group(1))

    @property
    def secret(self) -> str:
        return self.url.split("#secret=")[1]

    def close_socket(self) -> None:
        if self._socket is not None:
            self._socket.close()
            self._socket = None

    def stop(self) -> None:
        """Stops the editor; its graceful shutdown saves the project."""
        self.close_socket()
        if self.process.poll() is None:
            self.process.send_signal(signal.SIGINT)
            try:
                self.process.wait(timeout=20)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait()
        _running.discard(self.process)

    def cleanup(self) -> None:
        self.stop()
        shutil.rmtree(self.folder, ignore_errors=True)


def _environment(folder: Path) -> dict:
    environment = dict(os.environ)
    for name in ("DISPLAY", "WAYLAND_DISPLAY"):
        environment.pop(name, None)
    environment["XDG_CONFIG_HOME"] = str(folder / "config")
    environment["XDG_DATA_HOME"] = str(folder / "data")
    environment["FAIRYFLOW_SYSTEM_FONTS"] = "0"
    return environment


def _make_project(source: str, prologue: str | None) -> tuple[Path, Path]:
    folder = Path(tempfile.mkdtemp(prefix="fairyflow-docs-"))
    project = folder / "my_talk"
    shutil.copytree(paths.docs() / "example-project", project)
    shutil.copytree(paths.docs() / "fonts", folder / "fonts")
    for sample in cache.referenced_samples(source, None):
        (project / "assets").mkdir(exist_ok=True)
        shutil.copy2(sample, project / "assets" / sample.name)
    if prologue:
        sample = paths.samples() / prologue
        if not sample.is_file():
            shutil.rmtree(folder, ignore_errors=True)
            raise ExampleFailure("options", f"no sample prologue docs/assets/samples/{prologue}")
        shutil.copy2(sample, project / "prologue.py")
    return folder, project


def _read_url(process: subprocess.Popen, log: Path) -> str:
    deadline = time.monotonic() + START_TIMEOUT
    while time.monotonic() < deadline:
        ready, _, _ = select.select([process.stdout], [], [], 0.2)
        if ready:
            line = process.stdout.readline()
            match = re.search(r"http://\S+", line)
            if match:
                return match.group(0)
        if process.poll() is not None:
            break
    process.kill()
    tail = log.read_text(errors="replace")[-2000:] if log.exists() else ""
    raise ExampleFailure("editor", f"the editor did not start\n{tail}".rstrip())


class _Client:
    """Talks to the editor the way its window does, as tests/python/conftest.py does."""

    def __init__(self, session: Session):
        from websockets.sync.client import connect

        self.session = session
        self.socket = connect(
            f"ws://127.0.0.1:{session.port}/ws?secret={session.secret}",
            origin=f"http://127.0.0.1:{session.port}",
            max_size=None,
            legacy=True,  # closed explicitly by Session.close_socket
        )
        session._socket = self.socket
        self.state: dict | None = None

    def send(self, **message) -> None:
        self.socket.send(json.dumps(message))

    def next(self, deadline: float) -> dict | None:
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise TimeoutError
        message = self.socket.recv(timeout=remaining)
        if isinstance(message, bytes):
            # A frame can be several messages, and only the last is acknowledged.
            if int.from_bytes(message[20:24], "little") == 0:
                self.send(type="frame_ack", seq=int.from_bytes(message[:4], "little"))
            return None
        parsed = json.loads(message)
        if parsed["type"] == "state":
            self.state = parsed
        if parsed["type"] == "confirm_program":
            raise ExampleFailure(
                "editor", "the example tried to start an external program; use open=False"
            )
        return parsed

    def wait_for(self, predicate, timeout: float, what: str) -> dict:
        deadline = time.monotonic() + timeout
        try:
            while True:
                message = self.next(deadline)
                if message is not None and predicate(message):
                    return message
        except TimeoutError:
            raise ExampleFailure("editor", f"timed out waiting for {what}") from None


def _trust_project(client: _Client) -> list[dict]:
    client.wait_for(lambda m: m["type"] == "trust_question", 15, "the trust question")
    client.send(type="trust_answer", trust=True)
    lines: list[dict] = []
    running = False
    deadline = time.monotonic() + RUN_TIMEOUT
    try:
        while True:
            message = client.next(deadline)
            if message is None:
                continue
            if message["type"] == "console_line":
                lines.append(message)
            if message["type"] == "console_state":
                if message["state"] != "idle":
                    running = True
                elif running:
                    break
    except TimeoutError:
        raise ExampleFailure("editor", "timed out loading the prologue") from None
    errors = [line["text"] for line in lines if line["kind"] == "error"]
    if errors:
        raise ExampleFailure("setup", "prologue.py failed:\n" + "\n".join(errors))
    return lines


def _run_cell(client: _Client, text: str) -> list[dict]:
    client.send(type="console_run", text=text)
    lines: list[dict] = []
    deadline = time.monotonic() + RUN_TIMEOUT
    started = False
    try:
        while True:
            message = client.next(deadline)
            if message is None:
                continue
            if message["type"] == "console_line":
                lines.append(message)
                started = True
            if message["type"] == "console_state":
                if message["state"] != "idle":
                    started = True
                elif started:
                    break
    except TimeoutError:
        raise ExampleFailure("setup", "the commands did not finish within a minute") from None
    errors = [line["text"] for line in lines if line["kind"] == "error"]
    if errors:
        raise ExampleFailure("setup", "\n".join(errors))
    return lines


def _settle(client: _Client, quiet: float = 0.3) -> None:
    """Reads what the editor sends after a command until it goes quiet, so the
    latest state (scene, segments, selection) is known."""
    while True:
        try:
            client.next(time.monotonic() + quiet)
        except TimeoutError:
            break
    if client.state is None:
        client.wait_for(lambda m: m["type"] == "state", 10, "the editor state")


def start(source: str, prologue: str | None = None) -> Session:
    """Starts an editor on a fresh project and runs the example's commands in it.

    The caller must call `cleanup()` on the returned session.
    """
    folder, project = _make_project(source, prologue)
    log = folder / "editor.log"
    with open(log, "w") as log_file:
        process = subprocess.Popen(
            [sys.executable, "-m", "fairyflow", "open", str(project), "--no-browser", "--yes"],
            stdout=subprocess.PIPE,
            stderr=log_file,
            text=True,
            env=_environment(folder),
            cwd=folder,
        )
    _running.add(process)
    session = Session(process=process, url="", folder=folder, project=project)
    try:
        session.url = _read_url(process, log)
        client = _Client(session)
        client.wait_for(lambda m: m["type"] == "console_state", 15, "the console")
        if prologue:
            _trust_project(client)
        session.lines = _run_cell(client, source)
        _settle(client)
        session.scene = client.state["current_scene"]
        session.segments = client.state["segments"]
        return session
    except ExampleFailure:
        session.cleanup()
        raise
    except Exception as error:
        session.cleanup()
        raise ExampleFailure("editor", f"{type(error).__name__}: {error}") from error
