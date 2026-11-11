"""Keyframes from the console (User Story 3)."""

import pytest
from conftest import read_scene, wait_saved


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


@pytest.fixture
def box(console):
    console.ok("r = Rect(x=100, y=100, w=100, h=100)")
    return console


def test_a_key_is_set_at_the_playhead(box):
    box.ok("r.key(x=0, at=0)\nr.key(x=100, at=1)")
    box.ok("playhead.time = 0.5")
    box.ok("r.key(x=500)")
    assert box.value("r.keys('x')[1]") == "(1, 0.5, 500, 'ease-in-out')"


def test_keys_take_easing_and_segment(box):
    box.ok("cue()")
    box.ok('r.key(y=10, at=0.25, segment=2, ease="ease-out")')
    assert box.value("r.keys('y')") == "[(2, 0.25, 10, 'ease-out')]"


def test_underscores_are_also_accepted_for_easing(box):
    box.ok('r.key(y=10, at=0, ease="ease_in")')
    assert box.value("r.keys('y')[0][3]") == "'ease-in'"


def test_an_unknown_easing_is_refused(box):
    assert errors(box.run('r.key(y=10, at=0, ease="wobbly")'))


def test_a_property_is_read_at_the_playhead(box):
    box.ok('r.key(x=0, at=0, ease="linear")\nr.key(x=100, at=1, ease="linear")')
    box.ok("playhead.time = 0.25")
    assert box.value("r.x") == "25"


def test_scale_keys_set_both_axes(box):
    box.ok("r.key(scale=2, at=0)")
    assert box.value("r.keys('scale_x')[0][2]") == "2"
    assert box.value("r.keys('scale_y')[0][2]") == "2"


def test_every_kind_has_scale_rotation_and_opacity(console):
    console.ok('t = Text("x")\nt.opacity = 0.5\nt.rotation = 20\nt.scale = 2')
    assert console.value("t.opacity") == "0.5"
    assert console.value("t.rotation") == "20"
    assert console.value("t.scale") == "2"


def test_a_collection_takes_a_key(box):
    box.ok("Rect()")
    box.ok('scene.pick("rect1", "rect2").key(opacity=0, at=0)')
    assert box.value("rect2.keys('opacity')[0][2]") == "0"


def test_clearing_one_key_and_a_track(box):
    box.ok("r.key(x=0, at=0)\nr.key(x=9, at=1)")
    box.ok("r.clear_key('x', at=1)")
    assert box.value("len(r.keys('x'))") == "1"
    box.ok("r.clear_key('x')")
    assert box.value("r.keys('x')") == "[]"


def test_assignment_between_keys_shifts_the_track(box):
    box.ok('r.key(x=0, at=0, ease="linear")\nr.key(x=100, at=1, ease="linear")')
    box.ok("playhead.time = 0.5")
    box.ok("r.x = 72")
    assert box.value("[k[2] for k in r.keys('x')]") == "[22, 122]"


def test_assignment_on_a_key_changes_only_it(box):
    box.ok("r.key(x=0, at=0)\nr.key(x=100, at=1)")
    box.ok("playhead.time = 1")
    box.ok("r.x = 300")
    assert box.value("[k[2] for k in r.keys('x')]") == "[0, 300]"


def test_a_static_property_is_simply_set(box):
    box.ok("r.opacity = 0.25")
    assert box.value("r.keys('opacity')") == "[]"


def test_a_key_is_in_slide_coordinates_inside_a_moved_group(console):
    console.ok("r = Rect(x=100, y=100, w=10, h=10)\ng = Group(r)\ng.move(50, 0)")
    console.ok("r.key(x=500, at=0)")
    assert console.value("r.x") == "500"
    assert console.value("r.keys('x')[0][2]") == "450"


def test_a_position_key_on_a_column_child_is_refused(console):
    console.ok("a = Rect()\ns = Column(a)")
    assert errors(console.run("a.key(x=1, at=0)"))
    console.ok("a.key(opacity=0, at=0)")


def test_a_relation_animates_its_offset(console):
    console.ok("b = Rect(x=100, y=0, w=100, h=10)")
    console.ok("a = Rect(w=10, h=10)\na.left = b.right + (10, 0)")
    console.ok("a.key(x=500, at=0)")
    console.ok("b.move(100, 0)")
    assert console.value("a.x") == "600"


def test_a_key_on_a_kind_without_the_property_is_refused(console):
    console.ok('t = Text("x")')
    assert errors(console.run('t.key(fill="red", at=0)'))


def test_an_unknown_property_is_refused(box):
    assert errors(box.run("r.key(width=1, at=0)"))


def test_keys_are_stored_in_milliseconds(box, editor):
    box.ok("r.key(x=5, at=1.5)")
    wait_saved()
    stored = read_scene(editor.project, "scene-1")["elements"][0]
    assert stored["tracks"]["x"][0]["at"] == 1500


def test_ungrouping_multiplies_opacity_into_any_kind(console):
    console.ok('t = Text("x")\ng = Group(t)\ng.opacity = 0.5\ng.ungroup()')
    assert console.value("t.opacity") == "0.5"


def test_an_animated_group_cannot_be_ungrouped(console):
    console.ok("r = Rect()\ng = Group(r)\ng.key(opacity=0, at=0)")
    assert "animated" in errors(console.run("g.ungroup()"))[0]


def test_deleting_a_target_keeps_an_animated_offset_moving(console):
    console.ok("b = Rect(x=100, y=0, w=100, h=10)")
    console.ok("a = Rect(w=10, h=10)\na.left = b.right")
    console.ok('a.key(x=0, at=0, ease="linear")\na.key(x=50, at=1, ease="linear")')
    console.ok("b.delete()")
    assert console.value("a.x") == "0"
    console.ok("playhead.time = 1")
    assert console.value("a.x") == "50"
