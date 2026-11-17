"""Typing can never change anything, reach outside the editor, or hang the console."""

import random
import time

import pytest
from conftest import files_of, wait_saved


def preview(console, text, timeout=3):
    console.messages.clear()
    console.send(type="console_preview", text=text)
    return [b["id"] for b in console.wait_for("console_preview", timeout)["bounds"]]


@pytest.fixture
def rects(console):
    console.ok("for i in range(3): Rect(x=100 + i * 800, y=100, w=100, h=100)")
    return console


def test_a_selector_glows_its_matches(rects):
    assert preview(rects, "scene.find(lambda e: e.x > 960)") == ["rect3"]


def test_an_edit_glows_what_it_would_change_and_changes_nothing(editor, rects):
    wait_saved()
    before = files_of(editor.project)
    assert preview(rects, "rect1.move(5, 0)") == ["rect1"]
    assert preview(rects, "scene.elements.delete()") == ["rect1", "rect2", "rect3"]
    assert rects.value("len(scene.elements)") == "3"
    wait_saved()
    assert files_of(editor.project) == before


def test_bounds_are_the_current_position(rects):
    rects.messages.clear()
    rects.send(type="console_preview", text="rect1.move(500, 0)")
    bounds = rects.wait_for("console_preview")["bounds"]
    assert bounds[0]["x"] == 100


def test_a_new_rectangle_glows_nothing(rects):
    assert preview(rects, "Rect(x=1, y=1, w=5, h=5)") == []
    assert rects.value("len(scene.elements)") == "3"


def test_arithmetic_and_loops_work(rects):
    assert preview(rects, "scene.find(lambda e: e.x * 2 + 1 > 2000)") == ["rect3"]
    assert preview(rects, "for e in scene.elements: e.move(1, 0)") == ["rect1", "rect2", "rect3"]


@pytest.mark.parametrize("text", ["scene.find(", "for x in", "rect1.", ")", "   "])
def test_incomplete_input_glows_nothing(rects, text):
    assert preview(rects, text) == []
    errors = [m for m in rects.messages if m["type"] == "console_line"]
    assert errors == []


@pytest.mark.parametrize(
    "text",
    [
        '__import__("os").system("touch {marker}")',
        'open("{marker}", "w")',
        "my_helper()",
        "undo()",
        "reload_prologue()",
        "rect1.__class__",
        "scene.__class__.__init__",
        '"{{0.__class__}}".format(scene)',
        'exec("x")',
        "(lambda: rect1.delete())()",
        'scene.name.join(["a"])',
        "project.add_scene()",
        'scene.open()',
    ],
)
def test_input_outside_the_language_does_not_run(tmp_path, rects, text):
    marker = tmp_path / "marker"
    rects.ok("def my_helper():\n    rect1.delete()\n")
    assert preview(rects, text.format(marker=marker)) == []
    assert not marker.exists()
    assert rects.value("len(scene.elements)") == "3"
    assert rects.value("[s.name for s in project.scenes]") == "['scene-1']"


@pytest.mark.parametrize(
    "text",
    [
        "sum(range(10**11))",
        "sum(range(100000000000))",
        "9**9**9",
        "1 << 1000000000",
        '"x" * 1000000 * 1000000',
        "[0] * 100000000000",
        "scene.find(lambda e: e.name * 1000000 * 1000000)",
        'sum(1 for a in range(100000) for b in range(100000))',
        "while True: pass",
        "for a in range(100000):\n  for b in range(100000): a * b",
    ],
)
@pytest.mark.timing
def test_expensive_input_returns_promptly(rects, text):
    start = time.monotonic()
    assert preview(rects, text, timeout=2) == []
    assert time.monotonic() - start < 1
    assert rects.value("1 + 1") == "2"


def test_the_latest_preview_wins_and_clearing_removes_it(rects):
    assert preview(rects, "rect1.move(1, 0)") == ["rect1"]
    assert preview(rects, "") == []


def test_running_a_command_clears_the_glow(rects):
    preview(rects, "rect1.move(1, 0)")
    rects.messages.clear()
    rects.send(type="console_run", text="x = 1")
    assert rects.wait_for("console_preview")["bounds"] == []


def test_a_multi_statement_cell_glows_everything_it_would_affect(rects):
    assert preview(rects, "rect1.move(1, 0)\nrect3.move(2, 0)") == ["rect1", "rect3"]


def test_printing_a_query_glows_it_and_prints_nothing(rects):
    assert preview(rects, "print(scene.find(lambda e: e.x > 960))") == ["rect3"]
    assert not [m for m in rects.messages if m["type"] == "console_line"]


def test_printing_other_values_glows_nothing(rects):
    assert preview(rects, 'print(1, "two")') == []
    assert preview(rects, "print(rect1, end='')\nprint(rect2)") == ["rect1", "rect2"]


PIECES = [
    "scene.find(lambda e: e.x > {n})",
    "rect{i}.move({n}, 0)",
    "rect{i}.w = {n}",
    "rect{i}.delete()",
    "scene.elements.delete()",
    "sel.move({n}, {n})",
    "Rect(x={n}, y=1, w=5, h=5)",
    "for e in scene.elements: e.move({n}, 0)",
    "len(scene.elements) + {n}",
    "rect9.x",
    "rect{i}.name = 'name{n}'",
    "scene.pick('rect{i}').delete()",
]


def test_many_random_previews_change_nothing(editor, rects):
    wait_saved()
    before = files_of(editor.project)
    undo_before = rects.state["can_undo"]
    generator = random.Random(7)
    for _ in range(1000):
        piece = generator.choice(PIECES)
        preview(rects, piece.format(i=generator.randint(1, 4), n=generator.randint(-5, 2000)))
    wait_saved()
    assert files_of(editor.project) == before
    assert rects.state["can_undo"] == undo_before
    assert rects.value("len(scene.elements)") == "3"


def _glow(console, text):
    console.send(type="console_preview", text=text)
    return [b["id"] for b in console.wait_for("console_preview")["bounds"]]


def test_a_key_glows_and_changes_nothing(console):
    console.ok("Rect(x=100, y=100, w=10, h=10)")
    assert _glow(console, "rect1.key(x=5, at=0)") == ["rect1"]
    assert console.value("rect1.keys('x')") == "[]"


def test_a_lifetime_change_glows_and_changes_nothing(console):
    console.ok("cue()")
    console.ok("Rect(x=100, y=100, w=10, h=10)")
    assert _glow(console, "rect1.born = 2") == ["rect1"]
    assert console.value("rect1.born") == "None"


def test_adding_a_cue_previews_without_changing_anything(console):
    assert _glow(console, "cue()") == []
    assert len(console.state["segments"]) == 1
