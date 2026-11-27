"""Commands either finish completely or change nothing, and never stop the editor."""

import json
import os
import signal
import time

import pytest
from conftest import ConsoleClient, files_of, start_editor, stop_editor, wait_for_rows, wait_saved


@pytest.mark.parametrize(
    "command",
    [
        "rect1.x = 5; 1 / 0",
        "Rect(x=1, y=1, w=5, h=5); raise ValueError('no')",
        "project.add_scene('two').Rect(x=1, y=1, w=5, h=5); 1 / 0",
        "rect1.w = -1",
        "rect1.delete(); rect1.x",
        "scene.elements.move(1, 1); scene = 2",
    ],
)
def test_failing_commands_leave_files_byte_identical(editor, console, command):
    console.ok("Rect(x=100, y=100, w=100, h=100)")
    wait_saved()
    before = files_of(editor.project)
    lines = console.run(command)
    assert any(line["kind"] == "error" for line in lines)
    wait_saved()
    assert files_of(editor.project) == before


def wait_state(console, state, timeout):
    deadline = time.monotonic() + timeout
    while True:
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise TimeoutError(f"state {state} not reached")
        message = console._next(remaining)
        if message and message["type"] == "console_state" and message["state"] == state:
            return time.monotonic()


@pytest.mark.timing
def test_a_python_loop_stops_within_a_second(editor, console):
    console.ok("Rect(x=1, y=1, w=5, h=5)")
    wait_saved()
    before = files_of(editor.project)
    console.send(type="console_run", text="rect1.x = 50\nwhile True: pass")
    wait_state(console, "running", 5)
    time.sleep(0.2)
    start = time.monotonic()
    console.send(type="console_interrupt")
    stopped = wait_state(console, "idle", 5)
    assert stopped - start < 1
    wait_saved()
    assert files_of(editor.project) == before
    assert console.value("1 + 1") == "2"


@pytest.mark.timing
def test_editor_stays_responsive_during_a_loop(editor, console):
    console.ok("Rect(x=1, y=1, w=100, h=100)")
    console.send(type="console_run", text="while True: pass")
    wait_state(console, "running", 5)

    console.send(type="select", ids=["rect1"])
    start = time.monotonic()
    console.wait_for("selection", 2)
    assert console.state["selection"] == ["rect1"]
    assert time.monotonic() - start < 0.5

    console.send(type="viewport", width=640, height=360, dpr=1)
    deadline = time.monotonic() + 2
    while True:
        frame = console.socket.recv(timeout=deadline - time.monotonic())
        if isinstance(frame, bytes):
            break
    console.send(type="delete_selection")
    assert console.wait_for("refused", 2)["reason"] == "A console command is running"
    console.send(type="console_interrupt")
    wait_state(console, "idle", 5)


LONG_NATIVE_CALL = "sum(range(10**11))"


def test_a_native_call_is_abandoned_and_the_editor_can_stop(tmp_path):
    project = tmp_path / "talk"
    editor = start_editor(project, tmp_path / "data")
    console = ConsoleClient(editor)
    console.ok("Rect(x=1, y=1, w=5, h=5)")
    console.send(type="console_run", text=LONG_NATIVE_CALL)
    wait_state(console, "running", 5)
    time.sleep(0.2)
    start = time.monotonic()
    console.send(type="console_interrupt")
    abandoned = wait_state(console, "abandoned", 5)
    assert abandoned - start <= 2.5

    console.send(type="pointer_down", x=500, y=500, tool="rect", extend=False)
    console.send(type="pointer_up", x=500, y=500)
    wait_for_rows(console, 2)

    # A file changed on disk during the abandoned command loads and is kept.
    time.sleep(0.5)
    path = project / "scenes/scene-1.json"
    data = json.loads(path.read_text())
    data["elements"] = data["elements"][:1]
    text = json.dumps(data, indent=2) + "\n"
    path.write_text(text)
    wait_for_rows(console, 1)
    time.sleep(0.5)
    assert path.read_text() == text

    console.send(type="console_run", text="1 + 1")
    assert console.wait_for("refused", 2)["reason"] == "A console command is running"

    start = time.monotonic()
    os.kill(editor.process.pid, signal.SIGTERM)
    editor.process.wait(timeout=5)
    assert time.monotonic() - start < 5


@pytest.mark.timing
def test_moving_200_elements_is_on_screen_within_500_ms(tmp_path):
    project = tmp_path / "talk"
    (project / "scenes").mkdir(parents=True)
    repo = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    fixture = os.path.join(repo, "tests/fixtures/scene_200.json")
    (project / "scenes/many.json").write_bytes(open(fixture, "rb").read())
    (project / "project.toml").write_text(
        'schema_version = 9\nresolution = [1920, 1080]\nscenes = ["many"]\n'
    )
    editor = start_editor(project, tmp_path / "data")
    console = ConsoleClient(editor)
    console.send(type="viewport", width=1280, height=720, dpr=1)
    while not isinstance(frame := console.socket.recv(timeout=5), bytes):
        pass
    console.send(type="frame_ack", seq=int.from_bytes(frame[:4], "little"))
    time.sleep(0.1)

    start = time.monotonic()
    console.send(type="console_run", text="scene.elements.move(5, 0)")
    while not isinstance(frame := console.socket.recv(timeout=5), bytes):
        pass
    elapsed = time.monotonic() - start
    assert elapsed < 0.5, elapsed
    console.close()
    stop_editor(editor)
