"""Stacks (User Story 7)."""

import pytest
from conftest import read_scene, wait_saved


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


@pytest.fixture
def stack(console):
    console.ok("a = Rect(w=100, h=20)")
    console.ok("b = Rect(w=40, h=30)")
    console.ok("s = Stack(a, b, gap=10, x=100, y=100)")
    return console


def test_children_are_arranged_in_order(stack):
    assert stack.value("a.y") == "100"
    assert stack.value("b.y") == "130"
    assert stack.value("s.h") == "60"
    assert stack.value("s.w") == "100"


def test_adding_a_child_lays_out_again(stack):
    stack.ok("c = Rect(w=10, h=10)")
    stack.ok("s.add(c)")
    assert stack.value("c.y") == "170"
    stack.ok("d = Rect(w=10, h=10)")
    stack.ok("s.add(d, index=0)")
    assert stack.value("d.y") == "100"
    assert stack.value("a.y") == "120"


def test_removing_a_child_lays_out_again(stack):
    stack.ok("a.delete()")
    assert stack.value("b.y") == "100"


def test_reordering_lays_out_again(stack):
    stack.ok("s.move_child(b, 0)")
    assert stack.value("b.y") == "100"
    assert stack.value("a.y") == "140"


def test_resizing_a_child_lays_out_again(stack):
    stack.ok("a.h = 50")
    assert stack.value("b.y") == "160"


def test_reserve_is_stored(stack, editor):
    stack.ok("s.reserve = False")
    wait_saved()
    assert read_scene(editor.project, "scene-1")["elements"][0]["reserve"] is False


def test_positioning_a_child_is_refused_with_a_reason(stack):
    assert "stack" in errors(stack.run("a.x = 5"))[0]
    assert stack.value("a.y") == "100"


def test_a_relation_on_a_child_is_refused(stack):
    stack.ok("r = Rect(w=1, h=1)")
    assert "stack" in errors(stack.run("a.left = r.right"))[0]


def test_ungrouping_keeps_positions(stack, editor):
    stack.ok("s.ungroup()")
    assert [row["id"] for row in stack.state["tree"]] == ["rect1", "rect2"]
    assert stack.value("b.y") == "130"
    assert stack.value("a.x") == "100"
    wait_saved()
    assert read_scene(editor.project, "scene-1")["elements"][1]["y"] == 130


def test_direction_and_alignment_can_change(stack):
    stack.ok('s.direction = "row"')
    assert stack.value("b.x") == "210"
    stack.ok('s.align = "end"')
    assert stack.value("a.y") == "110"


def test_dragging_a_child_is_refused_with_a_reason(stack):
    stack.send(type="select", ids=["rect1"])
    stack.wait_for("state")
    stack.messages.clear()
    stack.send(type="pointer_down", x=150, y=110, tool="select", extend=False, keep_relation=False)
    refusal = stack.wait_for("refused")
    assert "stack" in refusal["reason"]
    stack.send(type="pointer_move", x=300, y=300)
    stack.send(type="pointer_up", x=300, y=300)
    assert stack.value("a.y") == "100"
