"""The `fairyflow` command."""

import argparse
import sys
import webbrowser
from pathlib import Path

from fairyflow._native import VERSION, init_project, play, serve

THEMES = ("dark", "light")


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
        "--theme", choices=THEMES, help="the look of a new project (default: dark)"
    )
    play_command = commands.add_parser(
        "play",
        help="play an exported package",
        description=(
            "Plays a package made by export_package(). Right, Page Down, Space and Enter play "
            "to the next stop, Left and Page Up go back, F5 is full screen, and Q twice quits."
        ),
    )
    play_command.add_argument("package", type=Path, help="the .ff2pkg file")
    play_command.add_argument(
        "--twin",
        action="store_true",
        help="open a projector window for the audience and a presenter window",
    )
    play_command.add_argument(
        "--scene", type=int, metavar="N", help="start at scene N, counting from 1"
    )
    return result


def ask(question: str) -> str:
    try:
        return input(question).strip().lower()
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
        theme = "dark"
        if not yes:
            while (answer := ask("Theme, dark or light? [dark] ")) not in ("", *THEMES):
                print("Please answer dark or light.")
            theme = answer or "dark"
    try:
        init_project(folder, theme)
    except (RuntimeError, ValueError) as error:
        print(f"fairyflow: {error}", file=sys.stderr)
        return False
    print(f"Created a {theme} project in {folder}.", file=sys.stderr, flush=True)
    return True


def play_package(package: Path, twin: bool, scene: int | None) -> int:
    """Plays a package. Returns the exit code: 2 for a package or scene that cannot be
    played, and 1 when showing it fails.
    """
    try:
        play(package, twin, scene)
    except ValueError as error:
        print(f"fairyflow: {error}", file=sys.stderr)
        return 2
    except RuntimeError as error:
        print(f"fairyflow: {error}", file=sys.stderr)
        return 1
    except KeyboardInterrupt:
        return 130
    return 0


def main() -> int:
    args = parser().parse_args()
    if args.command == "play":
        return play_package(args.package, args.twin, args.scene)
    web_dist = Path(__file__).parent / "web"
    if not create_if_missing(args.folder, args.yes, args.theme):
        return 1

    def on_ready(url: str, _already_running: bool) -> None:
        if args.no_browser:
            print(url, flush=True)
        else:
            webbrowser.open(url)
            print("Editor is open. Press Ctrl+C to stop.", flush=True)

    try:
        serve(args.folder, web_dist, on_ready)
    except RuntimeError as error:
        print(f"fairyflow: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
