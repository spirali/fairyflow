"""Zoom groups, the slide camera and the zoom helpers in the console (feature 036)."""

import pytest

MAKE = 'r = Rect(x=100, y=50, w=20, h=10)\nz = Group(r, w=400, h=200, x=0, y=0)'


def number(console, text: str) -> float:
    return float(console.value(text))


def point(console, text: str) -> tuple[float, float]:
    return tuple(float(v) for v in eval(console.value(f"tuple({text})")))


def test_zoom_focus_and_clip_are_set_and_read(console):
    console.ok(MAKE)
    assert number(console, "z.zoom") == 1
    assert point(console, "z.focus") == (200, 100)
    console.ok("z.zoom = 2")
    console.ok("z.focus = (110, 55)")
    assert number(console, "z.zoom") == 2
    assert point(console, "z.focus") == (110, 55)
    # The child's centre is drawn at the box centre, twice as large.
    assert point(console, "(r.x, r.y)") == pytest.approx((180, 90))
    assert console.value("z.zoom_clip") == "True"
    console.ok("z.zoom_clip = False")
    assert console.value("z.zoom_clip") == "False"
    console.ok("z.focus = None")
    assert point(console, "z.focus") == (200, 100)


def test_each_change_is_one_undo_step(console):
    console.ok(MAKE)
    for statement, reading, before in (
        ("z.zoom = 3", "z.zoom", "1"),
        ("z.focus = (10, 20)", "tuple(z.focus)", "(200, 100)"),
        ("z.zoom_clip = False", "z.zoom_clip", "True"),
    ):
        console.ok(statement)
        console.ok("undo()")
        assert console.value(reading) == before, statement


def test_keyed_zoom_and_focus_move_together(console):
    console.ok(MAKE)
    console.ok("z.key(zoom=1, focus=(200, 100), at=0)\nz.key(zoom=4, focus=(110, 55), at=1)")
    assert [k[2] for k in eval(console.value("z.keys('zoom')"))] == [1, 4]
    console.ok("playhead.time = 0.5")
    # Geometric: halfway from 1 to 4 is 2.
    assert number(console, "z.zoom") == pytest.approx(2, abs=0.01)
    console.ok("undo()")
    assert console.value("z.keys('zoom')") == "[]"
    assert console.value("z.keys('focus')") == "[]"


def test_a_focus_can_be_bound_to_a_child(console):
    console.ok(MAKE)
    console.ok("z.zoom = 2\nz.focus = r.ref.center")
    assert point(console, "z.focus") == pytest.approx((110, 55))
    assert console.value("z.definition('focus')") == 'Expr("ids.rect1.center")'


@pytest.mark.parametrize(
    ("statement", "message"),
    [
        ("z.zoom = 0", "must be greater than 0"),
        ("z.zoom = -1", "must be greater than 0"),
        ("z.zoom = 'big'", "a number"),
        ("z.focus = 5", "a point"),
        ("z.zoom_clip = 1", "True or False"),
        ("r.zoom = 2", "has no zoom"),
        ("z.key(zoom=0)", "greater than 0"),
    ],
)
def test_refusals_leave_the_document_unchanged(console, statement, message):
    console.ok(MAKE)
    errors = console.errors(statement)
    assert errors and message in errors[0], errors
    assert console.value("z.zoom") == "1"


CODE = (
    'c = Code("fn a() {}\\nfn «ret:main»() {}\\nfn b() {}", language="rust", x=20, y=20)\n'
    "z = Group(c, w=800, h=400, x=0, y=0)"
)


def keys_of(console, member: str) -> list:
    return eval(console.value(f"[(k[1], k[2]) for k in z.keys('{member}')]"))


@pytest.mark.parametrize("target", ["c", "c.line(2)", 'c.tag("ret")', 'c.ref.tag("ret")', "c.ref.line(2)"])
def test_zoom_to_keys_zoom_and_focus_at_both_moments(console, target):
    console.ok(CODE)
    console.ok(f"z.zoom_to({target}, duration=0.6, at=1)")
    zooms = keys_of(console, "zoom")
    assert [at for at, _ in zooms] == [pytest.approx(1), pytest.approx(1.6)]
    assert zooms[0][1] == 1 and zooms[1][1] > 1
    assert [at for at, _ in keys_of(console, "focus")] == [pytest.approx(1), pytest.approx(1.6)]
    # At the end the target's centre is at the centre of the box.
    console.ok("playhead.time = 1.6")
    box = "c" if target == "c" else target.replace(".ref", "")
    centre = point(console, f"({box}.center.x, {box}.center.y)")
    assert centre == pytest.approx((400, 200), abs=0.5)


def test_zoom_to_is_one_undo_step_and_zoom_out_returns(console):
    console.ok(CODE)
    console.ok("z.zoom_to(c.line(2), pad=20, fit='width', at=1)")
    console.ok("undo()")
    assert console.value("z.keys('zoom')") == "[]"
    console.ok("z.zoom_to(c.line(2), duration=0, at=1)")
    assert len(keys_of(console, "zoom")) == 1
    console.ok("z.zoom_out(at=2)")
    console.ok("playhead.time = 2.6")
    assert number(console, "z.zoom") == pytest.approx(1)
    assert point(console, "z.focus") == pytest.approx((400, 200))


@pytest.mark.parametrize(
    ("statement", "message"),
    [
        ("z.zoom_to(r2)", "zoom_to: rect1 is not inside group1"),
        ("z.zoom_to(c, fit='cover')", 'zoom_to: fit must be "contain", "width" or "height"'),
        ("z.zoom_to(c, duration=-1)", "zoom_to: duration must be 0 or more"),
        ("z.zoom_to(5)", "target"),
        ("c.zoom_to(c)", "zoom_to"),
    ],
)
def test_zoom_to_refusals(console, statement, message):
    console.ok(CODE)
    console.ok("r2 = Rect(x=900, y=600, w=10, h=10)")
    errors = console.errors(statement)
    assert errors and message in errors[0], errors
    assert console.value("z.keys('zoom')") == "[]"


def test_the_slide_camera_is_set_keyed_bound_and_undone(console):
    console.ok("r = Rect(x=100, y=100, w=50, h=50)")
    assert number(console, "scene.zoom") == 1
    console.ok("scene.zoom = 2\nscene.focus = (700, 400)")
    assert number(console, "scene.zoom") == 2
    assert point(console, "scene.focus") == (700, 400)
    console.ok("undo()")
    assert number(console, "scene.zoom") == 1
    console.ok("scene.key(zoom=1, at=0)\nscene.key(zoom=3, at=1)")
    assert [k[2] for k in eval(console.value("scene.keys('zoom')"))] == [1, 3]
    console.ok("scene.bind('focus', r.ref.center)")
    assert point(console, "scene.focus") == pytest.approx((125, 125))
    console.ok("scene.zoom_out(at=2)")
    assert len(eval(console.value("scene.keys('zoom')"))) == 4
    assert console.errors("scene.zoom = 0")
    assert console.errors("scene.keys('x')")
