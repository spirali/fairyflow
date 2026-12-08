"""Editor screenshots: the real editor, captured by the browser tests' Playwright."""

from __future__ import annotations

import json
import shutil
import struct
import subprocess
import tempfile
from pathlib import Path

from fairyflow_docs import cache, paths
from fairyflow_docs.options import ExampleOptions
from fairyflow_docs.runner import ExampleFailure, Session

CAPTURE_TIMEOUT = 120
DENSITY = 2  # as in capture.mjs


def _png_size(path: Path) -> tuple[int, int]:
    with open(path, "rb") as file:
        header = file.read(24)
    return struct.unpack(">II", header[16:24])


def capture(jobs: list[tuple[Session, ExampleOptions, str]]) -> list[dict]:
    """Captures each session's editor as its options ask. The sessions keep running."""
    node = shutil.which("node")
    if node is None:
        raise ExampleFailure("capture", "node is not installed, so screenshots cannot be taken")
    folders = [cache.new_result_dir(key) for _, _, key in jobs]
    specs = []
    for (session, options, _), folder in zip(jobs, folders, strict=True):
        # The browser connects in place of the runner, and is shown the same state.
        session.close_socket()
        specs.append({
            "url": session.url,
            "typed": options.typed,
            "crop": options.crop,
            "steps": list(options.steps),
            "folder": str(folder),
            "scale": options.width / 1920,
        })
    with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as spec_file:
        json.dump(specs, spec_file)
    try:
        finished = subprocess.run(
            [node, str(paths.tooling() / "capture.mjs"), spec_file.name],
            capture_output=True,
            text=True,
            timeout=CAPTURE_TIMEOUT,
            check=False,
        )
    except subprocess.TimeoutExpired:
        raise ExampleFailure("capture", "the browser did not finish within two minutes") from None
    finally:
        Path(spec_file.name).unlink(missing_ok=True)
    try:
        outcomes = json.loads(finished.stdout)
    except json.JSONDecodeError:
        message = (finished.stderr or finished.stdout).strip().splitlines()
        raise ExampleFailure("capture", message[-1] if message else "the browser failed") from None
    results = []
    for (_, _, key), folder, outcome in zip(jobs, folders, outcomes, strict=True):
        if not outcome["ok"]:
            raise ExampleFailure("capture", outcome["error"])
        shots = []
        for taken in outcome["shots"]:
            # Taken at DENSITY device pixels per CSS pixel; shown at CSS size.
            width, height = (round(n / DENSITY) for n in _png_size(folder / taken["file"]))
            shots.append({
                "file": taken["file"],
                "caption": taken["caption"],
                "marks": taken["marks"],
                "width": width,
                "height": height,
            })
        first = shots[0]
        results.append({"key": key, "kind": "shot", "shots": shots, "width": first["width"], "height": first["height"]})
    return results
