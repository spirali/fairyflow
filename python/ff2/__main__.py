"""The `ff2` command."""

import argparse
import sys
import webbrowser
from pathlib import Path

from ff2._native import serve


def parser() -> argparse.ArgumentParser:
    result = argparse.ArgumentParser(prog="ff2", description="Slide editor")
    commands = result.add_subparsers(dest="command", required=True)
    open_command = commands.add_parser("open", help="open or create a project")
    open_command.add_argument("folder", type=Path)
    open_command.add_argument(
        "--no-browser", action="store_true", help="print the URL instead of opening a window"
    )
    return result


def main() -> int:
    args = parser().parse_args()
    web_dist = Path(__file__).parent / "web"

    def on_ready(url: str, _already_running: bool) -> None:
        if args.no_browser:
            print(url, flush=True)
        else:
            webbrowser.open(url)
            print("Editor is open. Press Ctrl+C to stop.", flush=True)

    try:
        serve(args.folder, web_dist, on_ready)
    except RuntimeError as error:
        print(f"ff2: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
