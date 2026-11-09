"""Positioning elements relative to others (User Story 3)."""

import json

from conftest import read_scene, wait_saved


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


def boxes(console):
    console.ok("box = Rect(x=100, y=100, w=200, h=100)")
    console.ok("label = Rect(x=0, y=0, w=50, h=20)")


def test_a_relation_places_and_follows(console):
    boxes(console)
    console.ok("label.left = box.right + (10, 0)")
    assert console.value("label.x") == "310"
    assert console.value("label.y") == "140"
    console.ok("box.move(100, 50)")
    assert console.value("label.x") == "410"
    assert console.value("label.y") == "190"


def test_a_relation_is_stored_as_data(console, editor):
    boxes(console)
    console.ok("label.left = box.right + (10, 0)")
    wait_saved()
    stored = read_scene(editor.project, "scene-1")["elements"][1]
    assert stored["at"] == {
        "own_anchor": "left",
        "ref": "rect1",
        "anchor": "right",
        "dx": 10,
        "dy": 0,
    }
    assert "x" not in stored


def test_relating_to_the_slide(console):
    console.ok("r = Rect(w=100, h=100)")
    console.ok("r.center = slide.center")
    assert console.value("r.x") == "910"


def test_following_a_tag_when_the_text_changes(console):
    console.ok('t = Text("a «w:word»", x=100, y=100)')
    console.ok("r = Rect(w=10, h=10)")
    console.ok("r.left = t.tag('w').right")
    before = float(console.value("r.x"))
    console.ok('t.markup = "a much longer start «w:word»"')
    assert float(console.value("r.x")) > before


def test_following_a_line(console):
    console.ok('c = Code("one\\ntwo", language="text", x=100, y=100)')
    console.ok("r = Rect(w=10, h=10)")
    console.ok("r.top_left = c.line(2).top_left")
    assert float(console.value("r.y")) > 100


def test_a_cycle_is_refused_and_named(console):
    boxes(console)
    console.ok("label.left = box.right")
    lines = console.run("box.left = label.right")
    assert errors(lines)
    assert "cycle" in errors(lines)[0]
    assert "rect1" in errors(lines)[0] and "rect2" in errors(lines)[0]


def test_another_scene_cannot_be_a_reference(console):
    console.ok("a = Rect(w=10, h=10)")
    lines = console.run("""
other = project.add_scene("two")
b = other.Rect(w=10, h=10)
b.left = a.right
""")
    assert "same scene" in errors(lines)[0]


def test_a_vanished_tag_holds_its_position_and_warns(console):
    console.send(type="viewport", width=960, height=540, dpr=1)
    console.wait_for("geometry")
    console.ok('t = Text("a «w:word»", x=100, y=100)')
    console.ok("r = Rect(w=10, h=10)")
    console.ok("r.left = t.tag('w').right")
    held = console.value("r.x")
    console.messages.clear()
    console.ok('t.markup = "no tag here at all, and a lot longer"')
    assert console.value("r.x") == held
    console.wait_for_notice('"w"')


def test_deleting_a_target_fixes_its_dependents_in_one_undo(console, editor):
    boxes(console)
    console.ok("label.left = box.right + (10, 0)")
    console.ok("box.delete()")
    assert console.value("label.x") == "310"
    wait_saved()
    stored = read_scene(editor.project, "scene-1")["elements"][0]
    assert stored["x"] == 310 and "at" not in stored
    console.ok("undo()")
    assert len(console.state["tree"]) == 2
    assert console.value("label.x") == "310"
    wait_saved()
    assert "at" in read_scene(editor.project, "scene-1")["elements"][1]


def test_setting_x_replaces_a_relation(console, editor):
    boxes(console)
    console.ok("label.left = box.right")
    console.ok("label.x = 5")
    console.ok("box.move(100, 0)")
    assert console.value("label.x") == "5"


def test_move_on_a_relation_changes_its_offset(console):
    boxes(console)
    console.ok("label.left = box.right")
    console.ok("label.move(7, 0)")
    console.ok("box.move(100, 0)")
    assert console.value("label.x") == "407"


def test_an_anchor_can_be_read(console):
    boxes(console)
    assert console.value("box.right.x") == "300"
    assert console.value("(box.right + (1, 2)).y") == "152"
