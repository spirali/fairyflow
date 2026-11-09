"""A crash loses nothing that was edited two seconds earlier (SC-007)."""

import json
import os
import signal
import time

from conftest import start_editor, stop_editor
from websockets.sync.client import connect


def send(socket, **message):
    socket.send(json.dumps(message))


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
