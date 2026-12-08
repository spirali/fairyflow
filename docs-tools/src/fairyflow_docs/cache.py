"""Cache keys and stored results of examples (research R9, data-model.md)."""

from __future__ import annotations

import functools
import hashlib
import importlib.metadata
import importlib.util
import json
import re
import shutil
from pathlib import Path

from fairyflow_docs import paths

_ASSET = re.compile(r"assets/([\w.-]+)")


def _hash_tree(digest, root: Path, pattern: str = "**/*") -> None:
    if not root.exists():
        return
    for path in sorted(p for p in root.glob(pattern) if p.is_file() and "__pycache__" not in p.parts):
        digest.update(path.relative_to(root).as_posix().encode())
        digest.update(path.read_bytes())


@functools.cache
def tool_identity() -> str:
    """Changes whenever the installed editor changes: native code, Python console or web UI."""
    spec = importlib.util.find_spec("fairyflow")
    if spec is None or spec.origin is None:
        raise RuntimeError("the fairyflow package is not installed; run scripts/dev_install.sh")
    package = Path(spec.origin).parent
    digest = hashlib.sha256()
    for native in sorted(package.glob("_native*.so")):
        # The debug build is hundreds of MB, so its size and time stand in for its content.
        stat = native.stat()
        digest.update(f"{native.name}:{stat.st_size}:{stat.st_mtime_ns}".encode())
    _hash_tree(digest, package, "**/*.py")
    _hash_tree(digest, package / "web")
    try:
        digest.update(importlib.metadata.version("fairyflow").encode())
    except importlib.metadata.PackageNotFoundError:
        pass
    return digest.hexdigest()


@functools.cache
def tooling_hash() -> str:
    """Changes whenever the documentation tooling or the frame player changes."""
    digest = hashlib.sha256()
    _hash_tree(digest, paths.tooling(), "*.py")
    _hash_tree(digest, paths.tooling(), "*.mjs")
    player = paths.docs() / "javascripts" / "fairyflow-player.js"
    if player.exists():
        digest.update(player.read_bytes())
    return digest.hexdigest()


@functools.cache
def template_hash() -> str:
    digest = hashlib.sha256()
    _hash_tree(digest, paths.docs() / "example-project")
    _hash_tree(digest, paths.docs() / "fonts")
    return digest.hexdigest()


def referenced_samples(source: str, prologue: str | None) -> list[Path]:
    """Sample files an example uses: `assets/<file>` names that exist in docs/assets/samples/."""
    found = {paths.samples() / name for name in _ASSET.findall(source)}
    if prologue:
        found.add(paths.samples() / prologue)
    return sorted(p for p in found if p.is_file())


def inputs_hash(source: str, prologue: str | None) -> str:
    digest = hashlib.sha256()
    for path in referenced_samples(source, prologue):
        digest.update(path.name.encode())
        digest.update(path.read_bytes())
    return digest.hexdigest()


def example_key(kind: str, source: str, options) -> str:
    digest = hashlib.sha256()
    for part in (
        kind,
        source,
        options.normalized(),
        tooling_hash(),
        tool_identity(),
        template_hash(),
        inputs_hash(source, options.prologue),
    ):
        digest.update(part.encode())
        digest.update(b"\0")
    return digest.hexdigest()[:16]


def result_dir(key: str) -> Path:
    return paths.generated() / key


def load_result(key: str) -> dict | None:
    """A stored successful result, if it and all its files exist."""
    file = result_dir(key) / "result.json"
    if not file.exists():
        return None
    result = json.loads(file.read_text())
    if not all((result_dir(key) / name).exists() for name in result_files(result)):
        return None
    return result


def result_files(result: dict) -> list[str]:
    names = [still["file"] for still in result.get("stills", [])]
    for segment in (result.get("player") or {}).get("segments", []):
        names.extend(segment["frames"])
    names.extend(shot["file"] for shot in result.get("shots", []))
    if result.get("video"):
        names.append(result["video"])
    return names


def new_result_dir(key: str) -> Path:
    folder = result_dir(key)
    if folder.exists():
        shutil.rmtree(folder)
    folder.mkdir(parents=True)
    return folder


def store_result(key: str, result: dict) -> None:
    """Writes result.json last, so a half-written result is never found."""
    (result_dir(key) / "result.json").write_text(json.dumps(result, indent=1))


def store_failure(key: str, failure: dict) -> None:
    paths.failures().mkdir(parents=True, exist_ok=True)
    (paths.failures() / f"{key}.json").write_text(json.dumps(failure))


def load_failure(key: str) -> dict | None:
    file = paths.failures() / f"{key}.json"
    return json.loads(file.read_text()) if file.exists() else None


def clear_failures() -> None:
    shutil.rmtree(paths.failures(), ignore_errors=True)
