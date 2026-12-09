"""SC-005 / R-01: what a toolbar tool creates is what its echo creates when typed in the console.

Each tool action runs through the editor as the window would send it. Its echo is then run in
the console on the document as it was before (the tool's step undone), and the two new elements
must be equal apart from their IDs.
"""

import ast
import contextlib
import json

import pytest


def settle(console):
    with contextlib.suppress(TimeoutError):
        while True:
            console._next(0.2)


def element(console, element_id: str) -> dict:
    """The element's stored form, without its ID and name."""
    text = ast.literal_eval(console.value(f"scene._ctx.doc.element_json(scene.id, {element_id!r})"))
    data = json.loads(text)
    data.pop("id", None)
    data.pop("name", None)
    return data


def gui_action(console, messages: list[dict]) -> tuple[str, str]:
    """Sends a tool action's messages; returns the new element's ID and the echo."""
    console.messages.clear()
    for message in messages:
        console.send(**message)
    finished = console.wait_for("tool_finished")
    settle(console)
    echoes = [m["text"] for m in console.messages if m["type"] == "console_line" and m["kind"] == "echo"]
    assert len(echoes) == 1, echoes
    return finished["id"], echoes[0]


def compare(console, messages: list[dict]) -> str:
    console.ok("import json")
    by_tool_id, echo = gui_action(console, messages)
    by_tool = element(console, by_tool_id)
    console.ok("undo()")
    console.ok(f"_made = {echo}")
    by_console_id = console.value("_made.id").strip("'")
    by_console = element(console, by_console_id)
    console.ok("undo()")
    assert by_tool == by_console, f"{echo}: tool and console differ"
    # The ID prefix is defined once, so the tool and the console name a new element alike.
    assert by_tool_id.rstrip("0123456789") == by_console_id.rstrip("0123456789"), (by_tool_id, by_console_id)
    return echo


def press(x, y, tool, **extra):
    return {"type": "pointer_down", "x": x, "y": y, "tool": tool, "extend": False, **extra}


def up(x, y, constrain=False):
    return {"type": "pointer_up", "x": x, "y": y, "constrain": constrain}


def move(x, y, constrain=False):
    return {"type": "pointer_move", "x": x, "y": y, "constrain": constrain}


TEXT_CASES = {
    "text by click": [press(120, 80, "text"), up(120, 80),
                      {"type": "editor_update", "source": "Hello <text color='red'>world</text>"},
                      {"type": "editor_commit"}],
    "text by box": [press(400, 300, "text"), move(300, 250), move(200, 100), up(200, 100),
                    {"type": "editor_update", "source": "Box"}, {"type": "editor_commit"}],
    "code": [press(50, 60, "code"), up(50, 60),
             {"type": "editor_update", "source": "x = 1\nprint(x)"}, {"type": "editor_commit"}],
}


@pytest.mark.parametrize("case", list(TEXT_CASES))
def test_text_and_code_tools_match_their_echo(console, case):
    echo = compare(console, TEXT_CASES[case])
    assert echo.startswith(("Text(", "Code("))


SHAPE_CASES = {
    "ellipse by drag": [press(100, 100, "ellipse"), move(250, 175), move(400, 250), up(400, 250)],
    "ellipse by click": [press(500, 400, "ellipse"), up(500, 400)],
    "circle with shift": [press(400, 400, "ellipse"), move(300, 350, True), move(250, 300, True), up(250, 300, True)],
    "line by drag": [press(100, 100, "line"), move(250, 150), move(400, 200), up(400, 200)],
    "line at 45 degrees": [press(100, 100, "line"), move(250, 240, True), move(400, 380, True), up(400, 380, True)],
    "line by click": [press(600, 600, "line"), up(600, 600)],
    "arrow by drag": [press(100, 100, "arrow"), move(250, 150), move(400, 200), up(400, 200)],
    "square with shift": [press(100, 100, "rect"), move(200, 130, True), move(300, 160, True), up(300, 160, True)],
}


@pytest.mark.parametrize("case", list(SHAPE_CASES))
def test_shape_tools_match_their_echo(console, case):
    echo = compare(console, SHAPE_CASES[case])
    assert echo.startswith(("Ellipse(", "Line(", "Rect(", "Arrow("))


def test_image_dialog_matches_its_echo(console, editor):
    """Choosing an image in the dialog places it at once (`place_image`): no press or drag."""
    import shutil
    from pathlib import Path

    fixture = Path(__file__).parents[1] / "fixtures" / "content" / "gradient.png"
    (editor.project / "assets").mkdir(exist_ok=True)
    shutil.copy(fixture, editor.project / "assets" / "g.png")
    console.ok("import json")
    console.messages.clear()
    console.send(type="place_image", path="assets/g.png")
    settle(console)
    echoes = [m["text"] for m in console.messages if m["type"] == "console_line" and m["kind"] == "echo"]
    assert len(echoes) == 1, echoes
    assert echoes[0].startswith('Image("assets/g.png"'), echoes[0]
    (by_dialog_id,) = console.state["selection"]
    by_dialog = element(console, by_dialog_id)
    console.ok("undo()")
    console.ok(f"_made = {echoes[0]}")
    by_console_id = console.value("_made.id").strip("'")
    assert by_dialog == element(console, by_console_id), f"{echoes[0]}: dialog and console differ"
    assert by_dialog_id.rstrip("0123456789") == by_console_id.rstrip("0123456789")


def test_arrow_to_token_matches_its_echo(console):
    console.ok("import json")
    console.ok('Code("def f():\\n    «ret:return» 42", "python", x=600, y=400, size=48)')
    console.send(type="open_editor", id="code1")
    console.wait_for("editor_opened")
    console.messages.clear()
    console.send(type="arrow_to_token", tag="ret")
    settle(console)
    echoes = [m["text"] for m in console.messages if m["type"] == "console_line" and m["kind"] == "echo"]
    assert echoes == ['code1.arrow_to("ret")']
    by_button = element(console, "path1")
    console.ok("undo()")
    console.ok(f"_made = {echoes[0]}")
    by_console = element(console, console.value("_made.id").strip("'"))
    assert by_button == by_console

