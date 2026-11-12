"""prologue.py runs only with approval, and can never get in the way."""

import json
import time

import pytest
from conftest import ConsoleClient, start_editor, stop_editor, wait_saved

HELPER = "def callout():\n    return Rect(x=1, y=2, w=30, h=40)\n"


@pytest.fixture
def project(tmp_path):
    root = tmp_path / "talk"
    root.mkdir()
    return root


def open_project(project, data):
    editor = start_editor(project, data)
    return editor, ConsoleClient(editor)


def wait_idle(client, timeout=5):
    deadline = time.monotonic() + timeout
    while True:
        message = client._next(deadline - time.monotonic())
        if message and message["type"] == "console_state" and message["state"] == "idle":
            return


def approve(client):
    client.wait_for("prologue_question")
    client.send(type="prologue_answer", approve=True)
    wait_idle(client)


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


def close(editor, client):
    client.close()
    stop_editor(editor)


def test_an_approved_helper_can_be_called(project, tmp_path):
    (project / "prologue.py").write_text(HELPER)
    editor, client = open_project(project, tmp_path / "data")
    approve(client)
    client.ok("callout()")
    assert [row["id"] for row in client.state["tree"]] == ["rect1"]
    client.ok("undo()")
    assert client.state["tree"] == []
    close(editor, client)


def test_a_project_without_the_file_asks_nothing(tmp_path):
    editor, client = open_project(tmp_path / "talk", tmp_path / "data")
    assert client.value("1 + 1") == "2"
    assert not [m for m in client.messages if m["type"] == "prologue_question"]
    close(editor, client)


def test_a_declined_file_does_not_run(project, tmp_path):
    marker = tmp_path / "ran"
    (project / "prologue.py").write_text(f"open({str(marker)!r}, 'w')\n{HELPER}")
    editor, client = open_project(project, tmp_path / "data")
    client.wait_for("prologue_question")
    client.send(type="prologue_answer", approve=False)
    assert "NameError" in errors(client.run("callout()"))[0]
    client.ok("Rect()")
    assert not marker.exists()
    close(editor, client)


def test_approval_is_remembered_and_lives_outside_the_project(project, tmp_path):
    (project / "prologue.py").write_text(HELPER)
    editor, client = open_project(project, tmp_path / "data")
    approve(client)
    close(editor, client)
    assert (tmp_path / "data/ff2/approved-prologues.json").exists()
    assert sorted(p.name for p in project.iterdir()) == ["project.toml", "prologue.py", "scenes"]

    editor, client = open_project(project, tmp_path / "data")
    wait_idle(client)
    client.ok("callout()")
    assert not [m for m in client.messages if m["type"] == "prologue_question"]
    close(editor, client)


def test_a_changed_file_asks_again(project, tmp_path):
    (project / "prologue.py").write_text(HELPER)
    editor, client = open_project(project, tmp_path / "data")
    approve(client)
    close(editor, client)
    (project / "prologue.py").write_text(HELPER + "# changed\n")
    editor, client = open_project(project, tmp_path / "data")
    client.wait_for("prologue_question")
    close(editor, client)


def test_a_copied_project_asks_again(project, tmp_path):
    import shutil

    (project / "prologue.py").write_text(HELPER)
    editor, client = open_project(project, tmp_path / "data")
    approve(client)
    close(editor, client)
    copy = tmp_path / "copy"
    shutil.copytree(project, copy)
    editor, client = open_project(copy, tmp_path / "data")
    client.wait_for("prologue_question")
    close(editor, client)


def test_a_project_cannot_approve_itself(project, tmp_path):
    (project / "prologue.py").write_text(HELPER)
    (project / "approved-prologues.json").write_text(json.dumps({str(project): "x"}))
    editor, client = open_project(project, tmp_path / "data")
    client.wait_for("prologue_question")
    close(editor, client)


def test_a_failing_file_shows_the_error_and_editing_works(project, tmp_path):
    (project / "prologue.py").write_text("1 / 0\n")
    editor, client = open_project(project, tmp_path / "data")
    client.wait_for("prologue_question")
    client.messages.clear()
    client.send(type="prologue_answer", approve=True)
    wait_idle(client)
    assert "ZeroDivisionError" in errors([m for m in client.messages if m["type"] == "console_line"])[0]
    client.ok("Rect()")
    assert len(client.state["tree"]) == 1
    close(editor, client)


def test_edits_while_loading_are_refused_and_reported(project, tmp_path):
    (project / "prologue.py").write_text("Rect(x=1, y=1, w=5, h=5)\n")
    editor, client = open_project(project, tmp_path / "data")
    client.wait_for("prologue_question")
    client.messages.clear()
    client.send(type="prologue_answer", approve=True)
    wait_idle(client)
    lines = [m for m in client.messages if m["type"] == "console_line"]
    assert "while prologue.py loads" in errors(lines)[0]
    assert client.state["tree"] == []
    wait_saved()
    close(editor, client)


def test_reload_loads_changes_and_counts_as_approval(project, tmp_path):
    (project / "prologue.py").write_text("def helper():\n    return 1\n")
    editor, client = open_project(project, tmp_path / "data")
    approve(client)
    assert client.value("helper()") == "1"
    (project / "prologue.py").write_text("def helper():\n    return 2\n")
    client.ok("reload_prologue()")
    assert client.value("helper()") == "2"
    close(editor, client)

    editor, client = open_project(project, tmp_path / "data")
    wait_idle(client)
    assert client.value("helper()") == "2"
    close(editor, client)


def test_reload_after_declining_loads_the_helpers(project, tmp_path):
    (project / "prologue.py").write_text(HELPER)
    editor, client = open_project(project, tmp_path / "data")
    client.wait_for("prologue_question")
    client.send(type="prologue_answer", approve=False)
    client.ok("reload_prologue()")
    client.ok("callout()")
    close(editor, client)


def test_a_file_that_never_finishes_can_be_interrupted(project, tmp_path):
    (project / "prologue.py").write_text("while True: pass\n")
    editor, client = open_project(project, tmp_path / "data")
    client.wait_for("prologue_question")
    client.send(type="prologue_answer", approve=True)
    time.sleep(0.3)
    client.send(type="console_interrupt")
    wait_idle(client)
    assert client.value("1 + 1") == "2"
    close(editor, client)


def test_the_question_is_asked_again_for_a_new_window(project, tmp_path):
    (project / "prologue.py").write_text(HELPER)
    editor, client = open_project(project, tmp_path / "data")
    client.wait_for("prologue_question")
    client.close()
    second = ConsoleClient(editor)
    second.wait_for("prologue_question")
    close(editor, second)


# ---- Feature 012, User Story 4: the in-app prologue editor ------------------


def save_in_editor(client, text):
    client.send(type="open_project_file", file="prologue")
    opened = client.wait_for("project_file")
    client.send(type="save_project_file", file="prologue", text=text, base_digest=opened["digest"])
    client.wait_for("project_file_saved")
    wait_idle(client)


def test_saving_in_the_editor_runs_the_prologue_without_asking(project, tmp_path):
    editor, client = open_project(project, tmp_path / "data")
    save_in_editor(client, "def hi():\n    return 1\n")
    assert client.value("hi()") == "1"
    assert not any(m["type"] == "prologue_question" for m in client.messages)
    close(editor, client)

    # The saved version counts as approved; a change made elsewhere still asks.
    editor, client = open_project(project, tmp_path / "data")
    wait_idle(client)
    assert client.value("hi()") == "1"
    close(editor, client)
    (project / "prologue.py").write_text("def hi():\n    return 2\n")
    editor, client = open_project(project, tmp_path / "data")
    client.wait_for("prologue_question")
    close(editor, client)


def test_edit_prologue_asks_the_editor_to_open_it(project, tmp_path):
    (project / "prologue.py").write_text(HELPER)
    editor, client = open_project(project, tmp_path / "data")
    approve(client)
    client.ok("project.edit_prologue()")
    opened = next((m for m in client.messages if m["type"] == "project_file"), None)
    if opened is None:
        opened = client.wait_for("project_file")
    assert opened["file"] == "prologue"
    assert opened["text"] == HELPER
    close(editor, client)
