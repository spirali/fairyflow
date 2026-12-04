"""Wipes, reveal and hide from the console (feature 032)."""

import pytest
from conftest import ConsoleClient

errors = ConsoleClient.error_texts

DIRECTIONS = ("right", "left", "down", "up", "center-x", "center-y", "center")


@pytest.fixture
def box(console):
    console.ok("r = Rect(x=100, y=100, w=200, h=100)\ncue()\ncue()")
    return console


@pytest.mark.parametrize("direction", DIRECTIONS)
def test_every_direction_reads_back_in_and_out(box, direction):
    box.ok(f'r.wipe_in = ("{direction}", 0.5)\nr.wipe_out = ("{direction}", 0.4)')
    assert box.value("r.wipe_in") == f"('{direction}', 0.5)"
    assert box.value("r.wipe_out") == f"('{direction}', 0.4)"
    box.ok("r.wipe_in = None")
    assert box.value("r.wipe_in") == "None"
    assert box.value("r.wipe_out") == f"('{direction}', 0.4)"


def test_a_bare_direction_is_three_tenths_of_a_second(box):
    box.ok('r.wipe_in = "up"')
    assert box.value("r.wipe_in") == "('up', 0.3)"


def test_a_wipe_in_to_the_right_keys_the_right_side(box):
    box.ok('r.wipe_in = ("right", 0.5)')
    assert box.value("[(k[1], k[2]) for k in r.keys('clip_right')]") == "[(0.0, 1), (0.5, 0)]"


def test_a_hand_edited_clip_reads_custom_and_refuses_a_wipe(box):
    box.ok('r.wipe_in = ("right", 0.5)')
    box.ok("r.key(clip_top=0.2, at=0.2, segment=1)")
    assert box.value("r.wipe_in") == "'custom'"
    texts = box.errors('r.wipe_in = ("left", 0.3)')
    assert texts and "wipe_in" in texts[0] and "edit its keys" in texts[0]


@pytest.mark.parametrize(
    ("bad", "word"),
    [('("diagonal", 1)', "right"), ('("right", -1)', "wipe_in"), ('"diagonal"', "center-x"), ("1", "wipe_in")],
)
def test_bad_wipes_are_refused_and_named(box, bad, word):
    texts = box.errors(f"r.wipe_in = {bad}")
    assert texts and "wipe_in" in texts[0] and word in texts[0]
    assert box.value("r.wipe_in") == "None"


def test_a_wipe_edit_is_one_undo_step(box):
    box.ok('r.wipe_in = ("down", 0.3)')
    box.ok("undo()")
    assert box.value("r.wipe_in") == "None"
    assert box.value("r.keys('clip_bottom')") == "[]"


def test_born_here_takes_a_wipe(box):
    box.ok('playhead.go(2)\nr.born_here(wipe=("right", 0.4))')
    assert box.value("r.born") == "2"
    assert box.value("r.wipe_in") == "('right', 0.4)"
    assert box.value("r.fade_in") == "0.3"


def test_stagger_births_wipes_each_element_in(console):
    console.ok("a = Rect(x=0, y=0)\nb = Rect(x=0, y=300)")
    console.ok('scene.pick("rect1", "rect2").stagger_births(cues=True, wipe="right")')
    assert console.value("a.wipe_in") == "('right', 0.3)"
    assert console.value("b.wipe_in") == "('right', 0.3)"
    assert console.value("(a.born, b.born)") == "(1, 2)"


def test_reveal_and_hide_use_their_defaults_and_options(box):
    box.ok("r.reveal()")
    assert box.value("[(k[1], k[2]) for k in r.keys('clip_right')]") == "[(0.0, 1), (0.3, 0)]"
    box.ok('r.reveal(at=2, duration=0.5)')
    assert box.value("[(k[1], k[2]) for k in r.keys('clip_right')][-2:]") == "[(2.0, 1), (2.5, 0)]"
    box.ok('r.hide("left", 0.4, at=3, ease="linear")')
    assert box.value("[(k[1], k[2], k[3]) for k in r.keys('clip_right')][-2:]") == (
        "[(3.0, 0, 'linear'), (3.4, 1, 'linear')]"
    )


def test_reveal_is_refused_for_bad_arguments(box):
    for call in ('r.reveal("diagonal")', "r.reveal(duration=-1)", "r.hide(at=-1)", 'r.reveal(ease="wobbly")'):
        assert box.errors(call), call


def test_a_collection_reveal_is_one_undo_step(console):
    console.ok("a = Rect(x=0, y=0)\nb = Rect(x=0, y=300)")
    console.ok('scene.pick("rect1", "rect2").reveal("down", 0.4, at=1)')
    assert console.value("len(a.keys('clip_bottom'))") == "2"
    assert console.value("len(b.keys('clip_bottom'))") == "2"
    console.ok("undo()")
    assert console.value("a.keys('clip_bottom')") == "[]"
    assert console.value("b.keys('clip_bottom')") == "[]"
