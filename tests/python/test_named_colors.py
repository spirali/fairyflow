"""Project colors from the console (feature 015, US3)."""

import json

from conftest import ConsoleClient, read_scene, start_editor, stop_editor, wait_saved


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


MANIFEST = """schema_version = 8
resolution = [1920, 1080]
scenes = ["a"]

[defaults.text]
color = "accent"

[colors]
accent = "orange"
"""


def open_project(tmp_path):
    project = tmp_path / "talk"
    (project / "scenes").mkdir(parents=True)
    (project / "project.toml").write_text(MANIFEST)
    (project / "scenes" / "a.json").write_text(
        json.dumps({"schema_version": 8, "id": "aaaa", "elements": []})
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
        assert stored[0]["stroke"]["color"] == "accent"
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


def test_a_new_text_keeps_the_name_from_its_default(tmp_path):
    _, editor, console = open_project(tmp_path)
    try:
        console.ok('t = Text("hi", x=0, y=0)')
        assert console.value("t.color") == "'accent'"
    finally:
        console.close()
        stop_editor(editor)
