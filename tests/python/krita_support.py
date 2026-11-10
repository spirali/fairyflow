"""A stand-in image editor on the editor's search path, for opening files."""

import json
import os
import stat
import time
from pathlib import Path

import pytest
from conftest import ConsoleClient, start_editor, stop_editor

FAKE = Path(__file__).resolve().parents[1] / "fixtures" / "editors" / "fake_editor.py"


class Programs:
    """Programs named like real editors that log their arguments."""

    def __init__(self, folder: Path):
        self.bin = folder / "bin"
        self.bin.mkdir()
        self.log = folder / "calls.log"

    def add(self, name: str, exit_code: int | None = None) -> None:
        exit_part = "" if exit_code is None else f"FF2_FAKE_EDITOR_EXIT={exit_code} "
        script = self.bin / name
        script.write_text(
            f"#!/bin/sh\nFF2_FAKE_EDITOR_LOG='{self.log}' {exit_part}exec python3 '{FAKE}' \"$@\"\n"
        )
        script.chmod(script.stat().st_mode | stat.S_IEXEC)

    def calls(self) -> list[list[str]]:
        if not self.log.exists():
            return []
        return [json.loads(line) for line in self.log.read_text().splitlines()]

    def wait_for_calls(self, count: int, timeout: float = 5) -> list[list[str]]:
        deadline = time.monotonic() + timeout
        while len(self.calls()) < count and time.monotonic() < deadline:
            time.sleep(0.02)
        return self.calls()

    def quit(self) -> None:
        Path(f"{self.log}.quit").write_text("")

    def environment(self, config_home: Path) -> dict:
        return {
            # Only the stand-ins and the basics, so an installed Krita is never found.
            "PATH": f"{self.bin}{os.pathsep}/usr/bin{os.pathsep}/bin",
            # Allowed programs are remembered here, never in the real one.
            "XDG_CONFIG_HOME": str(config_home),
        }


@pytest.fixture
def programs(tmp_path):
    instance = Programs(tmp_path)
    instance.add("krita")
    instance.add("inkscape")
    yield instance
    instance.quit()
    time.sleep(0.2)


@pytest.fixture
def krita_editor(tmp_path, programs):
    instance = start_editor(
        tmp_path / "talk", tmp_path / "data", programs.environment(tmp_path / "config")
    )
    yield instance
    stop_editor(instance)


@pytest.fixture
def krita_console(krita_editor):
    client = ConsoleClient(krita_editor)
    yield client
    client.close()


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]
