"""User Story 2: variables on groups and the slide (feature 017)."""

import pytest
from test_console_api import errors


def clock(console):
    console.ok('clock = Group(Rect(w=50, h=50, name="face"), name="clock", x=100, y=100)')


def test_assigning_creates_typed_variables(console):
    clock(console)
    console.ok("clock.vars.hours = 3")
    console.ok("clock.vars.on = True")
    console.ok('clock.vars.label = "red"')
    console.ok("clock.vars.spot = (10, 20)")
    console.ok('clock.vars.tint = ff2.color("#f80")')
    assert console.value("clock.vars.hours") == "3"
    assert console.value("clock.vars.on") == "True"
    assert console.value("clock.vars.label") == "'red'"
    assert console.value("clock.vars.spot") == "Point(10, 20)"
    assert console.value("sorted(clock.vars)") == "['hours', 'label', 'on', 'spot', 'tint']"
    assert console.value('"hours" in clock.vars') == "True"


def test_keys_sample_at_the_playhead(console):
    clock(console)
    console.ok("clock.vars.hours = 3")
    console.ok("cue()")
    console.ok("clock.vars.hours.key(3, at=0)")
    console.ok("clock.vars.hours.key(6, at=1, ease='linear')")
    assert [k[2] for k in json_keys(console)] == [3, 3, 6]
    console.ok("playhead.go(2, 0.5)")
    assert float(console.value("float(clock.vars.hours)")) == pytest.approx(4.5)


def json_keys(console):
    return eval(console.value("clock.vars.hours.keys"))


def test_a_child_expression_reads_a_variable_by_bare_name(console):
    clock(console)
    console.ok("clock.vars.hours = 3")
    console.ok("face = clock.children[0]; face.x = clock.ref.vars.hours * 10")
    assert console.value("face.x") == "130"


def test_a_variable_bound_by_an_expression_follows(console):
    clock(console)
    console.ok("clock.vars.hours = 3")
    console.ok("clock.vars.double = clock.ref.vars.hours * 2")
    assert console.value("clock.vars.double") == "6"
    console.ok("clock.vars.hours = 4")
    assert console.value("clock.vars.double") == "8"


def test_a_cycle_is_refused(console):
    clock(console)
    console.ok("clock.vars.a = 1")
    error = errors(console.run("clock.vars.a = clock.ref.vars.a"))[0]
    assert "cycle" in error.lower()


def test_deleting_leaves_readers_on_their_last_value_and_undoes_in_one_step(console):
    clock(console)
    console.ok("clock.vars.hours = 3")
    console.ok("face = clock.children[0]; face.x = clock.ref.vars.hours * 10")
    console.ok("del clock.vars.hours")
    assert console.value("face.x") == "130"
    assert console.value("list(clock.vars)") == "[]"
    console.ok("undo()")
    assert console.value("list(clock.vars)") == "['hours']"


def test_slide_variables_and_constants_are_read_only_where_they_must_be(console):
    console.ok('slide.vars.title = "Intro"')
    assert console.value("slide.vars.title") == "'Intro'"
    assert "read-only" in errors(console.run("project.constants.a = 1"))[0]


def test_a_name_equal_to_a_child_is_refused(console):
    clock(console)
    assert "face" in errors(console.run("clock.vars.face = 1"))[0]


def test_each_command_is_one_undo_step(console):
    clock(console)
    console.ok("clock.vars.hours = 3")
    console.ok("undo()")
    assert console.value("list(clock.vars)") == "[]"



def test_keys_can_be_removed_and_eased_by_time(console):
    clock(console)
    console.ok("clock.vars.hours = 3")
    console.ok("clock.vars.hours.key(3, at=0)")
    console.ok("clock.vars.hours.key(6, at=1)")
    console.ok("clock.vars.hours.ease_key('ease_in', 1)")
    assert "ease_in" in console.value("clock.vars.hours.keys[-1][3]") or "ease-in" in console.value("clock.vars.hours.keys[-1][3]")
    console.ok("clock.vars.hours.remove_key(1)")
    assert console.value("len(clock.vars.hours.keys)") == "1"
