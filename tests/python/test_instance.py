"""One running editor per project, and launch behavior (contracts/cli.md)."""

import os
import signal
import subprocess
import sys
import time

from conftest import ConsoleClient, start_editor, stop_editor


def run_cli(*arguments):
    return subprocess.run(
        [sys.executable, "-m", "fairyflow", "open", *map(str, arguments), "--no-browser", "--yes"],
        capture_output=True,
        text=True,
        timeout=30,
    )


def test_version_flag():
    from fairyflow import _native

    result = subprocess.run(
        [sys.executable, "-m", "fairyflow", "--version"], capture_output=True, text=True, timeout=30
    )
    assert result.returncode == 0
    assert result.stdout == f"FairyFlow {_native.VERSION}\n"
    assert _native.VERSION.startswith("2.")


def test_second_launch_reuses_the_running_editor(editor):
    second = run_cli(editor.project)
    assert second.returncode == 0
    assert second.stdout == f"{editor.url}\n"
    reuse = f"reusing the process already running for this project (pid {editor.process.pid})"
    assert reuse in second.stderr
    assert "This terminal is done" in second.stderr
    assert editor.process.poll() is None


def test_a_started_editor_says_so_and_reports_its_events(editor):
    from fairyflow import _native

    def wait_for_line(words):
        deadline = time.monotonic() + 5
        while words not in (text := editor.stderr_path.read_text()):
            assert time.monotonic() < deadline, f"no {words!r} in {text!r}"
            time.sleep(0.05)

    # The header is written before the address that `start_editor` waits for.
    header = editor.stderr_path.read_text()
    assert f"started a new process (pid {editor.process.pid})" in header
    assert f"Flow  {_native.VERSION}" in header
    client = ConsoleClient(editor)
    wait_for_line("browser connected (editor)")
    client.ok("Rect()")
    wait_for_line("saved 1 file")
    client.close()
    wait_for_line("browser disconnected (editor)")
    stop_editor(editor)
    text = editor.stderr_path.read_text()
    assert "Stopped. All changes are saved." in text
    assert "\x1b" not in text


def test_killed_editor_does_not_block_a_new_launch(tmp_path):
    project = tmp_path / "talk"
    first = start_editor(project)
    os.kill(first.process.pid, signal.SIGKILL)
    first.process.wait(timeout=10)
    second = start_editor(project)
    assert second.url != first.url
    stop_editor(second)


def test_two_projects_can_run_together(tmp_path):
    first = start_editor(tmp_path / "one")
    second = start_editor(tmp_path / "two")
    assert first.port != second.port
    stop_editor(first)
    stop_editor(second)


def test_stops_cleanly_on_sigterm(editor):
    stop_editor(editor)
    assert editor.process.returncode == 0


def test_a_file_as_the_project_is_refused(tmp_path):
    path = tmp_path / "file"
    path.write_text("x")
    result = run_cli(path)
    assert result.returncode == 1
    assert "not a folder" in result.stderr


def test_an_invalid_project_names_the_file_and_changes_nothing(tmp_path):
    project = tmp_path / "talk"
    project.mkdir()
    manifest = project / "project.toml"
    manifest.write_text("not = [valid")
    result = run_cli(project)
    assert result.returncode == 1
    assert "project.toml" in result.stderr
    assert manifest.read_text() == "not = [valid"


def test_a_project_of_another_schema_version_is_refused(tmp_path):
    project = tmp_path / "talk"
    (project / "scenes").mkdir(parents=True)
    manifest = 'schema_version = 99\nresolution = [1, 1]\nscenes = ["a"]\n'
    (project / "project.toml").write_text(manifest)
    result = run_cli(project)
    assert result.returncode == 1
    assert "not supported" in result.stderr
    assert (project / "project.toml").read_text() == manifest


# ---- Creating a project ------------------------------------------------------


def test_a_missing_project_is_not_created_without_a_terminal_or_yes(tmp_path):
    result = subprocess.run(
        [sys.executable, "-m", "fairyflow", "open", str(tmp_path / "talk"), "--no-browser"],
        capture_output=True,
        text=True,
        timeout=30,
        stdin=subprocess.DEVNULL,
    )
    assert result.returncode == 1
    assert "--yes" in result.stderr
    assert not (tmp_path / "talk").exists()


def test_yes_and_a_theme_create_a_light_project(tmp_path):
    from fairyflow.__main__ import create_if_missing

    assert create_if_missing(tmp_path / "talk", True, "light")
    manifest = (tmp_path / "talk" / "project.toml").read_text()
    assert 'background = "#ffffffff"' in manifest
    for name in ("shape", "line", "arrow", "text", "code"):
        assert f"[styles.{name}]" in manifest
    assert '[styles.shape]\nfill = "#000000ff"' in manifest
    assert "[defaults" not in manifest and "[colors]" not in manifest
    assert (tmp_path / "talk" / "scenes").is_dir()


def test_yes_without_a_theme_creates_a_light_project(tmp_path):
    from fairyflow._native import init_project
    from fairyflow.__main__ import create_if_missing

    assert create_if_missing(tmp_path / "talk", True, None)
    init_project(tmp_path / "light", "light")
    manifests = [tmp_path / name / "project.toml" for name in ("talk", "light")]
    assert manifests[0].read_text() == manifests[1].read_text()


def test_the_prompt_asks_to_create_and_for_a_theme(tmp_path, monkeypatch, capsys):
    from fairyflow import __main__ as cli

    monkeypatch.setattr(cli.sys.stdin, "isatty", lambda: True, raising=False)
    answers = iter(["", "blue", ""])
    monkeypatch.setattr("builtins.input", lambda _question: next(answers))
    assert cli.create_if_missing(tmp_path / "talk", False, None)
    assert 'background = "#ffffffff"' in (tmp_path / "talk" / "project.toml").read_text()
    asked = capsys.readouterr()
    assert asked.out == ""
    assert "Theme, light or dark? [light] " in asked.err
    assert "Please answer light or dark." in asked.err


def test_answering_no_creates_nothing(tmp_path, monkeypatch):
    from fairyflow import __main__ as cli

    monkeypatch.setattr(cli.sys.stdin, "isatty", lambda: True, raising=False)
    monkeypatch.setattr("builtins.input", lambda _question: "n")
    assert not cli.create_if_missing(tmp_path / "talk", False, None)
    assert not (tmp_path / "talk").exists()
