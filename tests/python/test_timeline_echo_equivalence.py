"""SC-002: a keyframe edit made in the timeline gives the same document as its echoed console
command. Each edit is made from the GUI, undone, then made again by running its echo."""

import pytest

SETUP = (
    "r = Rect(x=100, y=100, w=100, h=100)\n"
    "s = Rect(x=400, y=100, w=100, h=100)\n"
    'r.key(x=0, at=0, ease="linear"); r.key(x=100, at=0.5, ease="linear"); r.key(x=300, at=1, ease="linear")\n'
    "r.key(opacity=1, at=0); r.key(opacity=0.5, at=1)\n"
    "s.key(opacity=1, at=0.3); s.key(opacity=0, at=0.8)"
)

FINGERPRINT = "[(e, p, e.keys(p)) for e in (r, s) for p in ('x', 'opacity')]"


def echo_after(console, message) -> str:
    console.messages.clear()
    for one in message if isinstance(message, list) else [message]:
        console.send(**one)
    # Every edit echoes; key edits also report the key selection afterwards.
    while not any(m["type"] == "console_line" and m["kind"] == "echo" for m in console.messages):
        console.wait_for("console_line")
    echoes = [
        m["text"]
        for m in console.messages
        if m["type"] == "console_line" and m["kind"] == "echo"
    ]
    assert echoes, f"no echo for {message}"
    return echoes[-1]


def pick(segment: str, element: str, prop: str, at: int) -> dict:
    return {"element": element, "property": prop, "segment": segment, "at": at}


CASES = {
    "ease one key": lambda seg: {
        "type": "key_ease",
        "ease": "ease-out",
        "picks": [pick(seg, "rect1", "x", 1000)],
    },
    "delete keys on two elements": lambda seg: {
        "type": "key_delete",
        "picks": [pick(seg, "rect1", "x", 500), pick(seg, "rect2", "opacity", 300)],
    },
    "add a key here": lambda seg: {
        "type": "key_add_here",
        "element": "rect1",
        "property": "x",
        "segment": seg,
        "ms": 250,
    },
    "clear a track": lambda seg: {
        "type": "track_clear",
        "element": "rect1",
        "property": "opacity",
    },
    "wait in the middle": lambda seg: {"type": "insert_time", "ms": 400},
    "remove time": lambda seg: {"type": "remove_time", "ms": 300},
    "set the duration": lambda seg: {"type": "set_segment_duration", "index": 0, "ms": 1500},
    "hold the previous value": lambda seg: {
        "type": "key_hold_here",
        "element": "rect1",
        "property": "x",
        "segment": seg,
        "ms": 750,
    },
    "drag two keys": lambda seg: [
        {
            "type": "key_gesture_begin",
            "kind": "shift",
            "about_ms": None,
            "picks": [
                pick(seg, "rect1", "x", 1000),
                pick(seg, "rect1", "opacity", 1000),
            ],
        },
        {"type": "key_gesture_update", "by_ms": -200, "factor": None},
        {"type": "key_gesture_end"},
    ],
    "drag a band over two elements": lambda seg: [
        {
            "type": "key_gesture_begin",
            "kind": "shift",
            "about_ms": None,
            "picks": [pick(seg, "rect1", "x", t) for t in (0, 500, 1000)]
            + [pick(seg, "rect1", "opacity", t) for t in (0, 1000)]
            + [pick(seg, "rect2", "opacity", t) for t in (300, 800)],
        },
        {"type": "key_gesture_update", "by_ms": 400, "factor": None},
        {"type": "key_gesture_end"},
    ],
    "stretch a selection": lambda seg: [
        {
            "type": "key_gesture_begin",
            "kind": "stretch",
            "about_ms": 0,
            "picks": [pick(seg, "rect1", "x", t) for t in (0, 500, 1000)],
        },
        {"type": "key_gesture_update", "by_ms": None, "factor": 1.5},
        {"type": "key_gesture_end"},
    ],
}


@pytest.mark.parametrize("case", sorted(CASES))
def test_a_timeline_edit_equals_its_echo(console, case):
    console.ok(SETUP)
    segment = console.state["segments"][0]["id"]
    before = console.value(FINGERPRINT)
    text = echo_after(console, CASES[case](segment))
    after_gui = console.value(FINGERPRINT)
    assert after_gui != before
    console.ok("undo()")
    assert console.value(FINGERPRINT) == before
    console.ok(text)
    assert console.value(FINGERPRINT) == after_gui, text
