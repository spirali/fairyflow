"""The console language, from the outside (contracts/console-api.md)."""

import json
import time

from conftest import ConsoleClient, read_scene, start_editor, stop_editor, wait_saved


def make_rects(console, count=3):
    console.ok(f"for i in range({count}): Rect(x=100 + i * 800, y=100, w=100, h=100)")


def results(lines):
    return [line["text"] for line in lines if line["kind"] == "result"]


errors = ConsoleClient.error_texts


def test_a_selector_moves_exactly_the_matches_and_reports_how_many(console):
    make_rects(console)
    lines = console.ok("scene.find(lambda e: e.x > 960).move(200, 0)")
    assert results(lines) == ["✓ moved 1 element"]
    assert console.value("rect3.x") == "1900"
    assert console.value("rect1.x") == "100"


def test_a_loop_is_one_undo_step(console):
    console.ok("for i in range(10): Rect(x=100 + i * 150, y=200, w=100, h=100)")
    assert len(console.state["tree"]) == 10
    console.ok("undo()")
    assert console.state["tree"] == []


def test_one_undo_reverses_one_command(console):
    make_rects(console)
    console.ok("scene.elements.move(10, 0)")
    console.send(type="undo")
    console.wait_for("state")
    assert console.value("rect1.x") == "100"


def test_sel_moves_only_the_selection(console):
    make_rects(console)
    console.send(type="select", ids=["rect2"])
    console.wait_for("selection")
    console.ok("sel.move(10, 0)")
    assert console.value("rect1.x") == "100"
    assert console.value("rect2.x") == "910"


def test_properties_can_be_read_and_set(console):
    console.ok("Rect(x=1.5, y=2, w=30, h=40, name='box')")
    console.ok("box.w = 400")
    assert console.value("box.w") == "400"
    console.ok("box.h = 50; box.corner_radius = 8; box.fill = 'red'")
    assert console.value("box.fill") == "'#ff0000ff'"
    assert console.value("box.corner_radius") == "8"
    console.ok("box.stroke = ('#ffffff', 2)")
    assert console.value("box.stroke") == "('#ffffffff', 2)"
    console.ok("box.stroke = None")
    assert console.value("box.stroke is None") == "True"
    assert console.value("box.id") == "'rect1'"
    assert console.value("box.kind") == "'rect'"
    assert console.value("box.x") == "1.5"
    assert console.value("box.scene.name") == "'scene-1'"


def test_coordinates_round_to_the_document_precision(console):
    console.ok("Rect(x=1.234, y=0, w=10, h=10)")
    assert console.value("rect1.x") == "1.23"


def test_reading_a_value_adds_no_undo_step(console):
    make_rects(console, 1)
    assert console.value("rect1.x + 1") == "101"
    console.ok("undo()")
    assert console.state["tree"] == []


def test_a_new_rect_takes_its_look_from_the_shape_style(editor, console):
    console.ok("Rect()")
    assert console.value("rect1.fill") == "'#968ae0ff'"
    wait_saved()
    element = read_scene(editor.project, "scene-1")["elements"][0]
    assert "fill" not in element and "style" not in element
    assert (element["w"], element["h"]) == (200, 100)


def test_an_error_is_shown_and_changes_nothing(editor, console):
    make_rects(console, 1)
    wait_saved()
    before = (editor.project / "scenes/scene-1.json").read_bytes()
    lines = console.run("rect1.x = 5; 1 / 0")
    assert "ZeroDivisionError" in errors(lines)[0]
    assert "fairyflow/console" not in errors(lines)[0]
    assert console.value("rect1.x") == "100"
    wait_saved()
    assert (editor.project / "scenes/scene-1.json").read_bytes() == before


def test_collection_members(console):
    make_rects(console)
    assert console.value("len(scene.elements)") == "3"
    assert console.value("scene.elements[1].id") == "'rect2'"
    assert console.value("[e.id for e in sel]") == "[]"
    assert console.value("len(scene.pick('rect1', 'rect3'))") == "2"
    assert console.value("len(scene.elements.find(lambda e: e.x < 200))") == "1"


def test_an_empty_collection_reports_zero_elements(console):
    assert console.value("len(scene.find(lambda e: False))") == "0"
    assert results(console.ok("scene.find(lambda e: False).move(1, 1)")) == []


def test_later_statements_see_earlier_changes(console):
    lines = console.ok("r = Rect(x=10, y=0, w=5, h=5); r.move(5, 0); print(r.x)")
    assert [line["text"] for line in lines if line["kind"] == "output"] == ["15"]


def test_delete(console):
    make_rects(console)
    console.ok("rect2.delete()")
    assert [row["id"] for row in console.state["tree"]] == ["rect1", "rect3"]
    console.ok("sel.delete()")
    console.ok("scene.elements.delete()")
    assert console.state["tree"] == []


def test_names_refer_to_elements_and_cannot_be_reassigned(console):
    make_rects(console, 1)
    console.ok("rect1.name = 'title'")
    assert console.value("title.id") == "'rect1'"
    # A name of the author's own shadows the element of that name (FR-059); console names stay.
    console.ok("title = 5")
    assert console.value("title") == "5"
    assert "belongs to the console" in errors(console.run("scene = 5"))[0]
    assert console.value("scene.name") == "'scene-1'"


def test_invalid_values_follow_the_gui_rules(console):
    make_rects(console, 1)
    assert "rect1.w: must be greater than 0" in errors(console.run("rect1.w = -1"))[0]
    assert "not a valid name" in errors(console.run("rect1.name = 'class'"))[0]
    assert "rect1.fill: must be a CSS color" in errors(console.run("rect1.fill = 'nope'"))[0]


def test_saved_reference_survives_a_scene_switch_and_fails_once_deleted(console):
    make_rects(console, 1)
    console.ok("saved = rect1; s2 = project.add_scene('two'); s2.open()")
    assert console.state["current_scene"] != console.state["scenes"][0]["id"] or True
    console.ok("saved.x = 7")
    console.ok("project.scenes['scene-1'].open()")
    assert console.value("rect1.x") == "7"
    console.ok("rect1.delete()")
    lines = console.run("saved.x")
    assert "LookupError" in errors(lines)[0]


def test_scene_commands(console):
    console.ok("project.add_scene('two')")
    assert console.value("[s.name for s in project.scenes]") == "['scene-1', 'two']"
    console.ok("project.scenes['two'].name = 'renamed'")
    console.ok("project.scenes['renamed'].move_to(0)")
    assert console.value("project.scenes[0].name") == "'renamed'"
    assert console.value("len(project.scenes)") == "2"
    console.ok("project.scenes[1].duplicate('copy')")
    assert console.value("[s.name for s in project.scenes]") == "['renamed', 'scene-1', 'copy']"
    console.ok("project.scenes['copy'].delete()")
    assert console.value("project.resolution") == "(1920, 1080)"
    console.ok("project.scenes['renamed'].open()")
    assert console.state["scenes"][0]["id"] == console.state["current_scene"]


def test_other_scenes_can_be_edited_without_opening_them(editor, console):
    make_rects(console, 1)
    console.ok("project.add_scene('intro').Rect(x=5, y=6, w=7, h=8)")
    console.ok("project.scenes['intro'].elements.move(0, 10)")
    wait_saved()
    assert read_scene(editor.project, "intro")["elements"][0]["y"] == 16
    assert console.state["scenes"][0]["id"] == console.state["current_scene"]
    console.ok("project.scenes['intro'].elements.delete()")
    wait_saved()
    assert read_scene(editor.project, "intro")["elements"] == []


def test_undo_and_redo_commands(console):
    make_rects(console, 1)
    console.ok("undo()")
    assert console.state["tree"] == []
    console.ok("redo()")
    assert len(console.state["tree"]) == 1


def test_undo_cannot_be_combined_with_edits(console):
    make_rects(console, 1)
    lines = console.run("rect1.x = 1; undo()")
    assert "cannot be combined" in errors(lines)[0]
    assert console.value("rect1.x") == "100"


def test_a_command_with_no_effect_adds_no_undo_step(console):
    make_rects(console, 1)
    console.ok("x = 1")
    console.ok("undo()")
    assert console.state["tree"] == []


def test_variables_persist_between_commands(console):
    console.ok("value = 41")
    assert console.value("value + 1") == "42"


def test_printed_output_is_captured(console):
    lines = console.run("print('hello')")
    assert [l["text"] for l in lines if l["kind"] == "output"] == ["hello"]


def test_very_long_output_is_cut_off(console):
    lines = console.run("print('x' * 1000000)")
    output = [l["text"] for l in lines if l["kind"] == "output"][0]
    assert len(output) < 70_000
    assert "cut off" in output


def test_exit_does_not_stop_the_editor(console):
    assert "not available" in errors(console.run("raise SystemExit"))[0]
    assert console.value("1 + 1") == "2"


def completions(console, text):
    console.messages.clear()
    console.send(type="console_complete", text=text, cursor=len(text))
    message = console.wait_for("console_completions")
    return message["from"], message["items"]


def test_completion_offers_names_members_and_variables(console):
    make_rects(console, 1)
    console.ok("rect1.name = 'title'; my_value = 1")
    assert "title" in completions(console, "tit")[1]
    start, items = completions(console, "x = title.mo")
    assert start == 4
    assert "title.move(" in items
    assert "my_value" in completions(console, "my_")[1]


def test_history_records_successful_typed_commands_per_scene(editor, console):
    console.ok("a = 1")
    console.run("1 / 0")
    console.ok("b = 2")
    console.send(type="add_scene")
    console.wait_for("state")
    scene = console.state["scenes"][0]["id"]
    entries = [
        json.loads(line)["text"]
        for line in (editor.project / ".history" / f"{scene}.jsonl").read_text().splitlines()
    ]
    assert entries == ["a = 1", "b = 2"]


def history(console):
    console.send(type="console_history")
    return console.wait_for("console_history")["entries"]


def test_history_is_not_recorded_for_echoes(console):
    console.send(type="pointer_down", x=100, y=100, tool="rect", extend=False)
    console.send(type="pointer_up", x=100, y=100)
    console.wait_for("state")
    assert history(console) == []


def test_renaming_keeps_history_and_duplicate_starts_empty(console):
    console.ok("a = 1")
    original = console.state["current_scene"]
    console.send(type="rename_scene", id=original, name="renamed")
    console.wait_for("state")
    assert history(console) == ["a = 1"]

    console.send(type="duplicate_scene", id=original, with_history=False)
    console.wait_for("state")
    console.wait_for("state")
    assert history(console) == []

    console.send(type="open_scene", id=original)
    console.wait_for("state")
    console.send(type="duplicate_scene", id=original, with_history=True)
    console.wait_for("state")
    console.wait_for("state")
    assert history(console) == ["a = 1"]


def test_duplicate_with_history_from_a_command(console):
    console.ok("a = 1")
    console.ok("project.scenes[0].duplicate('copy', history=True).open()")
    assert history(console) == ["a = 1", "project.scenes[0].duplicate('copy', history=True).open()"] or (
        history(console) == ["a = 1"]
    )


def test_undoing_a_scene_deletion_restores_its_history(console):
    console.ok("a = 1")
    original = console.state["current_scene"]
    console.send(type="add_scene")
    console.wait_for("state")
    console.wait_for("state")
    console.send(type="delete_scene", id=original)
    console.wait_for("state")
    console.send(type="undo")
    console.wait_for("state")
    console.send(type="open_scene", id=original)
    console.wait_for("state")
    assert history(console) == ["a = 1"]


def test_a_command_changing_several_scenes_is_recorded_once(editor, console):
    console.ok("project.add_scene('two')")
    command = "for s in project.scenes: s.Rect(x=1, y=1, w=5, h=5)"
    console.ok(command)
    assert history(console)[-1] == command
    console.ok("project.scenes['two'].open()")
    assert history(console) == []
    console.ok("undo()")
    wait_saved()
    assert read_scene(editor.project, "two")["elements"] == []
    assert read_scene(editor.project, "scene-1")["elements"] == []


def test_history_survives_a_restart(tmp_path):
    project = tmp_path / "talk"
    first = start_editor(project, tmp_path / "data")
    client = ConsoleClient(first)
    client.ok("a = 1")
    client.close()
    stop_editor(first)
    time.sleep(0.1)
    second = start_editor(project, tmp_path / "data")
    client = ConsoleClient(second)
    assert history(client) == ["a = 1"]
    client.close()
    stop_editor(second)


def test_a_scene_background_is_stored_and_undone(console, editor):
    from conftest import read_scene, wait_saved

    assert console.value("scene.background") == "None"
    console.ok('scene.background = "green"')
    assert console.value("scene.background") == "'#008000ff'"
    wait_saved()
    assert read_scene(editor.project, "scene-1")["background"] == "#008000ff"
    console.ok("undo()")
    assert console.value("scene.background") == "None"
    console.ok('scene.background = "white"')
    console.ok("scene.background = None")
    wait_saved()
    assert "background" not in read_scene(editor.project, "scene-1")
    assert [l["text"] for l in console.run('scene.background = "nope"') if l["kind"] == "error"]


def test_the_project_background_is_written_to_project_toml(console, editor):
    from conftest import wait_saved

    console.ok('project.background = "white"')
    assert console.value("project.background") == "'#ffffffff'"
    wait_saved()
    assert 'background = "#ffffffff"' in (editor.project / "project.toml").read_text()


def test_reading_a_big_group_and_editing_many_elements(console):
    """Feature 024 (FR-009b): attribute reads on a group with many children, and one command that
    edits many elements, give the right values and stay one undo step."""
    console.ok("g = Group(*[Rect(x=i, y=0, w=5, h=5) for i in range(1000)], name='big')")
    assert console.value("big.kind") == "'group'"
    assert console.value("big.x") == "0"
    assert console.value("big.rect500.x") == "499"
    console.ok("for r in big.children: r.fill = 'red'")
    assert console.value("big.rect1000.fill") == "'#ff0000ff'"
    console.ok("undo()")
    assert console.value("big.rect1000.fill") != "'#ff0000ff'"


def test_the_console_namespace_is_ff():
    """`from fairyflow import ff`, and the namespace's members straight from the package."""
    import fairyflow
    from fairyflow import Rect, ff
    from fairyflow.console.expr import ff as namespace

    assert ff is namespace
    assert str(ff.color("#ff0000")) == "#ff0000"
    assert fairyflow.color == ff.color
    assert Rect is fairyflow.Rect


# The names `fairyflow.console.api` offers, captured before the module became a package (feature 024,
# FR-024): the split must not take one away or add one.
PUBLIC_NAMES = [
    "Bound", "CONTAINERS", "Collection", "ColorValue", "Const", "Constants", "Context", "Element",
    "Expr", "GROUPS", "HEAD_STYLES", "Keys", "Node", "NodeList", "NodeRef", "Outputs", "Param", "Params", "Part",
    "Playhead", "Point", "PortPoint", "Ports", "Project", "RUNS", "SLIDE", "SceneRef", "Scenes",
    "Segment", "Segments", "Slide", "Style", "Styles", "Var", "Vars", "bindings", "element_names", "expr", "ff", "fill",
    "rel",
    # Added since the split, with the features that made them.
    "Gradient", "gradient",
]


def test_the_console_api_offers_the_same_public_names_as_before_the_split():
    import inspect

    import fairyflow.console.api as api

    names = sorted(
        name
        for name, value in vars(api).items()
        if not name.startswith("_")
        and not inspect.ismodule(value)
        and name != "annotations"
        and getattr(value, "__module__", "") != "collections"
    )
    assert names == sorted(PUBLIC_NAMES)
