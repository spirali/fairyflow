"""Dashed strokes from the console (feature 027): constructors, element members, refusals,
stroke replacement and removal."""

import time

import pytest


def stored_stroke(console, name: str):
    """The element's saved stroke, as its scene file holds it."""
    return eval(console.value(f"{name}._data().get('stroke')"))


@pytest.mark.parametrize(
    "make",
    [
        "Rect(dash=[12, 6], stroke='#222222', stroke_width=2",
        "Ellipse(dash=[12, 6], stroke='#222222', stroke_width=2",
        "Line(dash=[12, 6]",
        "Path([(0, 0), (100, 50)], dash=[12, 6]",
        "Arrow((0, 0), (200, 0), dash=[12, 6]",
    ],
)
def test_constructors_take_dashes_and_line_ends(console, make):
    console.ok(f"e = {make}, dash_offset=3, line_cap='round')")
    assert console.value("(e.dash, e.dash_offset, e.line_cap)") == "([12, 6], 3, 'round')"


def test_a_pattern_is_stored_as_typed_and_solid_stores_nothing(console):
    console.ok("r = Rect(stroke='#222222', stroke_width=2)")
    assert console.value("(r.dash, r.dash_offset, r.line_cap)") == "([], 0, 'flat')"
    console.ok("r.dash = [10, 4, 2]")
    assert console.value("r.dash") == "[10, 4, 2]"
    # Too short to see, so drawn solid, but kept.
    console.ok("r.dash = (0.3, 0.3)")
    assert console.value("r.dash") == "[0.3, 0.3]"
    console.ok("r.dash = []\nr.line_cap = 'flat'\nr.dash_offset = 0")
    assert set(stored_stroke(console, "r")) == {"color", "width"}


def test_one_command_is_one_undo_step(console):
    console.ok("r = Rect(stroke='#222222', stroke_width=2)")
    console.ok("r.dash = [8, 4]; r.line_cap = 'round'")
    console.ok("undo()")
    assert console.value("(r.dash, r.line_cap)") == "([], 'flat')"


def test_replacing_a_stroke_keeps_its_dashes_and_removing_it_drops_them(console):
    console.ok("r = Rect(stroke='#222222', stroke_width=2, dash=[12, 6], line_cap='square')")
    console.ok("r.stroke = ('#000000', 3)")
    assert console.value("(r.dash, r.line_cap)") == "([12, 6], 'square')"
    console.ok("r.stroke = None")
    assert console.value("(r.dash, r.dash_offset, r.line_cap)") == "(None, None, None)"
    console.ok("r.stroke = ('#000000', 2)")
    assert console.value("(r.dash, r.line_cap)") == "([], 'flat')"


@pytest.mark.parametrize(
    "command, message",
    [
        ("r.dash = [4, -2]", "rect1.dash: lengths must be 0 or more, got -2"),
        ("r.dash = [4, 'x']", "rect1.dash: expected a list of numbers, got 'x'"),
        ("r.dash = 4", "rect1.dash: expected a list of numbers, got 4"),
        ("r.dash = [float('nan'), 1]", "rect1.dash: expected a list of numbers, got nan"),
        ("r.dash_offset = 'a'", "rect1.dash_offset: expected a number, got 'a'"),
        ("r.line_cap = 'butt'", "rect1.line_cap: expected 'flat', 'round' or 'square', got 'butt'"),
        ("r.dash = expr('1')", "rect1.dash takes no expression; key it instead"),
        ("r.line_cap = expr('1')", "rect1.line_cap takes no expression"),
        ("bare.dash = [4, 4]", "rect2.dash: rect2 has no stroke; set rect2.stroke first"),
        ("bare.dash_offset = 1", "rect2.dash_offset: rect2 has no stroke; set rect2.stroke first"),
        ("bare.line_cap = 'round'", "rect2.line_cap: rect2 has no stroke; set rect2.stroke first"),
        ("Rect(dash=[4, -2])", "Rect(): dash: lengths must be 0 or more, got -2"),
        ("Rect(dash=[4, 4])", "Rect(): dash needs a stroke; give stroke= too"),
        ("Ellipse(line_cap='round')", "Ellipse(): dash needs a stroke; give stroke= too"),
        ("Line(line_cap='butt')", "Line(): line_cap: expected 'flat', 'round' or 'square'"),
    ],
)
def test_a_wrong_value_changes_nothing(console, command, message):
    console.ok("r = Rect(stroke='#222222', stroke_width=2)\nbare = Rect()")
    console.ok("r.dash = [5, 5]")
    count = console.value("len(scene.all_elements)")
    errors = console.errors(command)
    assert errors and message in errors[-1], errors
    assert console.value("len(scene.all_elements)") == count
    assert console.value("r.dash") == "[5, 5]"
    # The refused command added no undo step: one undo reverts the command before it.
    console.ok("undo()")
    assert console.value("r.dash") == "[]"


def test_the_offset_takes_an_expression(console):
    console.ok("r = Rect(stroke='#222222', stroke_width=2, dash=[4, 4])")
    console.ok("r.dash_offset = expr('2 * 9')")
    assert console.value("r.dash_offset") == "18"
    console.ok("r.dash_offset = 1")
    assert console.value("r.definition('dash_offset')") == "Const(1)"


def test_the_offset_and_the_pattern_animate(console):
    console.ok("r = Rect(stroke='#222222', stroke_width=2, dash=[1, 1])")
    console.ok("r.key(dash_offset=0, at=0); r.key(dash_offset=36, at=2, ease='linear')")
    console.ok("r.key(dash=[12, 6], at=0); r.key(dash=(4, 4), at=1, ease='linear')")
    console.ok("playhead.time = 0.5")
    assert console.value("(r.dash, r.dash_offset)") == "([8, 5], 9)"
    assert console.value("[k[2] for k in r.keys('dash')]") == "[[12, 6], [4, 4]]"
    # Setting an animated member keys it at the playhead.
    console.ok("r.dash = [20, 2]")
    assert console.value("[k[1] for k in r.keys('dash')]") == "[0.0, 0.5, 1.0]"
    console.ok("r.key('dash', at=0.75, hold=True)")
    assert console.value("r.keys('dash')[2][2]") == "[20, 2]"


@pytest.mark.parametrize(
    "command, message",
    [
        ("r.key(dash=[4, -1], at=0)", "dash: lengths must be 0 or more, got -1"),
        ("r.key(dash=4, at=0)", "dash: expected a list of numbers, got 4"),
        ("r.key(dash_offset='a', at=0)", "dash_offset must be a number"),
        ("r.key(line_cap='round', at=0)", "line_cap cannot be animated"),
    ],
)
def test_a_wrong_key_is_refused(console, command, message):
    console.ok("r = Rect(stroke='#222222', stroke_width=2)")
    errors = console.errors(command)
    assert errors and message in errors[-1], errors
    assert console.value("(r.keys('dash'), r.keys('dash_offset'))") == "([], [])"


def test_dash_keys_stay_without_a_stroke_but_draw_nothing(console):
    console.ok("r = Rect(stroke='#222222', stroke_width=2)")
    console.ok("r.key(dash=[12, 6], at=0)\nr.stroke = None")
    assert console.value("(r.stroke, r.dash)") == "(None, None)"
    assert console.value("len(r.keys('dash'))") == "1"
    console.ok("r.stroke = ('#000000', 2)")
    assert console.value("r.dash") == "[12, 6]"


def set_dashes(console, editor, lines: str) -> None:
    """Writes `lines` in `[styles.shape]`, `line` and `arrow`, and waits for the editor to load
    them."""
    manifest = editor.project / "project.toml"
    text = manifest.read_text()
    kept = [l for l in text.splitlines(True) if not l.startswith(("dash", "line_cap"))]
    text = "".join(kept)
    for name in ("shape", "line", "arrow"):
        text = text.replace(f"[styles.{name}]\n", f"[styles.{name}]\n{lines}")
    manifest.write_text(text)
    deadline = time.monotonic() + 10
    wanted = "round" if "line_cap" in lines else "flat"
    while True:
        # One command, so the reload cannot land in the middle of it. Not `undo()`: after a
        # reload it would take back the reload.
        console.ok("probe = Line(stroke='#000000')\nseen = probe.line_cap\nprobe.delete()")
        if console.value("seen") == repr(wanted):
            return
        assert time.monotonic() < deadline, "project.toml was not reloaded"


def test_elements_follow_the_dashes_of_their_styles(console, editor):
    set_dashes(console, editor, 'dash = [8, 4]\nline_cap = "round"\n')
    console.ok(
        "e = Ellipse(stroke='#222222', stroke_width=2)\n"
        "solid = Ellipse(stroke='#222222', stroke_width=2, dash=[])\n"
        "l = Line()\na = Arrow((0, 0), (100, 0))\n"
        "r = Rect()\nr.stroke = ('#000000', 2)"
    )
    shown = "[(x.dash, x.line_cap) for x in (e, solid, l, a, r)]"
    dressed = "([8, 4], 'round')"
    assert console.value(shown) == (
        f"[{dressed}, ([], 'round'), {dressed}, {dressed}, {dressed}]"
    )
    # A later change of the styles reaches every element that does not set its own.
    set_dashes(console, editor, "")
    plain = "([], 'flat')"
    assert console.value(shown) == f"[{plain}, {plain}, {plain}, {plain}, {plain}]"
