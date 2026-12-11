"""Runs one example from its text to a stored result or failure."""

from __future__ import annotations

import threading
from collections import defaultdict
from dataclasses import dataclass

from fairyflow_docs import cache, runner
from fairyflow_docs.options import ExampleOptions, OptionError, parse_example

# Examples run at once, and two with the same text have one key and so one result folder.
_key_locks: defaultdict[str, threading.Lock] = defaultdict(threading.Lock)


@dataclass
class Outcome:
    key: str | None
    status: str  # "reused" | "run" | "failed"
    stage: str = ""
    message: str = ""


def key_for(kind: str, source: str, options: ExampleOptions) -> str:
    return cache.example_key(kind, source, options)


def run(kind: str, source: str, options: ExampleOptions, key: str) -> dict:
    """Runs the example and stores its result. Raises ExampleFailure."""
    session = runner.start(source, options.prologue)
    try:
        if kind == "shot":
            from fairyflow_docs import shots

            result = shots.capture([(session, options, key)])[0]
        else:
            from fairyflow_docs.render import render_slide

            result = render_slide(session, options, key)
    finally:
        session.cleanup()
    cache.store_result(key, result)
    return result


def prepare_one(kind: str, source: str, raw_options: dict, use_cache: bool = True,
                location: str = "") -> Outcome:
    try:
        source, options = parse_example(kind, source, raw_options)
    except OptionError as error:
        return Outcome(None, "failed", "options", str(error))
    key = key_for(kind, source, options)
    with _key_locks[key]:
        if use_cache and cache.load_result(key) is not None:
            return Outcome(key, "reused")
        try:
            run(kind, source, options, key)
        except runner.ExampleFailure as failure:
            cache.store_failure(key, {"location": location, "stage": failure.stage, "message": failure.message})
            return Outcome(key, "failed", failure.stage, failure.message)
        return Outcome(key, "run")
