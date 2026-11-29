"""Each GUI edit's echo, run on the prior project, makes the same edit (SC-002)."""

import json
import re
import shutil

import pytest
from conftest import ConsoleClient, start_editor, stop_editor, wait_saved


def project_data(project):
    manifest = (project / "project.toml").read_text()
    names = re.search(r"scenes = \[(.*?)\]", manifest, re.S).group(1)
    scenes = {}
    for path in sorted((project / "scenes").glob("*.json")):
        data = json.loads(path.read_text())
        data.pop("id")
        scenes[path.stem] = data
    return re.findall(r'"([^"]+)"', names), scenes


def gui_drag(client, start, end, tool="select"):
    client.send(type="pointer_down", x=start[0], y=start[1], tool=tool, extend=False)
    client.send(type="pointer_move", x=end[0], y=end[1])
    client.send(type="pointer_up", x=end[0], y=end[1])


def current(client):
    return client.state["current_scene"]


def by_name(client, name):
    return next(s["id"] for s in client.state["scenes"] if s["name"] == name)


CASES = {
    "move one": lambda c: gui_drag(c, (150, 150), (400.5, 300)),
    "move several": lambda c: (
        c.send(type="select", ids=["rect1", "rect2"]),
        gui_drag(c, (150, 150), (160, 170)),
    ),
    "draw": lambda c: gui_drag(c, (700, 700), (900, 850), "rect"),
    "click to create": lambda c: gui_drag(c, (700, 700), (700, 700), "rect"),
    "delete one": lambda c: (
        c.send(type="select", ids=["rect1"]),
        c.send(type="delete_selection"),
    ),
    "delete several": lambda c: (
        c.send(type="select", ids=["rect1", "rect2"]),
        c.send(type="delete_selection"),
    ),
    "rename element": lambda c: c.send(type="rename_element", id="rect1", name="title"),
    "clear element name": lambda c: c.send(type="rename_element", id="rect2", name=None),
    "add scene": lambda c: c.send(type="add_scene"),
    "duplicate scene": lambda c: c.send(type="duplicate_scene", id=current(c), with_history=False),
    "duplicate with history": lambda c: c.send(
        type="duplicate_scene", id=current(c), with_history=True
    ),
    "rename scene": lambda c: c.send(type="rename_scene", id=by_name(c, "other"), name="b"),
    "reorder scene": lambda c: c.send(type="move_scene", id=by_name(c, "other"), index=0),
    "delete scene": lambda c: c.send(type="delete_scene", id=by_name(c, "other")),
}


def prepare(client):
    client.ok("Rect(x=100, y=100, w=100, h=100); Rect(x=400, y=100, w=100, h=100)")
    client.ok("project.add_scene('other')")


def echo_lines(client):
    return [
        m["text"]
        for m in client.messages
        if m["type"] == "console_line" and m["kind"] == "echo"
    ]


@pytest.mark.parametrize("case", CASES)
def test_echo_equals_the_gui_edit(tmp_path, case):
    project = tmp_path / "a"
    editor = start_editor(project, tmp_path / "data")
    client = ConsoleClient(editor)
    prepare(client)
    wait_saved()
    copy = tmp_path / "b"
    shutil.copytree(project, copy)

    client.messages.clear()
    CASES[case](client)
    while not echo_lines(client):
        client._next(5)
    echoes = echo_lines(client)
    assert len(echoes) == 1, echoes
    wait_saved()
    expected = project_data(project)
    client.close()
    stop_editor(editor)

    other = start_editor(copy, tmp_path / "data")
    replay = ConsoleClient(other)
    replay.ok(echoes[0])
    wait_saved()
    actual = project_data(copy)
    replay.close()
    stop_editor(other)
    assert actual == expected, echoes[0]


# What is made, what is selected and where the drag starts. `mark` is at (500, 500), 50 by 50.
BOUND_MOVES = {
    # A character Python and Rust escape differently, inside a string of the rewritten binding.
    "text in the binding": (
        """r = Rect(x=100, y=100, w=100, h=100)
r.x = expr('if("\\u00a0" == "", 0, 100) + 0')""",
        ["rect2"],
        (150, 150),
    ),
    "an offset and a free axis": (
        "r = Rect(x=100, y=100, w=100, h=100); r.x = expr('mark.x - 400')",
        ["rect2"],
        (150, 150),
    ),
    "a driven axis and a free one": (
        "r = Rect(x=100, y=100, w=100, h=100); r.x = expr('mark.x / 5')",
        ["rect2"],
        (150, 150),
    ),
    "a bound and a free element": (
        "r = Rect(x=100, y=100, w=100, h=100); r.x = expr('mark.x - 400')\n"
        "Rect(x=700, y=100, w=100, h=100)",
        ["rect2", "rect3"],
        (150, 150),
    ),
    "in a turned group": (
        "r = Rect(w=100, h=100); g = Group(r, x=400, y=300, w=400, h=400)\n"
        "r.place(400, 300); g.rotation = 90; r.x = expr('mark.x - 500')",
        ["rect2"],
        (750, 50),
    ),
    "an arrow with an attached end": (
        "p = Arrow((100, 100), (300, 100)); p.end = mark.ref.left_center",
        ["path1"],
        (300, 312),
    ),
    "an arrow with a bound start": (
        "p = Arrow((100, 100), (300, 100)); p.start = expr('mark.top_left + (-400, -400)')",
        ["path1"],
        (200, 100),
    ),
    "an arrow with both ends bound, and a rectangle": (
        "p = Arrow((100, 100), (300, 100)); p.start = expr('mark.top_left + (-400, -400)')\n"
        "p.end = expr('mark.top_left + (-200, -400)')\n"
        "Rect(x=700, y=100, w=100, h=100)",
        ["path1", "rect2"],
        (200, 100),
    ),
    "an element and one bound to it": (
        "r = Rect(x=100, y=100, w=100, h=100)\nRect(x=0, y=300, w=100, h=100).x = expr('ids.rect2.x + 200')",
        ["rect2", "rect3"],
        (150, 150),
    ),
    "an animated arrow": (
        "p = Arrow((100, 100), (300, 100)); p.key('x', 'end_x', at=0); cue()\n"
        "p.key('x', 'end_x', at=0.5); playhead.go(2, 0.5)",
        ["path1"],
        (200, 100),
    ),
}


@pytest.mark.parametrize("case", BOUND_MOVES)
def test_the_echo_of_a_move_with_bindings_replays_to_the_same_document(console, case):
    setup, selected, (x, y) = BOUND_MOVES[case]
    console.ok("mark = Rect(x=500, y=500, w=50, h=50); mark.name = 'mark'")
    console.ok(setup)
    document = f"[scene._ctx.doc.element_json(scene.id, i) for i in {['rect1', *selected]}]"
    before = console.value(document)
    console.send(type="select", ids=selected)
    console.messages.clear()
    gui_drag(console, (x, y), (x + 100, y + 80))
    while not echo_lines(console):
        console._next(5)
    [echo] = echo_lines(console)
    ids = ", ".join(f'"{i}"' for i in selected)
    target = selected[0] if len(selected) == 1 else f"scene.pick({ids})"
    assert echo == f"{target}.move(100, 80)"
    by_canvas = console.value(document)
    assert by_canvas != before, "the drag changed nothing"
    console.ok("undo()")
    assert console.value(document) == before
    console.ok(echo)
    assert console.value(document) == by_canvas, echo


def test_a_ctrl_drag_of_a_bound_element_moves_the_copy_as_it_showed(console):
    console.ok("mark = Rect(x=500, y=500, w=50, h=50); mark.name = 'mark'")
    console.ok("r = Rect(x=100, y=100, w=100, h=100); r.x = expr('mark.x - 400')")
    console.send(type="viewport", width=1920, height=1080, dpr=1)
    console.send(type="select", ids=["rect2"])
    console.messages.clear()
    console.send(type="pointer_down", x=150, y=150, tool="select", extend=False)
    console.send(type="pointer_move", x=250, y=230, snap=True)
    # The preview leaves the original where it is: only the copy is shown moved.
    shown = console.wait_for("geometry")
    while not shown["overlay"] or not shown["overlay"]["moving"]:
        shown = console.wait_for("geometry")
    [original] = [b for b in shown["bounds"] if b["id"] == "rect2"]
    assert (original["x"], original["y"]) == (100, 100)
    console.send(type="pointer_up", x=250, y=230, snap=True)
    while not echo_lines(console):
        console._next(5)
    assert echo_lines(console) == ["rect2.duplicate().move(100, 80)"]
    # The copy is made by a console command, which has to finish first.
    while console.wait_for("console_state")["state"] != "idle":
        pass
    assert console.value("[(e.x, e.y) for e in scene.elements][1:]") == "[(100, 100), (200, 180)]"


def test_examples_of_echo_text(console):
    console.ok("Rect(x=100, y=100, w=100, h=100); Rect(x=400, y=100, w=100, h=100)")
    console.messages.clear()
    gui_drag(console, (150, 150), (192, 140))
    while not echo_lines(console):
        console._next(5)
    assert echo_lines(console) == ["rect1.move(42, -10)"]

    console.messages.clear()
    console.send(type="select", ids=["rect1", "rect2"])
    console.send(type="delete_selection")
    while not echo_lines(console):
        console._next(5)
    assert echo_lines(console) == ['scene.pick("rect1", "rect2").delete()']


def test_undo_and_redo_echoes_match_in_the_same_session(tmp_path):
    project = tmp_path / "a"
    editor = start_editor(project, tmp_path / "data")
    client = ConsoleClient(editor)
    client.ok("Rect(x=100, y=100, w=100, h=100)")
    gui_drag(client, (150, 150), (400, 300))
    while not client.messages or not echo_lines(client):
        client._next(5)
    wait_saved()
    edited = project_data(project)

    client.messages.clear()
    client.send(type="undo")
    while not echo_lines(client):
        client._next(5)
    assert echo_lines(client) == ["undo()"]
    wait_saved()
    undone = project_data(project)
    assert undone != edited

    client.messages.clear()
    client.send(type="redo")
    while not echo_lines(client):
        client._next(5)
    assert echo_lines(client) == ["redo()"]
    wait_saved()
    assert project_data(project) == edited

    client.ok("undo()")
    wait_saved()
    assert project_data(project) == undone
    client.ok("redo()")
    wait_saved()
    assert project_data(project) == edited
    client.close()
    stop_editor(editor)


def test_selection_scene_switch_and_reload_are_not_echoed(tmp_path):
    project = tmp_path / "a"
    editor = start_editor(project, tmp_path / "data")
    client = ConsoleClient(editor)
    client.ok("Rect(x=100, y=100, w=100, h=100); project.add_scene('two')")
    wait_saved()
    client.messages.clear()
    client.send(type="select", ids=["rect1"])
    client.wait_for("selection")
    client.send(type="open_scene", id=by_name(client, "two"))
    client.wait_for("state")

    path = project / "scenes/scene-1.json"
    data = json.loads(path.read_text())
    data["elements"] = []
    path.write_text(json.dumps(data, indent=2) + "\n")
    client.wait_for("state", 3)
    assert echo_lines(client) == []
    client.close()
    stop_editor(editor)


def _related_project(client):
    client.ok("box = Rect(x=100, y=100, w=200, h=100)")
    client.ok("label = Rect(x=500, y=500, w=50, h=50)")
    client.ok("label.left = box.right + (10, 0)")


def _echoes(client):
    return [m["text"] for m in client.messages if m["type"] == "console_line" and m["kind"] == "echo"]


def _drag_related(client):
    client.send(type="select", ids=["rect2"])
    client.wait_for("selection")
    client.messages.clear()
    client.send(type="pointer_down", x=320, y=150, tool="select", extend=False)
    client.send(type="pointer_move", x=420, y=250)
    client.send(type="pointer_up", x=420, y=250)
    client.wait_for("console_line")


def test_a_drag_inside_a_scaled_group_echoes_a_distance_that_reproduces_it(console):
    console.ok("a = Rect(x=100, y=100, w=100, h=100)")
    console.ok("b = Rect(x=300, y=300, w=100, h=100)")
    console.ok("g = Group(a, b)")
    console.ok("g.scale = 2")
    console.send(type="select", ids=["rect1"])
    console.wait_for("selection")
    console.messages.clear()
    # The child now spans -50 to 150 on the slide.
    console.send(type="pointer_down", x=50, y=50, tool="select", extend=False)
    console.send(type="pointer_move", x=90, y=50)
    console.send(type="pointer_up", x=90, y=50)
    console.wait_for("console_line")
    assert _echoes(console) == ["rect1.move(40, 0)"]
    # The group turns about a point of its own box, so it follows its content; the echo must
    # still reproduce whatever the drag did.
    dragged = console.value("a.x")
    console.ok("undo()")
    assert console.value("a.x") == "-50"
    console.ok("rect1.move(40, 0)")
    assert console.value("a.x") == dragged


def test_echoed_seconds_are_trimmed(console):
    """Feature 024 (FR-004): a whole second is echoed as 1, as the console writes it."""
    console.ok("r = Rect(x=100, y=100, w=100, h=100)\nr.key(x=100, at=0)\nr.key(x=200, at=2)")
    segment = console.state["segments"][0]["id"]
    console.messages.clear()
    console.send(type="key_add_here", element="rect1", property="opacity", segment=segment, ms=1000)
    while not echo_lines(console):
        console._next(5)
    assert echo_lines(console) == ['rect1.key("opacity", at=1)']
