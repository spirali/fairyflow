"""The `fairyflow` command."""

import argparse
import signal
import sys
import webbrowser
from pathlib import Path

from fairyflow._native import VERSION, EventFeed, init_project, play, serve
from fairyflow._terminal import TerminalMode, header, key_line, run_terminal

THEMES = ("light", "dark")


def parser() -> argparse.ArgumentParser:
    result = argparse.ArgumentParser(
        prog="fairyflow", description="FairyFlow: animated presentation slides"
    )
    result.add_argument("--version", action="version", version=f"FairyFlow {VERSION}")
    commands = result.add_subparsers(dest="command", required=True)
    open_command = commands.add_parser("open", help="open or create a project")
    open_command.add_argument("folder", type=Path)
    open_command.add_argument(
        "--no-browser", action="store_true", help="print the URL instead of opening a window"
    )
    open_command.add_argument(
        "--yes", "-y", action="store_true", help="create a missing project without asking"
    )
    open_command.add_argument(
        "--theme", choices=THEMES, help="the look of a new project (default: light)"
    )
    play_command = commands.add_parser(
        "play",
        help="play an exported package",
        description=(
            "Plays a package made by export_package(). Right, Page Down, Space and Enter play "
            "to the next stop, Left and Page Up go back, F5 is full screen, and Q twice quits."
        ),
    )
    play_command.add_argument("package", type=Path, help="the .ffpkg file")
    play_command.add_argument(
        "--twin",
        action="store_true",
        help="open a projector window for the audience and a presenter window",
    )
    play_command.add_argument(
        "--scene", type=int, metavar="N", help="start at scene N, counting from 1"
    )
    play_command.add_argument(
        "--segment",
        type=int,
        metavar="N",
        help="start at segment N of that scene, counting from 1",
    )
    return result


def say(text: str) -> None:
    """Writes a line for the person at the terminal; stdout is left to programs."""
    print(text, file=sys.stderr, flush=True)


def ask(question: str) -> str:
    print(question, end="", file=sys.stderr, flush=True)
    try:
        return input("").strip().lower()
    except EOFError:
        return ""


def create_if_missing(folder: Path, yes: bool, theme: str | None) -> bool:
    """Creates a project in `folder` if it has none, asking first unless `yes`. Returns whether
    there is a project to open.
    """
    if (folder / "project.toml").exists():
        return True
    if folder.exists() and not folder.is_dir():
        print(f"fairyflow: {folder} is not a folder", file=sys.stderr)
        return False
    if not yes:
        if not sys.stdin.isatty():
            print(
                f"fairyflow: there is no project in {folder}; pass --yes to create one",
                file=sys.stderr,
            )
            return False
        if ask(f"There is no project in {folder}. Create one? [Y/n] ") not in ("", "y", "yes"):
            return False
    if theme is None:
        theme = "light"
        if not yes:
            while (answer := ask("Theme, light or dark? [light] ")) not in ("", *THEMES):
                say("Please answer light or dark.")
            theme = answer or "light"
    try:
        init_project(folder, theme)
    except (RuntimeError, ValueError) as error:
        print(f"fairyflow: {error}", file=sys.stderr)
        return False
    say(f"Created a {theme} project in {folder}.")
    return True


def play_package(package: Path, twin: bool, scene: int | None, segment: int | None) -> int:
    """Plays a package. Returns the exit code: 2 for a package, scene or segment that cannot be
    played, and 1 when showing it fails.
    """
    try:
        play(package, twin, scene, segment)
    except ValueError as error:
        print(f"fairyflow: {error}", file=sys.stderr)
        return 2
    except RuntimeError as error:
        print(f"fairyflow: {error}", file=sys.stderr)
        return 1
    except KeyboardInterrupt:
        return 130
    return 0


def open_project(folder: Path, no_browser: bool) -> int:
    """Serves the project in `folder`, or points the browser at the editor that already does.
    Returns the exit code.
    """
    web_dist = Path(__file__).parent / "web"
    feed = EventFeed()
    # Stops the event lines and keys; set once this process serves the project.
    stop_terminal = None
    saved = True

    def on_ready(url: str, reused: bool, pid: int | None) -> None:
        nonlocal stop_terminal
        mode = TerminalMode.detect(no_browser, started=not reused)
        say(header(mode, VERSION, folder, url, reused, pid))
        # Scripts wait for this line, so the header is complete by the time they have it.
        if mode.url_on_stdout:
            print(url, flush=True)
        if not reused:
            if mode.interactive:
                say(key_line(mode))
            stop_terminal = run_terminal(feed, mode, lambda: webbrowser.open(url))
        if not no_browser:
            webbrowser.open(url)
        if reused:
            say("  This terminal is done; the editor keeps running in its own terminal.")

    # Ctrl+C is the editor's to handle: it saves and stops. It reaches Python as well, which
    # would raise KeyboardInterrupt in the middle of whatever runs here.
    interrupt = signal.signal(signal.SIGINT, lambda *_: None)
    try:
        try:
            serve(folder, web_dist, on_ready, feed)
        finally:
            if stop_terminal is not None:
                saved = stop_terminal()
    except RuntimeError as error:
        say(f"fairyflow: {error}")
        return 1
    finally:
        signal.signal(signal.SIGINT, interrupt)
    if stop_terminal is not None:
        say(
            "  Stopped. All changes are saved."
            if saved
            else "  Stopped. Some changes could not be saved."
        )
    return 0


def main() -> int:
    args = parser().parse_args()
    if args.command == "play":
        return play_package(args.package, args.twin, args.scene, args.segment)
    if not create_if_missing(args.folder, args.yes, args.theme):
        return 1
    return open_project(args.folder, args.no_browser)


if __name__ == "__main__":
    sys.exit(main())
