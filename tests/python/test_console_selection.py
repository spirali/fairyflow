"""Selection between the console and the canvas (FR-035a, FR-035b)."""

import pytest
from conftest import ConsoleClient, read_scene, wait_saved

errors = ConsoleClient.error_texts


def echoes(lines):
    return [line for line in lines if line["kind"] == "echo"]


@pytest.fixture
def three(console):
    console.ok("for i in range(3): Rect(x=100 + i * 300, y=100, w=100, h=100)")
    return console


def test_an_element_selects_itself(three):
    three.ok("rect2.select()")
    assert three.state["selection"] == ["rect2"]


def test_a_collection_replaces_the_selection(three):
    three.ok("rect1.select()")
    three.ok('scene.pick("rect2", "rect3").select()')
    assert three.state["selection"] == ["rect2", "rect3"]


def test_a_found_set_can_be_selected(three):
    three.ok("scene.find(lambda e: e.x > 200).select()")
    assert three.state["selection"] == ["rect2", "rect3"]


def test_an_empty_collection_clears_the_selection(three):
    three.ok("rect1.select()")
    three.ok("scene.find(lambda e: False).select()")
    assert three.state["selection"] == []


def test_an_empty_collection_built_by_hand_clears_the_selection(three):
    three.ok("rect1.select()")
    three.ok("Collection([]).select()")
    assert three.state["selection"] == []


def test_a_new_element_can_be_selected_in_the_same_command(console):
    console.ok("Rect(x=0, y=0, w=10, h=10).select()")
    assert console.state["selection"] == ["rect1"]


def test_the_last_select_in_a_command_wins(three):
    three.ok("rect1.select()\nrect2.select()")
    assert three.state["selection"] == ["rect2"]


def test_sel_does_not_change_while_a_command_runs(three):
    three.ok("rect1.select()")
    lines = three.ok("rect2.select()\nprint(sel[0].id)")
    assert [line["text"] for line in lines if line["kind"] == "output"] == ["rect1"]


def test_a_failed_command_leaves_the_selection_alone(three):
    three.ok("rect1.select()")
    assert errors(three.run('rect2.select()\nraise ValueError("no")'))
    three.send(type="hit_test", x=1, y=1)
    three.wait_for("hit_result")
    assert three.state["selection"] == ["rect1"]


def test_selecting_is_not_an_undo_step_and_is_not_echoed(three):
    lines = three.ok("rect1.select()")
    assert not echoes(lines)
    three.ok("rect2.delete()")
    three.ok("rect3.select()")
    three.ok("undo()")
    assert len(three.state["tree"]) == 3


def test_a_deleted_element_is_dropped_from_the_selection(three):
    three.ok("rect1.select()\nrect1.delete()")
    assert three.state["selection"] == []


def test_another_scenes_element_is_refused(console):
    lines = console.run("""
other = project.add_scene("two")
other.Rect().select()
""")
    assert "open scene" in errors(lines)[0]
    assert len(console.state["scenes"]) == 1


def test_another_scene_can_be_selected_if_the_command_opens_it(console):
    console.ok("""
other = project.add_scene("two")
r = other.Rect()
r.select()
other.open()
""")
    assert console.state["selection"] == ["rect1"]
    assert console.state["current_scene"] != console.state["scenes"][0]["id"]


def test_a_member_is_set_on_the_whole_selection(three, editor):
    three.ok('scene.pick("rect1", "rect3").select()')
    three.ok("sel.y = 10")
    assert [three.value(f"rect{n}.y") for n in (1, 2, 3)] == ["10", "100", "10"]
    three.ok("undo()")
    assert [three.value(f"rect{n}.y") for n in (1, 3)] == ["100", "100"]


def test_setting_on_a_selection_is_saved(three, editor):
    three.ok('scene.pick("rect1", "rect2").fill = "red"')
    wait_saved()
    stored = read_scene(editor.project, "scene-1")["elements"]
    assert [e["fill"] for e in stored[:2]] == ["#ff0000ff"] * 2


def test_setting_a_member_one_element_lacks_changes_nothing(three):
    three.ok('Text("words", x=0, y=500)')
    three.ok('scene.pick("rect1", "text1").select()')
    assert "no fill" in errors(three.run('sel.fill = "red"'))[0]
    assert three.value("rect1.fill") != "'#ff0000ff'"


def test_reading_a_member_points_to_one_element(three):
    three.ok("rect1.select()")
    assert "sel[0].x" in errors(three.run("print(sel.x)"))[0]


def test_an_unknown_member_is_refused(three):
    three.ok("rect1.select()")
    assert errors(three.run("sel.colour = 1"))
    assert errors(three.run("sel.id = 'x'"))


def test_setting_on_an_empty_selection_does_nothing(three):
    three.ok("sel.x = 10")
    assert three.value("rect1.x") == "100"


def test_typing_a_selection_change_glows_but_selects_nothing(three):
    three.ok("rect1.select()")
    three.send(type="console_preview", text="rect1.x = 500\nrect2.select()")
    assert [b["id"] for b in three.wait_for("console_preview")["bounds"]] == ["rect1"]
    assert three.state["selection"] == ["rect1"]
