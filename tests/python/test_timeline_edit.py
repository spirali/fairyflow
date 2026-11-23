"""Editing existing keyframes from the console (feature 013, contracts/console-api.md)."""

import pytest
from conftest import ConsoleClient

errors = ConsoleClient.error_texts


@pytest.fixture
def box(console):
    console.ok("r = Rect(x=100, y=100, w=100, h=100)")
    console.ok('r.key(x=0, at=0, ease="linear")\nr.key(x=100, at=1, ease="linear")')
    console.ok("r.key(opacity=1, at=0)\nr.key(opacity=0.5, at=1)")
    return console


def times(console, name="x"):
    return console.value(f"[k[1] for k in r.keys('{name}')]")


def test_shift_keys_moves_chosen_keys(box):
    box.ok('r.shift_keys(-0.5, "x", at=1)')
    assert times(box) == "[0.0, 0.5]"
    assert times(box, "opacity") == "[0.0, 1.0]"


def test_shift_keys_without_names_moves_every_track(box):
    box.ok("r.shift_keys(0.2, at=1)")
    assert times(box) == "[0.0, 1.2]"
    assert times(box, "opacity") == "[0.0, 1.2]"


def test_shift_keys_takes_a_list_of_times(box):
    box.ok('r.shift_keys(0.5, "x", at=[0, 1])')
    assert times(box) == "[0.5, 1.5]"


def test_shift_keys_is_one_undo_step(box):
    box.ok('r.shift_keys(0.5, "x", "opacity")')
    box.ok("undo()")
    assert times(box) == "[0.0, 1.0]"
    assert times(box, "opacity") == "[0.0, 1.0]"


def test_shift_keys_rounds_to_frames_and_stops_at_zero(box):
    box.ok('r.shift_keys(0.01, "x", at=1)')
    assert times(box) == "[0.0, 1.0]"
    box.ok('r.shift_keys(-0.02, "x", at=1)')
    assert times(box) == "[0.0, 0.967]"
    box.ok('r.shift_keys(-5, "x")')
    assert times(box) == "[0.0, 0.967]"


def test_a_key_landing_on_another_replaces_it(box):
    box.ok('r.shift_keys(-1, "x", at=1)')
    assert box.value("r.keys('x')") == "[(1, 0.0, 100, 'linear')]"


def test_segment_takes_a_number_or_a_cue_name(box):
    box.ok('playhead.time = 1\ncue("mid")')
    box.ok("r.key(y=10, at=0.2, segment=2)")
    box.ok('r.shift_keys(0.1, "y", segment=2)')
    assert box.value("r.keys('y')[0][1]") == "0.3"
    box.ok('r.key(y=20, at=0.1, segment="mid")')
    box.ok('r.clear_keys("y", at=0.1, segment="mid")')
    assert box.value("len(r.keys('y'))") == "1"


def test_stretch_keys_scales_about_a_moment(box):
    box.ok('r.key(x=50, at=0.6, ease="linear")')
    box.ok('r.stretch_keys(1.5, "x", about=0)')
    assert times(box) == "[0.0, 0.9, 1.5]"


def test_stretch_keys_that_merge_are_refused(box):
    box.ok("r.key(x=50, at=0.04)")
    text = " ".join(errors(box.run('r.stretch_keys(0.1, "x", about=0)')))
    assert "would fall on one frame" in text
    assert times(box) == "[0.0, 0.04, 1.0]"


def test_ease_keys_sets_the_easing(box):
    box.ok('r.ease_keys("ease-out", "x", at=1)')
    assert box.value("[k[3] for k in r.keys('x')]") == "['linear', 'ease-out']"


def test_clear_keys_removes_keys_in_the_segment(box):
    box.ok('r.clear_keys("opacity", at=0)')
    assert times(box, "opacity") == "[1.0]"
    box.ok("r.clear_keys()")
    assert box.value("r.keys('x')") == "[]"


def test_scale_names_both_tracks(box):
    box.ok("r.key(scale=1, at=0)\nr.key(scale=2, at=1)")
    box.ok('r.shift_keys(0.5, "scale", at=1)')
    assert times(box, "scale_x") == "[0.0, 1.5]"
    assert times(box, "scale_y") == "[0.0, 1.5]"


def test_a_time_without_a_key_is_an_error(box):
    text = " ".join(errors(box.run('r.shift_keys(0.1, "x", at=0.5)')))
    assert "no x keyframe at 0.5 s in segment 1" in text


def test_a_collection_skips_elements_without_keys(box):
    box.ok("Rect()")
    box.ok('scene.pick("rect1", "rect2").shift_keys(0.5, "x", at=1)')
    assert times(box) == "[0.0, 1.5]"
    assert errors(box.run('scene.pick("rect2").shift_keys(0.5)'))


def test_a_name_alone_keys_the_value_at_that_moment(box):
    box.ok("playhead.time = 1")
    box.ok('r.key("x", at=0.3)')
    assert box.value("r.keys('x')[1][2]") == "30"


def test_a_collection_keys_each_elements_own_value(box):
    box.ok("s = Rect(x=500, y=0, w=10, h=10)")
    box.ok('scene.pick("rect1", "rect2").key("x", at=0.3)')
    assert box.value("r.keys('x')[1][2]") == "30"
    assert box.value("s.keys('x')[0][2]") == "500"
    box.ok("undo()")
    assert box.value("s.keys('x')") == "[]"


def test_hold_repeats_the_previous_keys_value(box):
    box.ok('r.key("x", at=0.6, hold=True)')
    assert box.value("r.keys('x')") == "[(1, 0.0, 0, 'linear'), (1, 0.6, 0, 'ease-in-out'), (1, 1.0, 100, 'linear')]"
    box.ok("undo()")
    assert box.value("len(r.keys('x'))") == "2"


def test_hold_at_the_playhead_on_a_collection(box):
    box.ok("s = Rect(x=0, y=0, w=10, h=10)\ns.key(opacity=0.2, at=0); s.key(opacity=1, at=1)")
    box.ok("playhead.time = 0.5")
    box.ok('scene.pick("rect1", "rect2").key("opacity", hold=True)')
    assert box.value("r.keys('opacity')[1][1:3]") == "(0.5, 1)"
    assert box.value("s.keys('opacity')[1][1:3]") == "(0.5, 0.2)"


def test_hold_without_an_earlier_key_is_refused(box):
    text = " ".join(errors(box.run('r.key("x", at=0, hold=True)')))
    assert "no earlier x keyframe to hold" in text


def test_hold_takes_names_not_values(box):
    assert errors(box.run("r.key(x=5, hold=True)"))
    assert errors(box.run("r.key(hold=True)"))


def test_the_panel_holds_the_previous_value_at_the_playhead(box):
    box.ok("playhead.time = 0.5")
    outcome = box.panel_edit(["rect1"], {"type": "hold_key", "member": "x"})
    assert outcome["type"] == "property_applied", outcome
    assert box.value("r.keys('x')[1][1:3]") == "(0.5, 0)"


def test_insert_time_at_the_end_lengthens_the_segment(box):
    box.ok("scene.insert_time(0.5, at=1)")
    assert box.value("[k[1] for k in r.keys('x')]") == "[0.0, 1.0]"
    box.ok("playhead.time = 10")
    assert box.value("playhead.time") == "1.5"
    box.ok("undo()")
    box.ok("playhead.time = 10")
    assert box.value("playhead.time") == "1"


def test_insert_time_in_a_motion_pauses_it(box):
    box.ok("scene.insert_time(1, at=0.5)")
    assert box.value("r.keys('x')") == "[(1, 0.0, 0, 'linear'), (1, 0.5, 50, 'linear'), (1, 2.0, 100, 'linear')]"


def test_remove_time_deletes_and_moves_keys(box):
    box.ok('r.key(x=50, at=0.5, ease="linear")')
    box.ok("scene.remove_time(0.6, at=0.2)")
    assert box.value("[k[1] for k in r.keys('x')]") == "[0.0, 0.4]"


def test_remove_time_with_nothing_after_is_refused(box):
    text = " ".join(errors(box.run("scene.remove_time(0.5, at=1)")))
    assert "no time after the playhead" in text


def test_removing_the_last_key_leaves_the_value_it_gave(console):
    console.ok("r = Rect(x=100, y=100, w=100, h=100)")
    console.ok("r.key(x=300, at=0)")
    console.ok('r.clear_key("x", at=0)')
    assert console.value("r.keys('x')") == "[]"
    assert console.value("r.x") == "300"


def test_clear_key_on_a_collection_clears_each_element(console):
    console.ok("a = Rect(x=10, y=10, w=50, h=50)\nb = Rect(x=20, y=10, w=50, h=50)")
    console.ok('a.key(x=100, at=0)\nb.key(x=200, at=0)')
    console.ok('Collection([a, b]).clear_key("x", at=0)')
    assert console.value("[a.x, b.x]") == "[100, 200]"


def test_a_missing_key_at_zero_names_zero_seconds(console):
    """Feature 024 (FR-003): zero is shown as 0, never as an empty time."""
    console.ok("r = Rect(x=100, y=100, w=100, h=100)")
    console.ok("r.key(x=10, at=1)")
    text = " ".join(errors(console.run('r.shift_keys(0.1, "x", at=0)')))
    assert "no x keyframe at 0 s in segment 1" in text
