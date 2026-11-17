"""A crash loses nothing that was edited two seconds earlier (SC-007)."""

import json
import os
import signal
import time

import pytest

from conftest import start_editor, stop_editor
from websockets.sync.client import connect


def send(socket, **message):
    socket.send(json.dumps(message))


@pytest.mark.timing
def test_force_quit_two_seconds_after_an_edit_loses_nothing(tmp_path):
    project = tmp_path / "talk"
    editor = start_editor(project)
    url = f"ws://127.0.0.1:{editor.port}/ws?secret={editor.secret}"
    with connect(url, origin=f"http://127.0.0.1:{editor.port}") as socket:
        socket.recv(timeout=5)
        send(socket, type="pointer_down", x=100, y=100, tool="rect", extend=False)
        send(socket, type="pointer_move", x=300, y=300)
        send(socket, type="pointer_up", x=300, y=300)
        time.sleep(2)
    os.kill(editor.process.pid, signal.SIGKILL)
    editor.process.wait(timeout=10)

    scene = json.loads((project / "scenes/scene-1.json").read_text())
    assert [e["id"] for e in scene["elements"]] == ["rect1"]
    assert not list((project / "scenes").glob(".*.tmp"))

    reopened = start_editor(project)
    stop_editor(reopened)


def test_shutdown_saves_an_edit_made_just_before_it(tmp_path):
    project = tmp_path / "talk"
    editor = start_editor(project)
    url = f"ws://127.0.0.1:{editor.port}/ws?secret={editor.secret}"
    with connect(url, origin=f"http://127.0.0.1:{editor.port}") as socket:
        socket.recv(timeout=5)
        send(socket, type="pointer_down", x=100, y=100, tool="rect", extend=False)
        send(socket, type="pointer_up", x=100, y=100)
        time.sleep(0.05)
        stop_editor(editor)
    scene = json.loads((project / "scenes/scene-1.json").read_text())
    assert len(scene["elements"]) == 1


def test_reopening_a_project_and_showing_the_new_overlays_changes_no_file(tmp_path):
    """FR-025 / FR-024: feature 010 adds no file data. A project made before reopens with no
    file changes, and selecting rows and columns (their overlay) or listing assets writes nothing.
    The "no visual change" half is the golden-image tests: rendering is not changed."""
    import shutil
    from pathlib import Path

    from conftest import ConsoleClient, files_of

    project = tmp_path / "talk"
    editor = start_editor(project)
    client = ConsoleClient(editor)
    (project / "assets").mkdir(exist_ok=True)
    shutil.copy(Path(__file__).parents[1] / "fixtures/content/gradient.png", project / "assets/g.png")
    client.ok(
        "Rect(x=10, y=10); Ellipse(x=300, y=10); Line(0, 300, 200, 300); Text('Hi', x=10, y=500)\n"
        "Code('x = 1', 'python', x=10, y=700); Image('assets/g.png', x=900, y=10)\n"
        "Column(Text('a'), Text('b'), gap=24, x=1200, y=300); Row(Rect(w=40, h=40), Rect(w=40, h=40))"
    )
    time.sleep(1.5)
    client.close()
    stop_editor(editor)
    before = files_of(project)

    editor = start_editor(project)
    client = ConsoleClient(editor)
    for ids in (["column1"], ["text2"], ["row1"], ["rect1", "ellipse1"]):
        client.send(type="select", ids=ids)
    client.send(type="list_assets")
    client.wait_for("assets")
    time.sleep(1.5)
    client.close()
    stop_editor(editor)
    assert files_of(project) == before
