"""scripts/capped.sh: the memory cap around test runs (feature 018)."""

import os
import shutil
import subprocess
from pathlib import Path

import pytest

SCRIPT = Path(__file__).resolve().parents[2] / "scripts/capped.sh"


def _systemd_scopes() -> bool:
    try:
        probe = subprocess.run(
            ["systemd-run", "--user", "--scope", "--quiet", "true"],
            capture_output=True,
            timeout=20,
        )
    except (FileNotFoundError, subprocess.TimeoutExpired):
        return False
    return probe.returncode == 0


needs_systemd = pytest.mark.skipif(not _systemd_scopes(), reason="no systemd user scopes")


def capped(*command: str, env: dict[str, str] | None = None) -> subprocess.CompletedProcess:
    full = {k: v for k, v in os.environ.items() if k != "FAIRYFLOW_CAPPED"}
    full.update(env or {})
    return subprocess.run(
        [str(SCRIPT), *command], capture_output=True, text=True, env=full, timeout=60
    )


@needs_systemd
def test_passes_status_through():
    result = capped("sh", "-c", "echo out; exit 3")
    assert result.returncode == 3
    assert "out" in result.stdout


@needs_systemd
def test_reports_memory_limit():
    result = capped(
        "python3",
        "-c",
        "b=[bytearray(10**7) for _ in range(1000)]",
        env={"FAIRYFLOW_TEST_MEMORY": "200M"},
    )
    assert result.returncode != 0
    assert "reached its memory limit (200M)" in result.stderr
    assert "FAIRYFLOW_TEST_MEMORY" in result.stderr


@needs_systemd
def test_nested_call_does_not_create_scope():
    own = Path("/proc/self/cgroup").read_text()
    result = capped("cat", "/proc/self/cgroup", env={"FAIRYFLOW_CAPPED": "1"})
    assert result.stdout == own


def test_fallback_without_systemd(tmp_path):
    fake = tmp_path / "bin"
    fake.mkdir()
    (fake / "systemd-run").write_text("#!/bin/sh\necho 'no user bus' >&2\nexit 1\n")
    (fake / "systemd-run").chmod(0o755)
    for tool in ("bash", "env", "cut", "cat", "sh", "awk"):
        path = shutil.which(tool)
        assert path
        (fake / tool).symlink_to(path)
    result = capped("sh", "-c", "echo ran", env={"PATH": str(fake)})
    assert result.returncode == 0
    assert "memory cap unavailable" in result.stderr
    assert "ran" in result.stdout
