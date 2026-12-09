"""What `fairyflow open` shows in the terminal: the header, the keys and one line per editor
event (specs/030-fairyflow-rename-cli/contracts/cli.md). All of it goes to stderr; stdout is the
machine channel for the editor's address. Standard library only."""

import atexit
import contextlib
import os
import shutil
import signal
import sys
import threading
import time
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import Self

WINDOWS = sys.platform == "win32"
if WINDOWS:
    import msvcrt

    # Windows has no terminal settings to fail on.
    TerminalError: type[Exception] = OSError
else:
    import select
    import termios
    import tty

    TerminalError = termios.error

POLL_SECONDS = 0.1
MIN_WIDTH = 40

BOLD = "1"
DIM = "2"
RED = "31"
CYAN = "36"
PINK = "1;95"
BLUE = "1;94"
# Back to the start of the line, and clear it.
REWRITE = "\r\x1b[2K"


@dataclass(frozen=True)
class TerminalMode:
    decorated: bool
    interactive: bool
    width: int
    url_on_stdout: bool

    @classmethod
    def detect(cls, no_browser: bool, started: bool) -> "TerminalMode":
        """The mode for this process's streams and environment. `started` says that this
        process serves the project, so its terminal stays."""
        decorated = bool(os.environ.get("FORCE_COLOR")) or (
            sys.stderr.isatty()
            and not os.environ.get("NO_COLOR")
            and os.environ.get("TERM") != "dumb"
            and (not WINDOWS or _enable_windows_escapes())
        )
        return cls(
            decorated=decorated,
            interactive=decorated and sys.stdin.isatty() and started,
            width=max(shutil.get_terminal_size().columns, MIN_WIDTH),
            url_on_stdout=no_browser and not _same_terminal(sys.stdout, sys.stderr),
        )

    def style(self, code: str, text: str) -> str:
        return f"\x1b[{code}m{text}\x1b[0m" if self.decorated else text


def _enable_windows_escapes() -> bool:
    """Turns on escape sequences (colors, rewriting a line) in the Windows console that standard
    error writes to. Says whether it understands them."""
    import ctypes

    kernel = ctypes.windll.kernel32
    STD_ERROR_HANDLE = -12
    ENABLE_VIRTUAL_TERMINAL_PROCESSING = 0x0004
    handle = kernel.GetStdHandle(STD_ERROR_HANDLE)
    mode = ctypes.c_uint32()
    if not kernel.GetConsoleMode(handle, ctypes.byref(mode)):
        return False
    return bool(kernel.SetConsoleMode(handle, mode.value | ENABLE_VIRTUAL_TERMINAL_PROCESSING))


def _same_terminal(first, second) -> bool:
    try:
        return (
            first.isatty()
            and second.isatty()
            and os.fstat(first.fileno()).st_rdev == os.fstat(second.fileno()).st_rdev
        )
    except (OSError, ValueError):
        return False


def _printable(text: str) -> str:
    """`text` on one line, with no control characters, so it cannot drive the terminal."""
    return "".join(c if c.isprintable() else " " for c in text)


def _from_home(folder: Path) -> str:
    folder = Path(os.path.abspath(folder))
    home = Path.home()
    if folder == home or home in folder.parents:
        return str(Path("~") / folder.relative_to(home))
    return str(folder)


def header(
    mode: TerminalMode, version: str, project: Path, url: str, reused: bool, pid: int | None
) -> str:
    """The logo and what is being served. The address is never shortened."""
    process = "" if pid is None else f" (pid {pid})"
    if reused:
        editor = f"reusing the process already running for this project{process}"
    else:
        editor = f"started a new process{process}; it stops when you quit here"
    rows = (
        ("Project", _printable(_from_home(project))),
        ("Editor", editor),
        ("Address", mode.style(CYAN, url)),
    )
    lines = [
        "",
        f"  {mode.style(PINK, 'Fairy')}",
        f"     {mode.style(BLUE, 'Flow')}  {mode.style(DIM, version)}",
        "",
        *(f"  {mode.style(BOLD, label.ljust(7))}  {value}" for label, value in rows),
    ]
    return "\n".join(lines)


def key_line(mode: TerminalMode) -> str:
    """The keys of a running editor, and a rule above its events."""
    keys = (("o", "open in browser"), ("q", "quit"), ("Ctrl+C", "quit"))
    room = mode.width - 2
    if len(" · ".join(f"{key} {does}" for key, does in keys)) > room:
        keys = (("o", "browser"), ("q", "quit"))
    shown = " · ".join(f"{mode.style(BOLD, key)} {does}" for key, does in keys)
    return f"  {shown}\n  {mode.style(DIM, '─' * min(room, 42))}"


class EventPrinter:
    """Writes one line per event. In decorated mode a save that follows a save takes its line,
    with a count, so that editing does not bury the other lines."""

    def __init__(self, mode: TerminalMode, stream):
        self.mode = mode
        self.stream = stream
        # Saves in the line still open for rewriting; 0 when no line is open.
        self._saves = 0
        # The last attempt to save failed.
        self.unsaved = False

    def show(self, at: float, kind: str, text: str) -> None:
        if kind == "saved":
            self.unsaved = False
            what = f"saved {text} {'file' if text == '1' else 'files'}"
        elif kind == "problem":
            self.unsaved = self.unsaved or text.startswith("Could not save")
            what = self.mode.style(RED, f"problem: {_printable(text)}")
        else:
            what = f"browser {kind} ({text})"
        stamp = self.mode.style(DIM, time.strftime("%H:%M:%S", time.localtime(at)))
        line = f"  {stamp}  {what}"
        if kind == "saved" and self.mode.decorated:
            if self._saves:
                line = f"{REWRITE}{line} (×{self._saves + 1})"
            self._saves += 1
            self.stream.write(line)
        else:
            self.finish()
            self.stream.write(line + "\n")
        self.stream.flush()

    def finish(self) -> None:
        """Ends the line left open for rewriting."""
        if self._saves:
            self._saves = 0
            self.stream.write("\n")
            self.stream.flush()


class WindowsKeyReader:
    """Reads single keys from a Windows console. The console needs no settings for it, and Ctrl+C
    still reaches the editor as a console event."""

    def __init__(self, fd: int):
        self.fd = fd

    def __enter__(self) -> Self:
        return self

    def __exit__(self, *_error) -> None:
        pass

    def read(self, timeout: float) -> str:
        """The key pressed within `timeout` seconds, or an empty string."""
        deadline = time.monotonic() + timeout
        while not msvcrt.kbhit():
            if time.monotonic() >= deadline:
                return ""
            time.sleep(0.02)
        key = msvcrt.getwch()
        # Arrows and function keys come as two characters: a prefix, then the key.
        if key in ("\x00", "\xe0"):
            msvcrt.getwch()
            return ""
        return key


class KeyReader:
    """Reads single keys from a terminal: no echo and no line buffering, while Ctrl+C and Ctrl+Z
    still work. The terminal is put back on exit, and by `atexit` should that never be reached.
    A job in the background leaves the terminal alone, as touching it would stop the process.

    The settings are taken once, and again only after the job was stopped or in the background.
    Setting them whenever they differ would undo the restore of an editor that exits without
    returning to Python, which happens while this reader still runs.

    Enter and exit on the main thread, as signal handling requires.
    """

    def __init__(self, fd: int):
        self.fd = fd
        self._saved: list | None = None
        self._taken = False

    def __enter__(self) -> Self:
        self._saved = termios.tcgetattr(self.fd)
        atexit.register(self.restore)
        # The shell puts its own settings back while a job is stopped. A signal handler would
        # wait for the main thread, which is serving, so the signal is read from a pipe.
        self._woken, self._wake = os.pipe()
        os.set_blocking(self._woken, False)
        os.set_blocking(self._wake, False)
        self._handler = signal.signal(signal.SIGCONT, lambda *_: None)
        self._wakeup = signal.set_wakeup_fd(self._wake, warn_on_full_buffer=False)
        self._take()
        return self

    def __exit__(self, *_error) -> None:
        signal.set_wakeup_fd(self._wakeup)
        signal.signal(signal.SIGCONT, self._handler)
        os.close(self._woken)
        os.close(self._wake)
        self.restore()
        atexit.unregister(self.restore)

    def _take(self) -> bool:
        """Sets the terminal to give single keys, if this job is in the foreground."""
        if os.tcgetpgrp(self.fd) != os.getpgrp():
            self._taken = False
        elif not self._taken:
            tty.setcbreak(self.fd, termios.TCSANOW)
            self._taken = True
        return self._taken

    def read(self, timeout: float) -> str:
        """The key pressed within `timeout` seconds, or an empty string."""
        if not self._take():
            time.sleep(timeout)
            return ""
        ready = select.select([self.fd, self._woken], [], [], timeout)[0]
        if self._woken in ready and signal.SIGCONT in os.read(self._woken, 512):
            self._taken = False
            return ""
        if self.fd not in ready:
            return ""
        key = os.read(self.fd, 1)
        if not key:
            raise EOFError
        return key.decode(errors="replace")

    def restore(self) -> None:
        # A terminal that has gone away needs nothing put back.
        with contextlib.suppress(OSError, TerminalError):
            if self._saved is not None and os.tcgetpgrp(self.fd) == os.getpgrp():
                termios.tcsetattr(self.fd, termios.TCSADRAIN, self._saved)


def run_terminal(
    feed, mode: TerminalMode, on_open: Callable[[], object]
) -> Callable[[], bool]:
    """Prints the events of `feed` as they come and, in interactive mode, answers the keys, on a
    thread of its own. The returned function stops it, prints what is left, puts the terminal
    back and says whether everything was saved.
    """
    printer = EventPrinter(mode, sys.stderr)
    stopping = threading.Event()
    reader = WindowsKeyReader if WINDOWS else KeyReader
    keys = reader(sys.stdin.fileno()).__enter__() if mode.interactive else None

    def drain() -> None:
        for event in feed.poll():
            # A standard error nobody reads any more does not stop the editor.
            with contextlib.suppress(OSError):
                printer.show(*event)

    def run() -> None:
        reading = keys
        while not stopping.is_set():
            key = ""
            if reading is None:
                stopping.wait(POLL_SECONDS)
            else:
                try:
                    key = reading.read(POLL_SECONDS)
                except (EOFError, OSError, TerminalError):
                    reading = None
            if key == "o":
                on_open()
            elif key == "q":
                # The same way out as Ctrl+C and `kill`: the editor saves and stops.
                feed.request_stop()
            drain()

    thread = threading.Thread(target=run, name="fairyflow-terminal", daemon=True)
    thread.start()

    def stop() -> bool:
        stopping.set()
        thread.join(timeout=5)
        try:
            drain()
            with contextlib.suppress(OSError):
                printer.finish()
        finally:
            if keys is not None:
                keys.__exit__(None, None, None)
        return not printer.unsaved

    return stop
