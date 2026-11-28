"""Project code in a running editor: trust, loading, and saves picked up from disk (feature 029).

The trust store itself is tested in `test_trust.py`, and loading in `test_code_load.py`.
"""

import contextlib
import time

import pytest
from conftest import ConsoleClient, start_editor, stop_editor

HELPER = "from fairyflow import Rect\ndef callout():\n    return Rect(x=1, y=2, w=30, h=40)\n"


@pytest.fixture
def project(tmp_path):
    root = tmp_path / "talk"
    root.mkdir()
    return root


@pytest.fixture
def opened(project, tmp_path):
    """Opens the project (or another folder) in an editor of its own; all are closed after."""
    made = []

    def open_project(folder=project):
        editor = start_editor(folder, tmp_path / "data")
        client = ConsoleClient(editor)
        made.append((editor, client))
        return editor, client

    yield open_project
    for editor, client in made:
        close(editor, client)


def close(editor, client):
    client.close()
    stop_editor(editor)


def wait_code(client, state, timeout=10):
    """Waits until the project's code is in `state` and the console is free."""
    deadline = time.monotonic() + timeout

    def reached():
        codes = [m for m in client.messages if m["type"] == "code_status"]
        consoles = [m for m in client.messages if m["type"] == "console_state"]
        return bool(codes) and codes[-1]["state"] == state and consoles[-1]["state"] == "idle"

    while not reached():
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise TimeoutError(f"the code never was {state}: {client.messages}")
        with contextlib.suppress(TimeoutError):
            client._next(remaining)


def wait_line(client, words, timeout=10):
    """The first log line holding `words`, whenever it arrived."""
    deadline = time.monotonic() + timeout
    while True:
        for message in client.messages:
            if message["type"] == "console_line" and words in message["text"]:
                return message
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise TimeoutError(f"no line about {words}: {client.messages}")
        with contextlib.suppress(TimeoutError):
            client._next(remaining)


def trust(client):
    client.wait_for("trust_question")
    client.messages.clear()
    client.send(type="trust_answer", trust=True)
    wait_code(client, "loaded")


errors = ConsoleClient.error_texts


def test_a_trusted_helper_can_be_called(project, opened):
    (project / "prologue.py").write_text(HELPER)
    _, client = opened()
    trust(client)
    client.ok("callout()")
    assert [row["id"] for row in client.state["tree"]] == ["rect1"]
    client.ok("undo()")
    assert client.state["tree"] == []


def test_a_declined_project_does_not_run(project, opened, tmp_path):
    marker = tmp_path / "ran"
    (project / "prologue.py").write_text(f"open({str(marker)!r}, 'w')\n{HELPER}")
    _, client = opened()
    client.wait_for("trust_question")
    client.send(type="trust_answer", trust=False)
    client.wait_for_notice("was not run")
    assert "NameError" in errors(client.run("callout()"))[0]
    client.ok("Rect()")
    assert not marker.exists()
    # Trusting later runs it.
    client.messages.clear()
    client.send(type="trust_project")
    wait_code(client, "loaded")
    assert marker.exists()


def test_trust_is_remembered_until_code_changes_while_closed(project, opened, tmp_path):
    (project / "helpers.py").write_text("N = 1\n")
    (project / "prologue.py").write_text("from helpers import N\n")
    editor, client = opened()
    trust(client)
    close(editor, client)
    assert (tmp_path / "data/fairyflow/trusted-projects.json").exists()
    assert sorted(p.name for p in project.iterdir()) == [
        "helpers.py", "project.toml", "prologue.py", "scenes",
    ]

    editor, client = opened()
    wait_code(client, "loaded")
    assert client.value("N") == "1"
    assert not [m for m in client.messages if m["type"] == "trust_question"]
    close(editor, client)

    marker = tmp_path / "ran"
    (project / "helpers.py").write_text(f"open({str(marker)!r}, 'w')\nN = 2\n")
    editor, client = opened()
    question = client.wait_for("trust_question")
    assert question["changes"] == [{"file": "helpers.py", "change": "changed"}]
    assert question["files"] == ["helpers.py", "prologue.py"]
    assert not marker.exists()
    client.close()
    second = ConsoleClient(editor)
    assert second.wait_for("trust_question") == question, "asked again of a new window"
    assert not marker.exists()
    second.close()


def test_saves_reload_by_themselves_and_stay_trusted(project, opened):
    (project / "prologue.py").write_text("from parts.size import N\n")
    (project / "parts").mkdir()
    (project / "parts/size.py").write_text("N = 1\n")
    editor, client = opened()
    trust(client)
    for n in (2, 3):
        client.messages.clear()
        (project / "parts/size.py").write_text(f"N = {n}\n")
        wait_line(client, "Reloaded parts/size.py")
        wait_code(client, "loaded")
        assert client.value("N") == str(n)
    # A folder made while the editor is open is watched as well.
    client.messages.clear()
    (project / "late/deep").mkdir(parents=True)
    (project / "late/deep/more.py").write_text("M = 1\n")
    wait_line(client, "late/deep/more.py")
    wait_code(client, "loaded")
    (project / "prologue.py").write_text("from late.deep.more import M\n")
    wait_line(client, "Reloaded prologue.py")
    wait_code(client, "loaded")
    client.messages.clear()
    (project / "late/deep/more.py").write_text("M = 5\n")
    wait_line(client, "Reloaded late/deep/more.py")
    wait_code(client, "loaded")
    assert client.value("M") == "5"
    assert not [m for m in client.messages if m["type"] == "trust_question"]
    close(editor, client)

    _, client = opened()
    wait_code(client, "loaded")
    assert not [m for m in client.messages if m["type"] == "trust_question"]


def test_a_withdrawn_project_is_asked_about_again(project, opened):
    (project / "prologue.py").write_text("N = 1\n")
    editor, client = opened()
    trust(client)
    client.send(type="withdraw_trust")
    wait_code(client, "untrusted")
    assert client.value("N") == "1", "what was loaded stays"
    close(editor, client)
    _, client = opened()
    client.wait_for("trust_question")


def test_a_failing_file_shows_where_and_editing_works(project, opened):
    (project / "prologue.py").write_text("1 / 0\n")
    _, client = opened()
    client.wait_for("trust_question")
    client.messages.clear()
    client.send(type="trust_answer", trust=True)
    wait_code(client, "failed")
    line = wait_line(client, "ZeroDivisionError")
    assert line["locations"] == [{"file": "prologue.py", "line": 1}]
    status = [m for m in client.messages if m["type"] == "code_status"][-1]
    assert status["error"] == "ZeroDivisionError: division by zero"
    assert status["location"] == {"file": "prologue.py", "line": 1}
    client.ok("Rect()")
    assert len(client.state["tree"]) == 1


def test_edits_while_loading_are_refused_and_reported(project, opened):
    (project / "prologue.py").write_text("from fairyflow import Rect\nRect(x=1, y=1, w=5, h=5)\n")
    _, client = opened()
    client.wait_for("trust_question")
    client.messages.clear()
    client.send(type="trust_answer", trust=True)
    wait_code(client, "failed")
    assert "while prologue.py loads" in wait_line(client, "Error")["text"]
    assert client.state["tree"] == []


def test_reload_prologue_trusts_the_project(project, opened):
    (project / "prologue.py").write_text("N = 1\n")
    editor, client = opened()
    client.wait_for("trust_question")
    client.send(type="trust_answer", trust=False)
    client.messages.clear()
    client.ok("reload_prologue()")
    assert client.value("N") == "1"
    client.messages.clear()
    (project / "prologue.py").write_text("N = 2\n")
    wait_line(client, "Reloaded prologue.py")
    close(editor, client)

    _, client = opened()
    wait_code(client, "loaded")
    assert client.value("N") == "2"


def test_a_file_that_never_finishes_can_be_interrupted(project, opened, tmp_path):
    looping = tmp_path / "looping"
    (project / "prologue.py").write_text(f"open({str(looping)!r}, 'w')\nwhile True: pass\n")
    _, client = opened()
    client.wait_for("trust_question")
    client.messages.clear()
    client.send(type="trust_answer", trust=True)
    deadline = time.monotonic() + 10
    while not looping.exists():
        assert time.monotonic() < deadline, "the load never started"
        time.sleep(0.01)
    client.send(type="console_interrupt")
    wait_code(client, "failed")
    assert client.value("1 + 1") == "2"


# ---- Feature 012, User Story 4: the in-app prologue editor ------------------


def test_edit_prologue_asks_the_editor_to_open_it(project, opened):
    (project / "prologue.py").write_text(HELPER)
    _, client = opened()
    trust(client)
    client.ok("project.edit_prologue()")
    opened_file = next((m for m in client.messages if m["type"] == "project_file"), None)
    if opened_file is None:
        opened_file = client.wait_for("project_file")
    assert opened_file["file"] == "prologue"
    assert opened_file["text"] == HELPER
