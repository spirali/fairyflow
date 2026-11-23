"""Text and code styles are explicit and copied from the defaults once (feature 015, US1)."""

import json

from conftest import ConsoleClient, read_scene, start_editor, stop_editor, wait_saved


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


MANIFEST = """schema_version = 8
resolution = [1920, 1080]
scenes = ["a"]

[defaults.text]
font = "DejaVu Sans"
weight = {weight}
italic = true

[defaults.code]
font = "DejaVu Sans Mono"
size = 20
theme = "InspiredGitHub"
"""


def make_project(tmp_path, weight):
    project = tmp_path / "talk"
    (project / "scenes").mkdir(parents=True, exist_ok=True)
    (project / "project.toml").write_text(MANIFEST.format(weight=weight))
    scene = project / "scenes" / "a.json"
    if not scene.exists():
        scene.write_text(json.dumps({"schema_version": 8, "id": "aaaa", "elements": []}))
    return project


def run_in(project, *commands):
    """Starts an editor on `project`, runs `commands` and returns the client's values."""
    editor = start_editor(project)
    client = ConsoleClient(editor)
    try:
        for command in commands:
            client.ok(command)
        wait_saved()
    finally:
        client.close()
        stop_editor(editor)


def test_new_text_and_code_copy_every_style_member_from_the_defaults(tmp_path):
    project = make_project(tmp_path, 300)
    editor = start_editor(project)
    client = ConsoleClient(editor)
    try:
        client.ok('t = Text("hi", x=0, y=0)')
        assert client.value("t.font") == "'DejaVu Sans'"
        assert client.value("t.size") == "48"
        assert client.value("t.weight") == "300"
        assert client.value("t.italic") == "True"
        assert client.value("t.color") == "'#ffffffff'"
        client.ok('c = Code("x = 1", language="python", x=0, y=200)')
        assert client.value("c.font") == "'DejaVu Sans Mono'"
        assert client.value("c.size") == "20"
        assert client.value("c.weight") == "400"
        assert client.value("c.italic") == "False"
        assert client.value("c.theme") == "'InspiredGitHub'"
        # Without a configured color, code takes its theme's foreground.
        assert client.value("c.color") == "'#323232ff'"
    finally:
        client.close()
        stop_editor(editor)


def test_changing_the_defaults_never_restyles_existing_elements(tmp_path):
    project = make_project(tmp_path, 300)
    run_in(project, 'Text("first", x=0, y=0, name="first")')
    before = read_scene(project, "a")["elements"][0]
    make_project(tmp_path, 700)
    run_in(project, 'Text("second", x=0, y=100, name="second")')
    first, second = read_scene(project, "a")["elements"]
    assert first == before, "the existing text is unchanged (SC-002)"
    assert (first["weight"], second["weight"]) == (300, 700)


def test_style_members_are_one_undo_step_each(console):
    console.ok('t = Text("hi", x=0, y=0)')
    console.ok("t.weight = 800")
    assert console.value("t.weight") == "800"
    console.ok('t.weight = "bold"')
    assert console.value("t.weight") == "700"
    console.ok('t.weight = "normal"')
    assert console.value("t.weight") == "400"
    console.ok("t.italic = True")
    assert console.value("t.italic") == "True"
    console.ok("undo()")
    assert console.value("t.italic") == "False"
    console.ok('c = Code("x", x=0, y=200)')
    console.ok("c.italic = True")
    console.ok("c.weight = 600")
    console.ok('c.color = "#ff0000"')
    assert (console.value("c.italic"), console.value("c.weight")) == ("True", "600")
    assert console.value("c.color") == "'#ff0000ff'"


def test_invalid_weights_and_italics_are_refused(console):
    console.ok('t = Text("hi", x=0, y=0)')
    for value in ["0", "1001", '"heavy"', "4.5", "True"]:
        assert errors(console.run(f"t.weight = {value}")), value
    assert errors(console.run('t.italic = "yes"'))
    assert console.value("t.weight") == "400"


def test_none_is_refused_for_every_style_member(console):
    console.ok('t = Text("hi", x=0, y=0)')
    console.ok('c = Code("x", x=0, y=200)')
    before = console.value("t.color")
    for member in ["t.color", "t.font", "t.size", "t.weight", "t.italic", "c.theme", "c.color"]:
        lines = console.run(f"{member} = None")
        assert errors(lines), member
    assert "a text needs a color" in errors(console.run("t.color = None"))[0]
    assert console.value("t.color") == before


def test_a_selection_sets_every_text(console):
    console.ok('a = Text("a", x=0, y=0); b = Text("b", x=0, y=100)')
    console.ok("Collection([a, b]).select()")
    console.ok("sel.weight = 700")
    assert (console.value("a.weight"), console.value("b.weight")) == ("700", "700")


def test_a_span_still_overrides_the_element_style(console):
    console.ok("""t = Text("<text weight='300'>ab</text>", x=0, y=0)""")
    console.ok('u = Text("ab", x=0, y=100, name="u")')
    console.ok("u.weight = 300")
    console.ok("t.weight = 900")
    assert console.value("t.w") == console.value("u.w"), "the span keeps weight 300"
