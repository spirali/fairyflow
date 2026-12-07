"""Text and code appearance follows their styles unless set on the element (feature 028)."""

import json

from conftest import ConsoleClient, read_scene, start_editor, stop_editor, wait_saved

errors = ConsoleClient.error_texts


MANIFEST = """schema_version = 9
resolution = [1920, 1080]
scenes = ["a"]

[styles.text]
font = "DejaVu Sans"
weight = {weight}
italic = true

[styles.code]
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
        scene.write_text(json.dumps({"schema_version": 9, "id": "aaaa", "elements": []}))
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


def test_new_text_and_code_take_every_member_from_their_styles(tmp_path):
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
        # Without a color in its styles, code takes its theme's foreground.
        assert client.value("c.color") == "'#323232ff'"
    finally:
        client.close()
        stop_editor(editor)


def test_changing_a_style_restyles_what_does_not_set_it(tmp_path):
    project = make_project(tmp_path, 300)
    run_in(project, 'Text("first", x=0, y=0, name="first")')
    before = read_scene(project, "a")["elements"][0]
    make_project(tmp_path, 700)
    editor = start_editor(project)
    client = ConsoleClient(editor)
    try:
        assert client.value("first.weight") == "700"
        wait_saved()
    finally:
        client.close()
        stop_editor(editor)
    assert read_scene(project, "a")["elements"][0] == before, "the scene file is unchanged"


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
    assert "color: a value is needed" in errors(console.run("t.color = None"))[0]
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


def test_constructors_set_the_look_on_the_element(console):
    console.ok('t = Text("Results", size=72, weight="bold", italic=True, color="red", font="DejaVu Serif")')
    assert console.value("t.size") == "72"
    assert console.value("t.weight") == "700"
    assert console.value("t.italic") == "True"
    assert console.value("t.color") == "'#ff0000ff'"
    assert console.value("t.font") == "'DejaVu Serif'"
    console.ok('c = Code("x = 1", language="python", weight=700, italic=True, color="#336699")')
    assert console.value("c.weight") == "700"
    assert console.value("c.italic") == "True"
    assert console.value("c.color") == "'#336699ff'"
    console.ok('m = Math("x^2", size=90, color="blue")')
    assert console.value("m.size") == "90"
    assert console.value("m.color") == "'#0000ffff'"


def test_constructor_looks_are_checked_before_anything_is_made(console):
    for command in (
        'Text("a", size=0)',
        'Text("a", weight=5000)',
        'Text("a", italic="yes")',
        'Text("a", color=12)',
        'Code("a", weight="heavy")',
        'Math("x", size=-1)',
    ):
        found = errors(console.run(command))
        assert found and (command.split("(")[0] + "():") in found[0], (command, found)
    assert console.value("len(scene.elements)") == "0"


def test_a_constructor_look_is_one_undo_step_with_the_element(console):
    console.ok('Text("a", size=72, name="t")')
    console.ok("undo()")
    assert console.value("len(scene.elements)") == "0"
