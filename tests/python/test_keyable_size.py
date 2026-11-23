"""Keyable sizes (feature 024, FR-010a): every kind with a size keys its width and height."""

import pytest
from test_content_images import place
from test_programmable_components import STACK

MAKE = {
    "rect": "e = Rect(x=100, y=100, w=100, h=50)",
    "ellipse": "e = Ellipse(x=100, y=100, w=100, h=50)",
    "group": "e = Group(Rect(x=100, y=100, w=100, h=50), w=100, h=50)",
    "component": "e = Component(stack, x=100, y=100, w=100, h=200)",
}


def make(console, editor, kind):
    if kind == "component":
        console.ok(STACK)
    if kind == "image":
        console.ok(f'e = Image("{place(editor, "gradient.png")}", x=100, y=100, w=100)')
    else:
        console.ok(MAKE[kind])


@pytest.mark.parametrize("kind", ["rect", "ellipse", "image", "group", "component"])
def test_recording_a_size_at_two_times_keys_it(console, editor, kind):
    make(console, editor, kind)
    console.send(type="set_record", on=True)
    console.wait_for("state")
    console.ok("playhead.time = 0\ne.w = 100")
    console.ok("playhead.time = 0.4\ne.w = 200")
    keys = eval(console.value("[(k[1], k[2]) for k in e.keys('w')]"))
    assert keys[:2] == [(0.0, 100), (0.4, 200)]
    console.ok("playhead.time = 0.2")
    assert 140 < float(console.value("e.w")) < 160


def test_keying_an_automatic_image_size_fixes_it_in_the_same_step(console, editor):
    console.ok(f'e = Image("{place(editor, "gradient.png")}", x=0, y=0)')
    shown = float(console.value("e.h"))
    console.ok(f"e.key(h={shown}, at=0)")
    assert eval(console.value("[k[2] for k in e.keys('h')]")) == [pytest.approx(shown, abs=0.01)]
    assert float(console.value("e.h")) == pytest.approx(shown, abs=0.01)
    console.ok("undo()")
    assert console.value("e.keys('h')") == "[]"


@pytest.mark.parametrize("kind", ["Rect", "Ellipse"])
def test_a_rect_or_ellipse_size_cannot_be_automatic(console, kind):
    console.ok(f"e = {kind}(x=0, y=0, w=10, h=10)")
    assert console.errors("e.w = None")


@pytest.mark.parametrize("kind", ["rect", "ellipse", "group", "component"])
def test_setting_a_size_on_a_scaled_element_gives_that_size_on_the_slide(console, editor, kind):
    """The stored size is local, so every kind divides by the scale it is shown at (FR-010)."""
    make(console, editor, kind)
    console.ok("e.scale = 2")
    console.ok("e.w = 300")
    assert float(console.value("e.w")) == pytest.approx(300, abs=0.01)
