"""SC-003: an edit made in the properties panel gives the same document as the same edit made on
the canvas or in the console, for record on and off, on a key, between keys and static.

Each way is applied to the same starting document and undone again before the next, so the three
results start from identical states (constitution II: undo restores the document exactly).
"""

import contextlib
import json
import time

import pytest

SETUP = {
    "static": "r = Rect(x=100, y=100, w=200, h=100); cue()",
    "keyed": (
        "r = Rect(x=100, y=100, w=200, h=100); cue()\n"
        "r.key(x=100, y=100, opacity=1, fill='#968ae0', at=0, segment=2)\n"
        "r.key(x=500, y=300, opacity=0.2, fill='#ff0000', at=1, segment=2)"
    ),
}

# (setup, playhead time in segment 2, record on)
STATES = {
    "static, record off": ("static", 0.5, False),
    "on a key, record off": ("keyed", 1.0, False),
    "between keys, record off": ("keyed", 0.5, False),
    "static, record on": ("static", 0.5, True),
    "between keys, record on": ("keyed", 0.5, True),
    "at a cue, record on": ("static", 0.0, True),
}

# (member, typed value, console assignment)
EDITS = {
    "x": (250, "rect1.x = 250"),
    "y": (420.5, "rect1.y = 420.5"),
    "w": (320, "rect1.w = 320"),
    "opacity": (0.5, "rect1.opacity = 0.5"),
    "fill": ("#00ff00", 'rect1.fill = "#00ff00"'),
}


def document(console) -> str:
    return console.value("scene._ctx.doc.element_json(scene.id, 'rect1')")


def settle(console):
    with contextlib.suppress(TimeoutError):
        while True:
            console._next(0.2)


def prepare(console, setup, at, record):
    console.ok(SETUP[setup])
    console.ok(f"playhead.go(2, {at})")
    console.send(type="set_record", on=record)
    console.send(type="select", ids=["rect1"])
    settle(console)


def drag_by(console, dx, dy):
    """Drags rect1 on the canvas by a distance, as a pointer gesture."""
    box = json.loads(console.value("json.dumps([rect1.left.x, rect1.top.y, rect1.right.x, rect1.bottom.y])").strip("'"))
    start = ((box[0] + box[2]) / 2, (box[1] + box[3]) / 2)
    console.send(type="pointer_down", x=start[0], y=start[1], tool="select", extend=False, keep_relation=False)
    console.send(type="pointer_move", x=start[0] + dx / 2, y=start[1] + dy / 2)
    console.send(type="pointer_move", x=start[0] + dx, y=start[1] + dy)
    console.send(type="pointer_up", x=start[0] + dx, y=start[1] + dy)
    time.sleep(0.3)
    settle(console)


@pytest.mark.parametrize("state", list(STATES))
@pytest.mark.parametrize("member", list(EDITS))
def test_panel_canvas_and_console_give_the_same_document(console, state, member):
    setup, at, record = STATES[state]
    value, assignment = EDITS[member]
    console.ok("import json")
    prepare(console, setup, at, record)

    outcome = console.panel_edit(["rect1"], {"type": "set", "member": member, "value": value})
    assert outcome["type"] == "property_applied", outcome
    by_panel = document(console)
    console.ok("undo()")

    console.ok(assignment)
    by_console = document(console)
    console.ok("undo()")
    assert by_panel == by_console, f"{member}, {state}: panel and console differ"

    if member in ("x", "y"):
        current = float(console.value(f"rect1.{member}"))
        delta = value - current
        drag_by(console, delta if member == "x" else 0, delta if member == "y" else 0)
        by_canvas = document(console)
        console.ok("undo()")
        assert by_panel == by_canvas, f"{member}, {state}: panel and canvas differ"


def test_showing_the_panel_changes_no_file(console, editor):
    """FR-028: selecting elements of every kind, which sends the panel's views, writes nothing.

    The "no visual change" half is covered by the golden-image tests: the panel does not take
    part in rendering.
    """
    from conftest import files_of

    console.ok(
        "Rect(x=10, y=10); Ellipse(x=300, y=10); Line(0, 300, 200, 300); Text('Hi', x=10, y=500)\n"
        "Code('x = 1', 'python', x=10, y=700); Path([(0, 0), (100, 0)], x=600, y=600)\n"
        "Arrow((900, 100), (1100, 300)); Column(Rect(w=50, h=50), x=0, y=900)"
    )
    time.sleep(1.5)
    before = files_of(editor.project)
    for element in ["rect1", "ellipse1", "line1", "text1", "code1", "path1", "arrow1", "column1", "rect2"]:
        console.view(element)
    console.view("rect1", "ellipse1")
    time.sleep(1.5)
    assert files_of(editor.project) == before
