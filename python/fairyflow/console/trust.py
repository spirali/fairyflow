"""Which project folders the author trusts to run their code (feature 029, research R-03).

Trust is recorded on this computer, outside any project, so a project cannot trust itself. With
it goes a fingerprint of every project code file as it was when the editor last had the project
open: code that changed while the editor was closed is asked about again.
"""

import contextlib
import hashlib
import json
import logging
import os
import tempfile
from dataclasses import dataclass, field
from pathlib import Path

from fairyflow import _native

VERSION = 1


@dataclass
class Check:
    """`kind` is `"none"` (no prologue.py, so nothing to run), `"trusted"` or `"ask"`."""

    kind: str
    files: list[str] = field(default_factory=list)
    # `(file, "added" | "changed" | "removed")` since the folder was trusted.
    changes: list[tuple[str, str]] = field(default_factory=list)
    # The folder is trusted and its code is as it was.
    known: bool = False


def _store_path() -> Path:
    base = os.environ.get("XDG_DATA_HOME") or str(Path.home() / ".local/share")
    return Path(base) / "fairyflow" / "trusted-projects.json"


def _read() -> dict:
    """The trusted folders. A store that cannot be understood counts as empty."""
    path = _store_path()
    try:
        store = json.loads(path.read_bytes())
        if store["version"] != VERSION:
            raise ValueError(f"unknown version {store['version']!r}")
        projects = store["projects"]
        if not isinstance(projects, dict) or not all(
            isinstance(entry, dict) and isinstance(entry.get("files"), dict)
            for entry in projects.values()
        ):
            raise ValueError("not a list of trusted projects")
    except FileNotFoundError:
        return {}
    except (OSError, ValueError, KeyError, TypeError) as error:
        logging.getLogger("fairyflow").warning("%s could not be read: %s", path, error)
        return {}
    return projects


def _write(projects: dict) -> None:
    path = _store_path()
    path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    # A name of its own, as two editors may write at once. It is made with mode 0600.
    descriptor, temporary = tempfile.mkstemp(dir=path.parent, prefix=f".{path.name}.")
    try:
        with os.fdopen(descriptor, "w") as file:
            json.dump({"version": VERSION, "projects": projects}, file, indent=2, sort_keys=True)
            file.write("\n")
            file.flush()
            os.fsync(file.fileno())
        os.replace(temporary, path)
    except BaseException:
        with contextlib.suppress(OSError):
            os.unlink(temporary)
        raise


def _key(root) -> str:
    return str(Path(root).resolve())


def _fingerprints(root) -> dict[str, str]:
    found = {}
    for relative, absolute in _native.project_code_files(root):
        # A file that cannot be read cannot be imported either.
        with contextlib.suppress(OSError):
            found[relative] = hashlib.sha256(Path(absolute).read_bytes()).hexdigest()
    return found


def check(root) -> Check:
    """Whether the project's code may run now, and what has changed if it must be asked."""
    files = _fingerprints(root)
    entry = _read().get(_key(root))
    unchanged = entry is not None and entry["files"] == files
    if "prologue.py" not in files:
        return Check("none", sorted(files), known=unchanged)
    if unchanged:
        return Check("trusted", sorted(files), known=True)
    changes = []
    if entry is not None:
        stored = entry["files"]
        for name in sorted({*files, *stored}):
            if name not in stored:
                changes.append((name, "added"))
            elif name not in files:
                changes.append((name, "removed"))
            elif files[name] != stored[name]:
                changes.append((name, "changed"))
    return Check("ask", sorted(files), changes)


def trust(root) -> None:
    """Trusts the project folder, with its code as it is now."""
    projects = _read()
    projects[_key(root)] = {"files": _fingerprints(root)}
    _write(projects)


def record(root) -> None:
    """Notes the code of a trusted project as the editor sees it now. A folder that is not
    trusted stays so."""
    projects = _read()
    key = _key(root)
    if key in projects:
        projects[key] = {"files": _fingerprints(root)}
        _write(projects)


def withdraw(root) -> None:
    projects = _read()
    if projects.pop(_key(root), None) is not None:
        _write(projects)
