"""Which versions of a project's prologue.py the author has approved.

Approvals live outside the project, so a project cannot mark itself as approved.
"""

import hashlib
import json
import os
from pathlib import Path


def _approvals_path() -> Path:
    base = os.environ.get("XDG_DATA_HOME") or str(Path.home() / ".local/share")
    return Path(base) / "ff2" / "approved-prologues.json"


def _read_approvals() -> dict:
    try:
        return json.loads(_approvals_path().read_text())
    except (OSError, ValueError):
        return {}


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def is_approved(root: Path, data: bytes) -> bool:
    return _read_approvals().get(str(root.resolve())) == digest(data)


def approve(root: Path, data: bytes) -> None:
    approvals = _read_approvals()
    approvals[str(root.resolve())] = digest(data)
    path = _approvals_path()
    path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    temporary = path.with_name(f".{path.name}.tmp")
    descriptor = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(descriptor, "w") as file:
        json.dump(approvals, file, indent=2, sort_keys=True)
        file.flush()
        os.fsync(file.fileno())
    os.replace(temporary, path)
