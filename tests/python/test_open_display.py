"""What `fairyflow open` writes to the terminal (feature 030, contracts/cli.md)."""

import io
import os
import pty
import re
import select
import signal
import sys
import termios
import time
from pathlib import Path

import pytest
from conftest import ConsoleClient, Editor
from fairyflow._terminal import EventPrinter, TerminalMode, header, key_line

URL = "http://127.0.0.1:43123/#secret=0123456789abcdef0123456789abcdef"
PLAIN = TerminalMode(decorated=False, interactive=False, width=80, url_on_stdout=True)
DECORATED = TerminalMode(decorated=True, interactive=True, width=80, url_on_stdout=False)
AT = time.mktime((2026, 1, 1, 14, 2, 7, 0, 0, -1))


class Terminal(io.StringIO):
    def isatty(self) -> bool:
        return True


def detect(monkeypatch, stderr, **environment) -> TerminalMode:
    for name in ("FORCE_COLOR", "NO_COLOR"):
        monkeypatch.delenv(name, raising=False)
    monkeypatch.setenv("TERM", "xterm-256color")
    for name, value in environment.items():
        monkeypatch.setenv(name, value)
    monkeypatch.setattr(sys, "stderr", stderr)
    monkeypatch.setattr(sys, "stdin", Terminal())
    return TerminalMode.detect(no_browser=True, started=True)


@pytest.mark.parametrize(
    ("stderr", "environment", "decorated"),
    [
        (io.StringIO, {}, False),
        (io.StringIO, {"FORCE_COLOR": "1"}, True),
        (Terminal, {}, True),
        (Terminal, {"NO_COLOR": "1"}, False),
        (Terminal, {"NO_COLOR": ""}, True),
        (Terminal, {"TERM": "dumb"}, False),
    ],
)
def test_colour_follows_the_terminal_and_the_environment(
    monkeypatch, stderr, environment, decorated
):
    mode = detect(monkeypatch, stderr(), **environment)
    assert (mode.decorated, mode.interactive) == (decorated, decorated)
    assert mode.url_on_stdout


def test_the_plain_header_has_every_line_in_order():
    text = header(PLAIN, "2.0.0", Path.home() / "talks" / "demo", URL, False, 41823)
    assert "\x1b" not in text
    assert text.splitlines() == [
        "",
        "  Fairy",
        "     Flow  2.0.0",
        "",
        "  Project  ~/talks/demo",
        "  Editor   started a new process (pid 41823); it stops when you quit here",
        f"  Address  {URL}",
    ]


@pytest.mark.parametrize(
    ("reused", "pid", "wording"),
    [
        (True, 41011, "reusing the process already running for this project (pid 41011)"),
        (True, None, "reusing the process already running for this project"),
        (False, None, "started a new process; it stops when you quit here"),
    ],
)
def test_the_editor_line_says_whether_the_process_is_new(reused, pid, wording):
    text = header(PLAIN, "2.0.0", Path("/srv/talk"), URL, reused, pid)
    assert f"  Editor   {wording}" in text.splitlines()
    assert "  Project  /srv/talk" in text.splitlines()


def test_the_decorated_logo_is_pink_and_blue():
    text = header(DECORATED, "2.0.0", Path("/srv/talk"), URL, False, 1)
    assert "\x1b[1;95mFairy\x1b[0m" in text
    assert "\x1b[1;94mFlow\x1b[0m" in text


def test_a_narrow_terminal_keeps_the_address_whole():
    narrow = TerminalMode(decorated=False, interactive=False, width=40, url_on_stdout=False)
    assert f"  Address  {URL}" in header(narrow, "2.0.0", Path("/srv/talk"), URL, False, 1)
    assert all(len(line) <= 40 for line in key_line(narrow).splitlines())
    assert "o open in browser · q quit · Ctrl+C quit" in key_line(PLAIN)


def written(mode, *events) -> str:
    stream = io.StringIO()
    printer = EventPrinter(mode, stream)
    for event in events:
        printer.show(AT, *event)
    printer.finish()
    return stream.getvalue()


def test_plain_event_lines():
    text = written(
        PLAIN,
        ("connected", "editor"),
        ("saved", "2"),
        ("saved", "1"),
        ("problem", "prologue.py line 4: NameError: \x1b[2Jx"),
        ("disconnected", "present"),
    )
    assert text.splitlines() == [
        "  14:02:07  browser connected (editor)",
        "  14:02:07  saved 2 files",
        "  14:02:07  saved 1 file",
        "  14:02:07  problem: prologue.py line 4: NameError:  [2Jx",
        "  14:02:07  browser disconnected (present)",
    ]


def test_decorated_saves_that_follow_each_other_share_a_line():
    text = written(DECORATED, ("saved", "2"), ("saved", "2"), ("saved", "1"), ("problem", "no"))
    seen = re.sub(r"\x1b\[[0-9;]*m", "", text)
    assert seen == (
        "  14:02:07  saved 2 files"
        "\r\x1b[2K  14:02:07  saved 2 files (×2)"
        "\r\x1b[2K  14:02:07  saved 1 file (×3)\n"
        "  14:02:07  problem: no\n"
    )


def test_a_failed_save_is_remembered_until_one_succeeds():
    printer = EventPrinter(PLAIN, io.StringIO())
    printer.show(AT, "problem", "Could not save: denied")
    assert printer.unsaved
    printer.show(AT, "saved", "1")
    assert not printer.unsaved


# ---- A real terminal ----------------------------------------------------------


class Session:
    """`fairyflow open` on a pseudo-terminal of its own."""

    def __init__(self, folder: Path, data_home: Path, *options: str):
        environment = {
            **os.environ,
            "BROWSER": "true",
            "XDG_DATA_HOME": str(data_home),
            "TERM": "xterm-256color",
        }
        environment.pop("NO_COLOR", None)
        self.pid, self.terminal = pty.fork()
        if self.pid == 0:
            command = [sys.executable, "-m", "fairyflow", "open", str(folder), "--yes", *options]
            os.execve(sys.executable, command, environment)
        self.output = ""
        self.status: int | None = None

    def wait_for(self, words: str, timeout: float = 30) -> None:
        deadline = time.monotonic() + timeout
        while words not in self.output:
            assert time.monotonic() < deadline, f"no {words!r} in {self.output!r}"
            if not select.select([self.terminal], [], [], 0.1)[0]:
                continue
            self.output += os.read(self.terminal, 4096).decode(errors="replace")

    def press(self, key: bytes) -> None:
        os.write(self.terminal, key)

    def echoes_lines(self) -> bool:
        flags = termios.tcgetattr(self.terminal)[3]
        return bool(flags & termios.ECHO) and bool(flags & termios.ICANON)

    def wait_for_echo(self, wanted: bool, timeout: float = 5) -> None:
        deadline = time.monotonic() + timeout
        while self.echoes_lines() != wanted:
            assert time.monotonic() < deadline, f"the terminal does not echo lines: {wanted}"
            time.sleep(0.05)

    def exit_code(self, timeout: float = 15) -> int:
        deadline = time.monotonic() + timeout
        while self.status is None:
            assert time.monotonic() < deadline, f"still running: {self.output!r}"
            pid, status = os.waitpid(self.pid, os.WNOHANG)
            if pid:
                self.status = os.waitstatus_to_exitcode(status)
            else:
                time.sleep(0.05)
        return self.status

    def close(self) -> None:
        if self.status is None:
            os.kill(self.pid, signal.SIGKILL)
            os.waitpid(self.pid, 0)
        os.close(self.terminal)


def test_quitting_during_a_console_command_restores_the_terminal(tmp_path):
    """The editor then exits without returning to Python."""
    session = Session(tmp_path / "talk", tmp_path / "data", "--no-browser")
    try:
        session.wait_for("Ctrl+C")
        url = re.search(r"http://127\.0\.0\.1:\d+/#secret=\w+", session.output).group(0)
        client = ConsoleClient(Editor(None, tmp_path / "talk", url, None))
        client.send(type="console_run", text="import time; time.sleep(60)")
        while client.wait_for("console_state")["state"] != "running":
            pass
        session.press(b"q")
        session.wait_for("Stopped. All changes are saved.")
        assert session.exit_code() == 0
        # After the exit, so that nothing in the editor can change the settings again.
        assert session.echoes_lines()
        client.close()
    finally:
        session.close()


def test_keys_are_read_one_by_one_again_after_the_job_was_stopped(tmp_path):
    session = Session(tmp_path / "talk", tmp_path / "data")
    try:
        session.wait_for("Ctrl+C")
        session.wait_for_echo(False)
        # As a shell does around Ctrl+Z and `fg`.
        os.kill(session.pid, signal.SIGSTOP)
        settings = termios.tcgetattr(session.terminal)
        settings[3] |= termios.ECHO | termios.ICANON
        termios.tcsetattr(session.terminal, termios.TCSANOW, settings)
        os.kill(session.pid, signal.SIGCONT)
        session.wait_for_echo(False)
        session.press(b"q")
        session.wait_for("Stopped.")
        assert session.exit_code() == 0
    finally:
        session.close()


@pytest.mark.parametrize("key", [b"q", b"\x03"], ids=["q", "ctrl-c"])
def test_keys_stop_the_editor_and_restore_the_terminal(tmp_path, key):
    session = Session(tmp_path / "talk", tmp_path / "data")
    try:
        session.wait_for("Ctrl+C")
        session.wait_for_echo(False)
        session.press(b"o")
        session.press(key)
        session.wait_for("Stopped. All changes are saved.")
        assert "Traceback" not in session.output
        # The settings are checked while the terminal is still open.
        assert session.echoes_lines()
        assert session.exit_code() == 0
    finally:
        session.close()
