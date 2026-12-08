"""The ``fairyflow-docs`` command (contracts/fairyflow-docs-cli.md)."""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys

from fairyflow_docs import paths


def parser() -> argparse.ArgumentParser:
    common = argparse.ArgumentParser(add_help=False)
    common.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) // 2),
                        help="editors to run at once")
    common.add_argument("--verbose", action="store_true", help="print each example as it runs")
    result = argparse.ArgumentParser(prog="fairyflow-docs", description="Builds the FairyFlow documentation")
    commands = result.add_subparsers(dest="command", required=True)
    commands.add_parser("build", parents=[common], help="render examples, then build the site into site/")
    commands.add_parser("serve", parents=[common], help="render examples, then serve the site with live reload")
    check = commands.add_parser("check", parents=[common], help="run every example and check the API reference")
    check.add_argument("--no-cache", action="store_true", help="run examples even if cached")
    check.add_argument("pages", nargs="*", help="only these pages")
    commands.add_parser("api", parents=[common], help="only check the API reference")
    return result


def zensical(command: str, inline: bool = False) -> int:
    environment = dict(os.environ)
    if inline:
        environment["FAIRYFLOW_DOCS_INLINE"] = "1"
    # Zensical caches pages by their Markdown text, which would keep showing old
    # pictures after an example's result changed, so start without its cache.
    shutil.rmtree(paths.root() / ".cache", ignore_errors=True)
    return subprocess.call(
        [sys.executable, "-m", "zensical", command], cwd=paths.root(), env=environment
    )


def main(argv: list[str] | None = None) -> int:
    args = parser().parse_args(argv)
    from fairyflow_docs import prepare

    if args.command == "api":
        return 1 if prepare.reference(report=True) else 0
    if args.command == "check":
        return prepare.check(args)
    prepare.prepare(args)
    if args.command == "build":
        return zensical("build")
    try:
        return zensical("serve", inline=True)
    except KeyboardInterrupt:
        return 0


if __name__ == "__main__":
    sys.exit(main())
