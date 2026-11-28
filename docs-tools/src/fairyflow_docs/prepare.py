"""The steps that run before Zensical: examples and the API reference."""

from __future__ import annotations

import re
import time
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from fairyflow_docs import cache, paths
from fairyflow_docs.examples import Outcome, prepare_one
from fairyflow_docs.pages import Example, find_examples


def reference(report: bool = False) -> list[str]:
    """Generates the API reference. Returns public names without a docstring."""
    from fairyflow_docs.reference import generate_console_reference

    missing = generate_console_reference(paths.docs() / "reference")
    if report or missing:
        print(docstring_summary(missing))
    return missing


def docstring_summary(missing: list[str]) -> str:
    if not missing:
        return "Docstrings: 0 missing"
    shown = ", ".join(missing[:10]) + (", …" if len(missing) > 10 else "")
    return f"Docstrings: {len(missing)} missing ({shown})"


def prune(keep: set[str]) -> None:
    """Deletes results that no page uses any more."""
    import shutil

    if not paths.generated().exists():
        return
    for folder in paths.generated().iterdir():
        if folder.is_dir() and folder.name != "_failures" and folder.name not in keep:
            shutil.rmtree(folder, ignore_errors=True)


def run_examples(examples: list[Example], jobs: int, use_cache: bool, verbose: bool,
                 full: bool = False) -> list[tuple[Example, Outcome]]:
    """Runs every example and reports the outcome of each. After a run over all
    pages (`full`), results that no page uses any more are deleted."""
    cache.clear_failures()
    started = time.monotonic()

    def one(example: Example) -> tuple[Example, Outcome]:
        outcome = prepare_one(example.kind, example.source, example.raw_options, use_cache, example.location)
        if verbose:
            print(f"{outcome.status:7} {example.location}", flush=True)
        return example, outcome

    with ThreadPoolExecutor(max_workers=max(1, jobs)) as pool:
        outcomes = list(pool.map(one, examples))
    if full:
        prune({outcome.key for _, outcome in outcomes if outcome.key})
    counts = Counter(outcome.status for _, outcome in outcomes)
    for example, outcome in outcomes:
        if outcome.status == "failed":
            print(f"{example.location}: {outcome.stage}: {outcome.message}")
    print(
        f"Examples: {counts['run']} run, {counts['reused']} reused, {counts['failed']} failed"
        f" ({time.monotonic() - started:.1f} s)"
    )
    return outcomes


def todo_summary() -> str:
    per_page = {}
    for path in sorted(paths.docs().rglob("*.md")):
        relative = path.relative_to(paths.docs()).as_posix()
        if relative.startswith("reference/"):
            continue
        text = re.sub(r"^(\s*)(`{3,}|~{3,}).*?^\1\2\s*$", "", path.read_text(), flags=re.MULTILINE | re.DOTALL)
        count = len(re.findall(r"^\s*!!! todo\b", text, re.MULTILINE))
        if count:
            per_page[relative] = count
    listed = ", ".join(f"{page} {count}" for page, count in per_page.items())
    return f"TODO markers: {sum(per_page.values())} in {len(per_page)} pages ({listed})"


def prepare(args) -> None:
    run_examples(find_examples(paths.docs()), args.jobs, True, args.verbose, full=True)
    reference()


def check(args) -> int:
    only = [Path(p) for p in args.pages] or None
    outcomes = run_examples(find_examples(paths.docs(), only), args.jobs, not args.no_cache, args.verbose,
                            full=only is None)
    print(todo_summary())
    missing = reference(report=True)
    failed = any(outcome.status == "failed" for _, outcome in outcomes)
    return 1 if failed or missing else 0
