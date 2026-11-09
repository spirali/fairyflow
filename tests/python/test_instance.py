"""One running editor per project, and launch behavior (contracts/cli.md)."""

import os
import signal
import subprocess
import sys

from conftest import start_editor, stop_editor


def run_cli(*arguments):
    return subprocess.run(
        [sys.executable, "-m", "ff2", "open", *map(str, arguments), "--no-browser"],
        capture_output=True,
        text=True,
        timeout=30,
    )


def test_second_launch_reuses_the_running_editor(editor):
    second = run_cli(editor.project)
    assert second.returncode == 0
    assert second.stdout.strip() == editor.url
    assert editor.process.poll() is None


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


def test_a_too_new_project_is_refused(tmp_path):
    project = tmp_path / "talk"
    (project / "scenes").mkdir(parents=True)
    manifest = 'schema_version = 99\nresolution = [1, 1]\nscenes = ["a"]\n'
    (project / "project.toml").write_text(manifest)
    result = run_cli(project)
    assert result.returncode == 1
    assert "newer" in result.stderr
    assert (project / "project.toml").read_text() == manifest
