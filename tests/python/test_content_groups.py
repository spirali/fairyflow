"""Groups (User Story 6)."""

import base64

import pytest
from conftest import read_scene, wait_saved


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


@pytest.fixture
def pair(console):
    console.ok("a = Rect(x=100, y=100, w=100, h=100)")
    console.ok("b = Rect(x=300, y=200, w=100, h=100)")
    return console


def test_grouping_leaves_positions_alone_and_is_one_undo(pair, editor):
    pair.ok("g = Group(a, b)")
    assert [row["id"] for row in pair.state["tree"]] == ["group1"]
    assert [c["id"] for c in pair.state["tree"][0]["children"]] == ["rect1", "rect2"]
    assert pair.value("a.x") == "100"
    assert pair.value("b.x") == "300"
    pair.ok("undo()")
    assert [row["id"] for row in pair.state["tree"]] == ["rect1", "rect2"]


def test_a_selection_can_be_grouped(pair):
    pair.ok('scene.pick("rect1", "rect2").group(name="both")')
    assert pair.state["tree"][0]["name"] == "both"


def test_moving_a_group_moves_its_children(pair):
    pair.ok("g = Group(a, b)")
    pair.ok("g.move(10, 20)")
    assert pair.value("a.x") == "110"
    assert pair.value("b.y") == "220"


def test_scale_and_rotation_affect_children(pair):
    pair.ok("g = Group(a, b)")
    pair.ok("g.scale = 2")
    # Scaled about the group's center at (250, 200).
    assert pair.value("a.w") == "200"
    assert pair.value("a.x") == "-50"
    pair.ok("g.scale = 1")
    pair.ok("g.rotation = 90")
    assert pair.value("g.rotation") == "90"
    assert pair.value("a.w") == "100"


def test_the_group_is_a_usable_reference(pair):
    pair.ok("g = Group(a, b)")
    assert pair.value("g.w") == "300"
    pair.ok("c = Rect(w=10, h=10)")
    pair.ok("c.left = g.right")
    assert pair.value("c.x") == "400"


def test_ungrouping_keeps_appearance(pair):
    pair.ok("g = Group(a, b)")
    pair.ok("g.move(50, 0)")
    pair.ok("g.ungroup()")
    assert [row["id"] for row in pair.state["tree"]] == ["rect1", "rect2"]
    assert pair.value("a.x") == "150"
    assert pair.value("b.x") == "350"


def test_ungrouping_a_scaled_or_rotated_group_is_refused(pair):
    pair.ok("g = Group(a, b)")
    pair.ok("g.scale = 2")
    assert "reset them first" in errors(pair.run("g.ungroup()"))[0]
    assert pair.state["tree"][0]["id"] == "group1"


def test_ungrouping_bakes_opacity_into_children(pair, editor):
    pair.ok("a.opacity = 0.5")
    pair.ok("g = Group(a, b)")
    pair.ok("g.opacity = 0.5")
    pair.ok("g.ungroup()")
    wait_saved()
    stored = read_scene(editor.project, "scene-1")["elements"][0]
    assert stored["opacity"] == 0.25


def test_a_click_selects_the_outermost_group(pair):
    pair.ok("g = Group(a, b)")
    pair.send(type="hit_test", x=150, y=150)
    assert pair.wait_for("hit_result")["id"] == "group1"


def test_deleting_a_group_removes_its_children_in_one_undo(pair):
    pair.ok("g = Group(a, b)")
    pair.ok("g.delete()")
    assert pair.state["tree"] == []
    pair.ok("undo()")
    assert len(pair.state["tree"][0]["children"]) == 2


def test_groups_nest(pair):
    pair.ok("g = Group(a)")
    pair.ok("outer = Group(g, b)")
    tree = pair.state["tree"][0]
    assert [c["id"] for c in tree["children"]] == ["group1", "rect2"]
    assert tree["children"][0]["children"][0]["id"] == "rect1"
    pair.ok("outer.move(5, 0)")
    assert pair.value("a.x") == "105"


def test_elements_with_different_parents_cannot_be_grouped(pair):
    pair.ok("g = Group(a)")
    assert "different parents" in errors(pair.run("Group(a, b)"))[0]


def test_a_stored_group_is_nested(pair, editor):
    pair.ok("Group(a, b)")
    wait_saved()
    stored = read_scene(editor.project, "scene-1")["elements"]
    assert len(stored) == 1 and len(stored[0]["children"]) == 2


# ---- Recursive find ---------------------------------------------------------


@pytest.fixture
def nested(console):
    console.ok("a = Text('A')")
    console.ok("s = Column(Text('B'), Group(Text('C'), Rect(0, 0, 5, 5)))")
    return console


def test_find_is_top_level_unless_deep(nested):
    assert nested.value("len(scene.find(lambda e: e.kind == 'text'))") == "1"
    assert nested.value("len(scene.find(lambda e: e.kind == 'text', deep=True))") == "3"


def test_all_elements_lists_nested_ones_in_painting_order(nested):
    assert nested.value("[e.id for e in scene.all_elements]") == (
        "['text1', 'column1', 'text2', 'group1', 'text3', 'rect1']"
    )


def test_descendants_of_a_container(nested):
    assert nested.value("[e.id for e in s.descendants]") == "['text2', 'group1', 'text3', 'rect1']"
    assert errors(nested.run("a.descendants"))


def test_a_collection_can_be_built_by_hand(nested):
    nested.ok("texts = Collection(e for e in scene.all_elements if e.kind == 'text')")
    nested.ok("texts.opacity = 0.5")
    assert nested.value("s.children[0].opacity") == "0.5"
    assert nested.value("len(Collection())") == "0"
    assert errors(nested.run("Collection([1, 2])"))
