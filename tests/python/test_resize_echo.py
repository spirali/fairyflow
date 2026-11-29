"""A resize made on the canvas echoes a console command that, run on the document as it was,
gives the same document (constitution II, feature 022 FR-032)."""

import contextlib
import time

import pytest


def wait_until(console, found, what, timeout=10):
    """Reads messages until `found()` is true: no fixed sleeps."""
    deadline = time.monotonic() + timeout
    while not found():
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise TimeoutError(what)
        with contextlib.suppress(TimeoutError):
            console._next(min(remaining, 0.5))


NAMES = ["tl", "t", "tr", "r", "br", "b", "bl", "l"]


def resize_handles(console):
    for message in reversed(console.messages):
        if message["type"] == "geometry" and (message.get("overlay") or {}).get("resize"):
            return message["overlay"]["resize"]["handles"]
    return None


def handles(console, element):
    """The eight handle points of the selected element, as the server sent them."""
    console.send(type="select", ids=[])
    console.messages.clear()
    console.send(type="select", ids=[element])
    wait_until(console, lambda: resize_handles(console), "the server sent no resize handles")
    return resize_handles(console)


def echoes(console):
    return [m["text"] for m in console.messages if m["type"] == "console_line" and m["kind"] == "echo"]


def pull(console, element, handle, dx, dy):
    """Drags a handle by a distance and returns the echo it wrote."""
    x, y = handles(console, element)[NAMES.index(handle)]
    console.messages.clear()
    console.send(type="pointer_down", x=x, y=y, tool="select", extend=False)
    console.send(type="pointer_move", x=x + dx / 2, y=y + dy / 2)
    console.send(type="pointer_move", x=x + dx, y=y + dy)
    console.send(type="pointer_up", x=x + dx, y=y + dy)
    wait_until(console, lambda: echoes(console), "the drag wrote no echo")
    assert len(echoes(console)) == 1, echoes(console)
    return echoes(console)[0]


def document(console, element):
    return console.value(f"scene._ctx.doc.element_json(scene.id, '{element}')")


CASES = {
    "right edge": ("r = Rect(x=100, y=100, w=100, h=100)", "rect1", "r", 50, 0),
    "top left": ("r = Rect(x=100, y=100, w=100, h=100)", "rect1", "tl", -20, -30),
    "rotated": ("r = Rect(x=400, y=300, w=100, h=100); r.rotation = 30", "rect1", "tl", -40, -25),
    "fill plus 20": ('r = Rect(x=100, y=100, w=100, h=50); r.w = "fill"', "rect1", "r", 20, 0),
    # A character Python and Rust escape differently, inside a string of the rewritten binding.
    "bound width with a no-break space": (
        "r = Rect(x=100, y=100, w=100, h=50)\nr.w = expr('if(\"\\u00a0\" == \"\", 0, 100) + 0')",
        "rect1",
        "r",
        50,
        0,
    ),
    # The top left corner stays put by moving the element: one axis bound, the other free.
    "bound x, from the top left": (
        "r = Rect(x=100, y=100, w=100, h=100)\nRect(x=500, y=500, w=50, h=50).name = 'mark'\n"
        "r.x = expr('mark.x - 400')",
        "rect1",
        "tl",
        -20,
        -30,
    ),
    "keyed group": (
        "g = Group(Rect(w=100, h=50), x=100, y=100, w=100, h=50); cue()\n"
        "g.key(w=100, at=0, segment=2)\ng.key(w=200, at=1, segment=2)\nplayhead.go(2, 0.5)",
        "group1",
        "r",
        50,
        0,
    ),
}


@pytest.mark.parametrize("case", list(CASES))
def test_the_echo_of_a_resize_replays_to_the_same_document(console, case):
    setup, element, handle, dx, dy = CASES[case]
    # The editor renders, and sends handles with each frame, once it has a viewport.
    console.send(type="viewport", width=960, height=540, dpr=1)
    console.wait_for("geometry")
    console.ok(setup)
    before = document(console, element)
    echo = pull(console, element, handle, dx, dy)
    by_canvas = document(console, element)
    assert by_canvas != before, "the drag changed nothing"
    console.ok("undo()")
    assert document(console, element) == before
    console.ok(echo)
    assert document(console, element) == by_canvas, f"{case}: {echo}"
