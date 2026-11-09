"""One-shot layout commands (User Story 8)."""

import pytest
from conftest import read_scene, wait_saved


@pytest.fixture
def three(console):
    console.ok("a = Rect(x=100, y=100, w=100, h=50)")
    console.ok("b = Rect(x=400, y=250, w=50, h=100)")
    console.ok("c = Rect(x=900, y=175, w=200, h=20)")
    console.ok('sel_all = scene.pick("rect1", "rect2", "rect3")')
    return console


PICK = 'scene.pick("rect1", "rect2", "rect3")'


@pytest.mark.parametrize(
    "edge,member,expected",
    [
        ("left", "x", ["100", "100", "100"]),
        ("top", "y", ["100", "100", "100"]),
    ],
)
def test_align_to_the_low_edges(three, edge, member, expected):
    three.ok(f'{PICK}.align("{edge}")')
    assert [three.value(f"{name}.{member}") for name in "abc"] == expected


def test_align_right(three):
    three.ok(f'{PICK}.align("right")')
    assert [three.value(f"{name}.right.x") for name in "abc"] == ["1100"] * 3


def test_align_bottom(three):
    three.ok(f'{PICK}.align("bottom")')
    assert [three.value(f"{name}.bottom.y") for name in "abc"] == ["350"] * 3


def test_align_center(three):
    three.ok(f'{PICK}.align("center")')
    assert [three.value(f"{name}.center.x") for name in "abc"] == ["600"] * 3


def test_align_middle(three):
    three.ok(f'{PICK}.align("middle")')
    assert [three.value(f"{name}.center.y") for name in "abc"] == ["225"] * 3


def test_aligning_is_one_undo_step(three):
    three.ok(f'{PICK}.align("left")')
    three.ok("undo()")
    assert three.value("c.x") == "900"


def test_an_unknown_edge_is_refused(three):
    lines = three.run(f'{PICK}.align("diagonal")')
    assert [line for line in lines if line["kind"] == "error"]


def test_distribute_keeps_the_ends_and_equalizes_gaps(three):
    three.ok(f"{PICK}.distribute_h()")
    assert three.value("a.x") == "100"
    assert three.value("c.x") == "900"
    left_gap = float(three.value("b.x")) - float(three.value("a.right.x"))
    right_gap = float(three.value("c.x")) - float(three.value("b.right.x"))
    assert left_gap == right_gap


def test_distribute_with_a_gap(three):
    three.ok(f"{PICK}.distribute_h(gap=10)")
    assert three.value("b.x") == "210"
    assert three.value("c.x") == "270"


def test_distribute_vertically(three):
    three.ok(f"{PICK}.distribute_v(gap=5)")
    # Top to bottom: a, c, b.
    assert three.value("c.y") == "155"
    assert three.value("b.y") == "180"


def test_center_on_the_slide(three):
    three.ok("a.center_on_slide()")
    assert three.value("a.x") == "910"
    three.ok("a.w = 200")
    assert three.value("a.x") == "910"


def test_center_on_the_slide_and_keep_it(three):
    three.ok("a.center_on_slide(keep=True)")
    three.ok("a.w = 200")
    assert three.value("a.x") == "860"


def test_grid_copies_a_template(console, editor):
    console.ok("t = Rect(x=0, y=0, w=100, h=50)")
    console.ok("cells = grid(t, 3, 2, gap=10, at=(20, 30))")
    assert len(console.state["tree"]) == 6
    assert console.value("cells[5].x") == "240"
    assert console.value("cells[5].y") == "90"
    wait_saved()
    assert all("x" in e for e in read_scene(editor.project, "scene-1")["elements"])
    console.ok("undo()")
    assert len(console.state["tree"]) == 1


def test_arrange_in_reading_order(three):
    three.ok(f"{PICK}.arrange_grid(2, gap=10, at=(0, 0))")
    # Reading order is a (top), then c, then b.
    assert three.value("a.x") == "0"
    assert three.value("c.x") == "210"
    assert three.value("b.y") == "110"


def test_results_are_ordinary_positions(three, editor):
    three.ok(f'{PICK}.align("left")')
    wait_saved()
    assert all("at" not in e for e in read_scene(editor.project, "scene-1")["elements"])
