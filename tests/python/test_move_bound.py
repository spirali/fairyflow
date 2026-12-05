"""`move()` and a drag on the canvas follow one rule for bound positions (feature 017, FR-044)."""

import pytest


@pytest.fixture
def bound(console):
    console.ok("mark = Rect(x=500, y=500, w=50, h=50); mark.name = 'mark'")
    console.ok("r = Rect(x=100, y=100, w=100, h=100); r.name = 'r'")
    return console


def binding(console, element, prop):
    return console.value(f"{element}._data()['exprs']['{prop}']['=']")


def test_move_changes_the_number_at_the_end_and_keeps_the_binding(bound):
    bound.ok("r.x = expr('mark.x - 400'); r.move(100, 80)")
    assert binding(bound, "r", "x") == "'mark.x - 300'"
    assert bound.value("(r.x, r.y)") == "(200, 180)"
    bound.ok("mark.move(10, 0)")
    assert bound.value("r.x") == "210"


def test_move_leaves_an_axis_it_does_not_move_as_written(bound):
    bound.ok("r.x = expr('mark.x'); r.move(0, 80)")
    assert binding(bound, "r", "x") == "'mark.x'"
    assert bound.value("(r.x, r.y)") == "(500, 180)"


def test_move_changes_both_numbers_of_a_bound_point(bound):
    bound.ok("r.pos = expr('mark.top_left + (-400, -400)'); r.move(100, 80)")
    assert binding(bound, "r", "pos") == "'mark.top_left + (-300, -320)'"
    assert bound.value("(r.x, r.y)") == "(200, 180)"


def test_a_driven_axis_stays_and_the_other_moves(bound):
    bound.ok("r.x = expr('mark.x / 5'); r.move(100, 80)")
    assert binding(bound, "r", "x") == "'mark.x / 5'"
    assert bound.value("(r.x, r.y)") == "(100, 180)"


@pytest.mark.parametrize("ids", ["[mark, r]", "[r, mark]"])
def test_an_element_that_follows_another_moved_one_moves_once(bound, ids):
    bound.ok("r.x = expr('mark.x - 400')")
    bound.ok(f"a, b = {ids}; scene.pick(a.id, b.id).move(100, 80)")
    assert binding(bound, "r", "x") == "'mark.x - 400'"
    assert bound.value("(mark.x, mark.y, r.x, r.y)") == "(600, 580, 200, 180)"


def test_following_through_an_element_that_is_not_moved(bound):
    bound.ok("m = Rect(x=0, y=700); m.name = 'between'; m.x = expr('mark.x - 100'); r.x = expr('between.x - 300')")
    bound.ok("scene.pick(mark.id, r.id).move(100, 0)")
    assert bound.value("(mark.x, between.x, r.x)") == "(600, 500, 200)"


def test_reading_the_size_of_a_moved_element_is_not_following_it(bound):
    bound.ok("r.x = expr('mark.w + 50')")
    bound.ok("scene.pick(mark.id, r.id).move(100, 0)")
    assert bound.value("(mark.x, r.x)") == "(600, 200)"


def test_aligning_the_elements_on_the_slide_moves_a_follower_once(bound):
    bound.ok("r.x = expr('mark.x - 400'); scene.pick(mark.id, r.id).center_on_slide()")
    assert binding(bound, "r", "x") == "'mark.x - 400'"
    assert bound.value("mark.x - r.x") == "400"


def test_a_bound_axis_keeps_its_rule_when_the_other_axis_is_animated(bound):
    bound.ok("r.x = expr('mark.x - 400'); r.key(y=100, at=0); r.key(y=300, at=1)")
    bound.ok("r.move(100, 80)")
    assert binding(bound, "r", "x") == "'mark.x - 300'"
    assert bound.value("(r.x, r.y)") == "(200, 180)"
    assert bound.value("'x' in r._data().get('tracks', {})") == "False"


def test_a_bound_axis_keeps_its_rule_with_record_on(bound):
    bound.ok("r.x = expr('mark.x - 400')")
    bound.send(type="set_record", on=True)
    bound.wait_for("state")
    bound.ok("r.move(100, 80)")
    assert binding(bound, "r", "x") == "'mark.x - 300'"
    assert bound.value("(r.x, r.y)") == "(200, 180)"
