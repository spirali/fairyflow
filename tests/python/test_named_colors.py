"""Color constants from the console (feature 015, US3; feature 028)."""

import json

from conftest import ConsoleClient, read_scene, start_editor, stop_editor, wait_saved

errors = ConsoleClient.error_texts


MANIFEST = """schema_version = 9
resolution = [1920, 1080]
scenes = ["a"]

[constants]
accent = { color = "orange" }

[styles.text]
color = "accent"
"""


def open_project(tmp_path):
    project = tmp_path / "talk"
    (project / "scenes").mkdir(parents=True)
    (project / "project.toml").write_text(MANIFEST)
    (project / "scenes" / "a.json").write_text(
        json.dumps({"schema_version": 9, "id": "aaaa", "elements": []})
    )
    editor = start_editor(project)
    return project, editor, ConsoleClient(editor)


def test_a_color_name_is_accepted_wherever_a_color_is(tmp_path):
    project, editor, console = open_project(tmp_path)
    try:
        console.ok('r = Rect(x=0, y=0, fill="accent")')
        assert console.value("r.fill") == "'accent'"
        console.ok('r.stroke = ("accent", 2)')
        console.ok('t = Text("a <text color=\'accent\'>b</text>", x=0, y=200)')
        console.ok('t.color = "accent"')
        console.ok('r.key(fill="accent")')
        wait_saved()
        stored = read_scene(project, "a")["elements"]
        assert stored[0]["fill"] == "accent"
        assert stored[0]["stroke_color"] == "accent"
        assert stored[1]["color"] == "accent"
    finally:
        console.close()
        stop_editor(editor)


def test_an_undefined_name_is_refused_and_changes_nothing(tmp_path):
    _, editor, console = open_project(tmp_path)
    try:
        console.ok('r = Rect(x=0, y=0, fill="accent")')
        lines = console.run('r.fill = "nosuch"')
        assert "nosuch" in errors(lines)[0] and "rect1.fill" in errors(lines)[0]
        assert console.value("r.fill") == "'accent'"
        assert errors(console.run('Text("<text color=\'nosuch\'>x</text>")'))
    finally:
        console.close()
        stop_editor(editor)


def test_a_new_text_shows_the_name_from_its_style(tmp_path):
    _, editor, console = open_project(tmp_path)
    try:
        console.ok('t = Text("hi", x=0, y=0)')
        assert console.value("t.color") == "'accent'"
    finally:
        console.close()
        stop_editor(editor)
