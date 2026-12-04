"""Clip members of every element (feature 032)."""

import time

import pytest
from conftest import ConsoleClient, files_of

errors = ConsoleClient.error_texts


@pytest.fixture
def box(console):
    console.ok("r = Rect(x=100, y=100, w=200, h=100)")
    return console


def test_each_side_is_set_and_read(box):
    for side in ("left", "top", "right", "bottom"):
        box.ok(f"r.clip_{side} = 0.25")
        assert box.value(f"r.clip_{side}") == "0.25"
    assert box.value("r.clip") == "(0.25, 0.25, 0.25, 0.25)"


def test_clip_sets_a_tuple_a_number_or_none(box):
    box.ok("r.clip = (0, 0.1, 0.5, 0)")
    assert box.value("r.clip") == "(0, 0.1, 0.5, 0)"
    box.ok("r.clip = 0.2")
    assert box.value("r.clip") == "(0.2, 0.2, 0.2, 0.2)"
    box.ok("r.clip = None")
    assert box.value("r.clip") == "(0, 0, 0, 0)"


@pytest.mark.parametrize("bad", ["1.5", "-0.1", '"a"'])
def test_a_bad_side_is_refused_and_named(box, bad):
    box.ok("r.clip_left = 0.3")
    texts = box.errors(f"r.clip_left = {bad}")
    assert texts and "clip_left" in texts[0]
    assert box.value("r.clip_left") == "0.3"


def test_a_bad_tuple_is_refused_and_named(box):
    texts = box.errors("r.clip = (0, 1)")
    assert texts and "clip" in texts[0] and "left, top, right, bottom" in texts[0]
    assert box.value("r.clip") == "(0, 0, 0, 0)"


def test_one_assignment_is_one_undo_step(box):
    box.ok("r.clip = (0.1, 0.2, 0.3, 0.4)")
    box.ok("undo()")
    assert box.value("r.clip") == "(0, 0, 0, 0)"


def test_key_writes_four_tracks_for_clip(box):
    box.ok("r.key(clip=(0, 0, 1, 0), at=0)\nr.key(clip=0, at=1)")
    assert box.value("r.keys('clip_right')[0][2]") == "1"
    assert box.value("r.keys('clip_left')[1][2]") == "0"
    assert box.value("len(r.keys('clip_top'))") == "2"


def test_a_clip_can_be_keyed_and_read_halfway(box):
    box.ok('r.key(clip_right=1, at=0, ease="linear")\nr.key(clip_right=0, at=1, ease="linear")')
    box.ok("playhead.time = 0.25")
    assert box.value("r.clip_right") == "0.75"


def test_a_clip_can_be_bound(box):
    box.ok('r.clip_right = expr("1 - scene.progress")')
    assert box.value("r.clip_right") != "None"
    box.ok("r.clip_right = 0.5")
    assert box.value("r.clip_right") == "0.5"


def test_a_project_without_clips_saves_no_clip_keys(box, editor):
    box.ok("r.clip = 0.5\nr.clip = None")
    # The last edit is saved last, so once it is on disk so is the state after the clip.
    box.ok("r.opacity = 0.5")
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        text = b"".join(files_of(editor.project).values())
        if b'"opacity": 0.5' in text:
            break
        time.sleep(0.05)
    assert b'"opacity": 0.5' in text
    assert b"clip_" not in text
