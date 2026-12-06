"""Properties edited through the panel work in every combination of record mode, animation and
playhead: the edit succeeds, the property reads back as set at the playhead, and one undo
restores what was there. Several bugs hid in the corners of this matrix (stroke and fill could
not be switched off with Rec on; a stroke added with Rec on drew nothing)."""

import pytest

KINDS = {
    "rect": "Rect(x=100, y=100, w=100, h=100)",
    "ellipse": "Ellipse(x=100, y=100, w=100, h=100)",
}
# (record, animated segment, playhead in seconds)
STATES = [
    pytest.param(False, False, 0, id="static-rec-off"),
    pytest.param(True, False, 0, id="static-rec-on"),
    pytest.param(False, True, 0, id="animated-rec-off-start"),
    pytest.param(False, True, 0.5, id="animated-rec-off-middle"),
    pytest.param(False, True, 1, id="animated-rec-off-end"),
    pytest.param(True, True, 0, id="animated-rec-on-start"),
    pytest.param(True, True, 0.5, id="animated-rec-on-middle"),
    pytest.param(True, True, 1, id="animated-rec-on-end"),
]


@pytest.fixture(params=sorted(KINDS))
def shape(request, console):
    console.ok(f"r = {KINDS[request.param]}")
    return console


def prepare(console, record, animated, playhead):
    if animated:
        # Another property makes the segment one second long.
        console.ok("r.key(opacity=1, at=0)\nr.key(opacity=0.9, at=1)")
    console.ok(f"playhead.time = {playhead}")
    console.send(type="set_record", on=record)
    console.wait_for("state")


def element_id(console):
    return console.value("str(r.id)").strip("'")


def panel(console, change):
    outcome = console.panel_edit([element_id(console)], change)
    assert outcome["type"] == "property_applied", outcome


def stroke_row(console):
    """The stroke row's value type in the panel: `stroke` when it is on, `off` when it is not."""
    view = console.view(element_id(console))
    rows = []

    def walk(node):
        if isinstance(node, dict):
            if node.get("member") == "stroke":
                rows.append(node["value"]["type"])
            for child in node.values():
                walk(child)
        elif isinstance(node, list):
            for child in node:
                walk(child)

    walk(view)
    return rows[0]


def read(console, expression):
    return console.value(expression)


def fingerprint(console):
    return read(console, "(r.x, r.y, r.w, r.h, r.rotation, r.opacity, r.fill, r.stroke)")


@pytest.mark.parametrize(("member", "typed"), [("x", 300), ("y", 220), ("rotation", 20), ("opacity", 0.5), ("w", 150)])
@pytest.mark.parametrize(("record", "animated", "playhead"), STATES)
def test_a_number_reads_back_as_typed_and_one_undo_restores_it(shape, member, typed, record, animated, playhead):
    prepare(shape, record, animated, playhead)
    before = fingerprint(shape)
    panel(shape, {"type": "set", "member": member, "value": typed})
    assert float(read(shape, f"r.{member}")) == pytest.approx(typed, abs=0.01)
    shape.ok("undo()")
    assert fingerprint(shape) == before


@pytest.mark.parametrize(("record", "animated", "playhead"), STATES)
def test_a_fill_colour_reads_back_and_the_fill_switches_off_and_on(shape, record, animated, playhead):
    prepare(shape, record, animated, playhead)
    panel(shape, {"type": "set", "member": "fill", "value": "#00ff00"})
    assert read(shape, "r.fill") == "'#00ff00ff'"
    panel(shape, {"type": "switch", "member": "fill", "on": False})
    assert read(shape, "r.fill") == "None"
    panel(shape, {"type": "switch", "member": "fill", "on": True})
    assert read(shape, "r.fill") != "None"


@pytest.mark.parametrize(("record", "animated", "playhead"), STATES)
def test_the_stroke_switches_on_and_off_and_is_a_real_stroke(shape, record, animated, playhead):
    prepare(shape, record, animated, playhead)
    for _ in range(2):
        panel(shape, {"type": "switch", "member": "stroke", "on": True})
        assert read(shape, "r.stroke") != "None"
        # The panel shows a stroke, so its label menu can offer the key actions.
        assert stroke_row(shape) == "stroke"
        panel(shape, {"type": "switch", "member": "stroke", "on": False})
        assert read(shape, "r.stroke") == "None"
        assert stroke_row(shape) == "off"


@pytest.mark.parametrize(("record", "animated", "playhead"), STATES)
def test_stroke_colour_and_width_read_back_as_typed(shape, record, animated, playhead):
    prepare(shape, record, animated, playhead)
    panel(shape, {"type": "switch", "member": "stroke", "on": True})
    panel(shape, {"type": "set", "member": "stroke_width", "value": 6})
    panel(shape, {"type": "set", "member": "stroke_color", "value": "#ff0000"})
    assert read(shape, "r.stroke") == "('#ff0000ff', 6)"
    panel(shape, {"type": "switch", "member": "stroke", "on": False})
    assert read(shape, "r.stroke") == "None"
