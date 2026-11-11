"""Rows and columns laying out their children (feature 004 User Story 7, merged into groups by 011)."""

import pytest
from conftest import read_scene, wait_saved


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


@pytest.fixture
def column(console):
    console.ok("a = Rect(w=100, h=20)")
    console.ok("b = Rect(w=40, h=30)")
    console.ok("s = Column(a, b, gap=10, x=100, y=100, align='start')")
    return console


def test_children_are_arranged_in_order(column):
    assert column.value("a.y") == "100"
    assert column.value("b.y") == "130"
    assert column.value("s.h") == "60"
    assert column.value("s.w") == "100"


def test_adding_a_child_lays_out_again(column):
    column.ok("c = Rect(w=10, h=10)")
    column.ok("s.add(c)")
    assert column.value("c.y") == "170"
    column.ok("d = Rect(w=10, h=10)")
    column.ok("s.add(d, index=0)")
    assert column.value("d.y") == "100"
    assert column.value("a.y") == "120"


def test_removing_a_child_lays_out_again(column):
    column.ok("a.delete()")
    assert column.value("b.y") == "100"


def test_reordering_lays_out_again(column):
    column.ok("s.move_child(b, 0)")
    assert column.value("b.y") == "100"
    assert column.value("a.y") == "140"


def test_resizing_a_child_lays_out_again(column):
    column.ok("a.h = 50")
    assert column.value("b.y") == "160"


def test_reserve_is_stored(column, editor):
    column.ok("s.reserve = False")
    wait_saved()
    assert read_scene(editor.project, "scene-1")["elements"][0]["reserve"] is False


def test_positioning_a_child_is_refused_with_a_reason(column):
    assert "row or column" in errors(column.run("a.x = 5"))[0]
    assert column.value("a.y") == "100"


def test_a_relation_on_a_child_is_refused(column):
    column.ok("r = Rect(w=1, h=1)")
    assert "row or column" in errors(column.run("a.left = r.right"))[0]


def test_ungrouping_keeps_positions(column, editor):
    column.ok("s.ungroup()")
    assert [row["id"] for row in column.state["tree"]] == ["rect1", "rect2"]
    assert column.value("b.y") == "130"
    assert column.value("a.x") == "100"
    wait_saved()
    assert read_scene(editor.project, "scene-1")["elements"][1]["y"] == 130


def test_direction_and_alignment_can_change(column):
    column.ok('s.direction = "row"')
    assert column.value("b.x") == "210"
    column.ok('s.align = "end"')
    assert column.value("a.y") == "110"


def test_dragging_a_child_is_refused_with_a_reason(column):
    column.send(type="select", ids=["rect1"])
    column.wait_for("state")
    column.messages.clear()
    column.send(type="pointer_down", x=150, y=110, tool="select", extend=False, keep_relation=False)
    refusal = column.wait_for("refused")
    assert "row or column" in refusal["reason"]
    column.send(type="pointer_move", x=300, y=300)
    column.send(type="pointer_up", x=300, y=300)
    assert column.value("a.y") == "100"
