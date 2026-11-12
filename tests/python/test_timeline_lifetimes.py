"""Lifetimes (User Story 2)."""

import pytest
from conftest import read_scene, wait_saved


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


@pytest.fixture
def four(console):
    console.ok("cue()\ncue()\ncue()")
    console.ok("r = Rect(x=100, y=100, w=100, h=100)")
    return console


def test_a_lifetime_limits_where_an_element_is_alive(four):
    four.ok("r.born = 2\nr.dies = 3")
    for segment, expected in [(1, "False"), (2, "True"), (3, "True"), (4, "False")]:
        four.ok(f"playhead.go({segment})")
        assert four.value("r.alive") == expected


def test_lifetimes_take_cue_names(four):
    four.ok('scene.segments[1].cue = "here"')
    four.ok('r.born = "here"')
    assert four.value("r.born") == "2"


def test_always_clears_a_lifetime(four):
    four.ok("r.born = 2")
    four.ok("r.always()")
    assert four.value("r.born") == "None"


def test_a_dead_element_is_not_clickable(four):
    four.ok("r.born = 2")
    four.ok("playhead.go(1)")
    four.send(type="hit_test", x=150, y=150)
    assert four.wait_for("hit_result")["id"] is None
    four.ok("playhead.go(2)")
    four.send(type="hit_test", x=150, y=150)
    assert four.wait_for("hit_result")["id"] == "rect1"


def test_a_dead_element_stays_in_the_tree_marked(four):
    four.ok("r.born = 2")
    four.ok("playhead.go(1)")
    assert four.state["tree"][0]["alive"] is False
    four.ok("playhead.go(2)")
    assert four.state["tree"][0]["alive"] is True


def test_a_death_before_a_birth_is_refused(four):
    four.ok("r.born = 3")
    assert errors(four.run("r.dies = 2"))


def test_a_segment_that_does_not_exist_is_refused(four):
    assert errors(four.run("r.born = 9"))


def test_a_lifetime_is_stored(four, editor):
    four.ok("r.born = 2")
    wait_saved()
    stored = read_scene(editor.project, "scene-1")["elements"][0]
    assert stored["life"]["from"].startswith("s")


def test_born_here_adds_a_fade_as_opacity_keys(four):
    four.ok("playhead.go(2)")
    four.ok("r.born_here()")
    assert four.value("r.born") == "2"
    assert four.value("r.keys('opacity')") == "[(2, 0.0, 0, 'ease-in-out'), (2, 0.3, 1, 'ease-in-out')]"
    four.ok("undo()")
    assert four.value("r.born") == "None"
    assert four.value("r.keys('opacity')") == "[]"


def test_born_here_can_have_no_fade(four):
    four.ok("playhead.go(3)")
    four.ok("r.born_here(fade=None)")
    assert four.value("r.keys('opacity')") == "[]"


@pytest.mark.parametrize(
    "order,expected",
    [("top", [2, 3, 1]), ("left", [1, 2, 3]), ("id", [1, 2, 3])],
)
def test_stagger_orders(console, order, expected):
    console.ok("cue()\ncue()\ncue()")
    console.ok("playhead.go(1)")
    console.ok("Rect(x=0, y=200)\nRect(x=500, y=300)\nRect(x=900, y=100)")
    console.ok(f'scene.pick("rect1", "rect2", "rect3").stagger_births(order="{order}")')
    assert [int(console.value(f"rect{n}.born")) for n in (1, 2, 3)] == expected


def test_stagger_is_one_undo_step(four):
    four.ok("Rect()\nRect()")
    four.ok("playhead.go(1)")
    four.ok('scene.pick("rect1", "rect2", "rect3").stagger_births()')
    four.ok("undo()")
    assert four.value("rect2.born") == "None"


def test_stagger_refuses_too_few_segments(console):
    console.ok("Rect()\nRect()")
    assert "cues=True" in errors(console.run('scene.pick("rect1", "rect2").stagger_births()'))[0]


def test_stagger_can_add_segments(console):
    console.ok("Rect()\nRect()\nRect()")
    console.ok('scene.pick("rect1", "rect2", "rect3").stagger_births(cues=True)')
    assert len(console.state["segments"]) == 3


def test_a_selection_can_set_birth(four):
    four.ok("Rect()")
    four.ok('scene.pick("rect1", "rect2").born = 2')
    assert four.value("rect2.born") == "2"
