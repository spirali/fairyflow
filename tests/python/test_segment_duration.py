"""Setting `scene.segments[i].duration` retimes the segment (feature 034)."""

import pytest


@pytest.fixture
def box(console):
    console.ok("r = Rect(x=100, y=100, w=100, h=100)")
    console.ok("r.key(x=0, at=0)\nr.key(x=50, at=0.25)\nr.key(x=100, at=0.5)")
    return console


def times(console):
    return console.value("[k[1] for k in r.keys('x')]")


def test_the_setter_retimes_the_keys_in_one_undo_step(box):
    box.ok("scene.segments[0].duration = 1.5")
    assert times(box) == "[0.0, 0.767, 1.5]"
    assert box.value("scene.segments[0].duration") == "1.5"
    box.ok("undo()")
    assert times(box) == "[0.0, 0.25, 0.5]"


def test_a_segment_can_be_named_by_its_cue(box):
    box.ok("playhead.time = 0.5\ncue('reveal')")
    box.ok("scene.segments['reveal'].duration = 1")
    assert times(box) == "[0.0, 0.5, 1.0]"


@pytest.mark.parametrize(
    ("value", "error", "text"),
    [
        ("0", "ValueError", "at least one frame"),
        ("-1", "ValueError", "0 or more"),
        ("'1.5'", "TypeError", "a number"),
    ],
)
def test_bad_durations_are_refused(box, value, error, text):
    result = " ".join(box.errors(f"scene.segments[0].duration = {value}"))
    assert error in result and text in result
    assert times(box) == "[0.0, 0.25, 0.5]"


def test_the_current_duration_changes_nothing(box):
    box.ok("scene.segments[0].duration = 0.5")
    assert times(box) == "[0.0, 0.25, 0.5]"


def test_a_playhead_at_the_end_stays_at_the_end(box):
    box.ok("playhead.time = 0.5")
    box.ok("scene.segments[0].duration = 2")
    assert float(box.value("playhead.time")) == 2.0
