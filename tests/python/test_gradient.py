"""Gradient fills from the console (feature 033): `gradient()`, where it is accepted and refused,
reading it back, constants in stops, keys, styles."""

import json
import time

import pytest

from conftest import ConsoleClient, read_scene, start_editor, stop_editor, wait_saved

MANIFEST = """schema_version = 9
resolution = [1920, 1080]
scenes = ["a"]

[constants]
accent = { color = "#ff8000" }
"""


@pytest.fixture
def project(tmp_path):
    """A project with the color constant `accent`, its folder and its console."""
    folder = tmp_path / "talk"
    (folder / "scenes").mkdir(parents=True)
    (folder / "project.toml").write_text(MANIFEST)
    (folder / "scenes" / "a.json").write_text(
        json.dumps({"schema_version": 9, "id": "aaaa", "elements": []})
    )
    editor = start_editor(folder)
    client = ConsoleClient(editor)
    yield folder, client
    client.close()
    stop_editor(editor)


@pytest.mark.parametrize(
    "call, message",
    [
        ("gradient('red', (1, 'blue'))",
         "TypeError: gradient(): give all stops as colors or all as (position, color) pairs"),
        ("gradient()", "ValueError: gradient(): needs at least one stop"),
        ("gradient((0, 'red'), (1.5, 'blue'))",
         "ValueError: gradient(): stop 2 position must be from 0 to 1, got 1.5"),
        ("gradient((0.8, 'red'), (0.6, 'blue'))",
         "ValueError: gradient(): stop positions must not decrease (0.6 after 0.8)"),
        ("gradient('blu', 'red')", "ValueError: gradient(): stop 1 color: not a color or constant: 'blu'"),
        ("gradient('red', angle='up')", "TypeError: gradient(): angle: expected a number, got 'up'"),
        ("gradient(('brand', 0.2), (1, 'white'))", "TypeError: gradient(): stop 1: pairs are (position, color)"),
    ],
)
def test_gradient_checks_its_stops_when_called(console, call, message):
    assert any(message in line for line in console.errors(call))


def test_the_echo_form_is_the_repr(console):
    assert console.value("gradient('tomato', 'gold', angle=90)") == "gradient(\"tomato\", \"gold\", angle=90)"
    assert console.value("gradient('navy', 'teal', 'white')") == "gradient(\"navy\", \"teal\", \"white\")"
    explicit = "gradient((0, 'black'), (0.3, 'black'), (0.3, 'white'), (1, 'white'), angle=22.5)"
    assert console.value(explicit) == (
        "gradient((0, \"black\"), (0.3, \"black\"), (0.3, \"white\"), (1, \"white\"), angle=22.5)"
    )
    assert console.value("gradient('red').stops") == "((0, 'red'),)"


def test_a_fill_takes_a_gradient_reads_it_back_and_undoes_in_one_step(console):
    console.ok("r = Rect(x=0, y=0, fill='#3fa34d')")
    console.ok("r.fill = gradient('tomato', 'gold', angle=90)")
    assert console.value("r.fill == gradient('tomato', 'gold', angle=90)") == "True"
    assert console.value("type(r.fill).__name__") == "'Gradient'"
    console.ok("undo()")
    assert console.value("r.fill") == "'#3fa34dff'"
    console.ok("r.fill = gradient('red', 'blue')")
    console.ok("r.fill = 'red'")
    assert console.value("r.fill") == "'#ff0000ff'"
    console.ok("e = Ellipse(x=0, y=0, fill=gradient((0, 'red'), (0.3, 'blue'), (1, 'white')))")
    assert console.value("e.fill.stops[1]") == "(0.3, '#0000ffff')"


@pytest.mark.parametrize(
    "command, message",
    [
        ("r.stroke_color = gradient('red', 'blue')", "rect1.stroke_color: expected a color, not a gradient"),
        ("r.stroke = (gradient('red', 'blue'), 2)", "rect1.stroke_color: expected a color, not a gradient"),
        ("t.color = gradient('red', 'blue')", "text1.color: expected a color, not a gradient"),
        ("project.background = gradient('red', 'blue')", "project.background: expected a color, not a gradient"),
        ("scene.background = gradient('red', 'blue')", "scene.background: expected a color, not a gradient"),
        ("Rect(stroke=gradient('red', 'blue'))", "Rect(): stroke: expected a color, not a gradient"),
    ],
)
def test_other_colors_refuse_a_gradient(console, command, message):
    console.ok("r = Rect(x=0, y=0, name='r')\nt = Text('hi', x=0, y=300, name='t')")
    before = console.value("(r._data(), t._data(), project.background, scene.background)")
    assert any(message in line for line in console.errors(command))
    assert console.value("(r._data(), t._data(), project.background, scene.background)") == before


def test_a_bound_fill_takes_a_gradient_as_it_takes_a_color_but_refuses_keys(console):
    """Assigning replaces the binding, as a color does; keying a bound fill is refused."""
    console.ok("a = Rect(x=0, y=0, fill='red', name='a')\nb = Rect(x=0, y=200, name='b')")
    console.ok("b.fill = expr('a.fill')")
    assert any(
        "unbind it first" in line for line in console.errors("b.key(fill=gradient('red', 'blue'), at=0)")
    )
    console.ok("b.fill = gradient('red', 'blue')")
    assert console.value("b._ctx.doc.definition(b._scene, b._id, 'fill')[0]") == "'const'"


def swatch_fill(console: ConsoleClient, element: str) -> str:
    """The fill the tree shows for `element`, resolved by the server."""
    deadline = time.monotonic() + 5
    while True:
        for message in reversed(console.messages):
            if message["type"] == "swatches" and element in message["swatches"]:
                return message["swatches"][element]
        if time.monotonic() > deadline:
            raise TimeoutError("no swatches")
        try:
            console._next(0.2)
        except TimeoutError:
            pass


def test_a_stop_naming_a_constant_follows_the_constant(project):
    folder, console = project
    console.ok("r = Rect(x=0, y=0, fill=gradient('accent', 'white'))")
    assert swatch_fill(console, "rect1")["fill"] == "#ff8000"
    console.messages.clear()
    (folder / "project.toml").write_text(MANIFEST.replace("#ff8000", "#0000ff"))
    deadline = time.monotonic() + 5
    while swatch_fill(console, "rect1")["fill"] != "#0000ff":
        assert time.monotonic() < deadline, "the stop did not follow its constant"
        console.messages.clear()
    assert console.value("r.fill.stops[0]") == "(0, 'accent')"


def test_back_to_solid_leaves_no_gradient_in_the_file(project):
    folder, console = project
    console.ok("r = Rect(x=0, y=0, fill=gradient('red', 'blue'))")
    wait_saved()
    assert "linear" in json.dumps(read_scene(folder, "a"))
    console.ok("r.fill = 'red'")
    wait_saved()
    assert "linear" not in json.dumps(read_scene(folder, "a"))


def test_duplicate_and_paste_keep_the_gradient(project):
    _, console = project
    console.ok("r = Rect(x=0, y=0, fill=gradient((0, 'accent'), (0.3, 'red'), (1, 'white'), angle=45))")
    console.ok("d = r.duplicate()")
    assert console.value("d.fill == r.fill") == "True"
    console.ok("r.copy()")
    console.ok("p = paste()")
    assert console.value("p[0].fill == r.fill") == "True"
    assert console.value("p[0].fill.stops[0]") == "(0, 'accent')"


def test_panel_fill_edits_are_one_undo_step_each(console):
    console.ok("r = Rect(x=0, y=0, fill='#3fa34d')")
    outcome = console.panel_edit(["rect1"], {"type": "set", "member": "fill", "value": {"mode": "gradient"}})
    assert outcome["type"] == "property_applied", outcome
    assert console.value("r.fill") == 'gradient("#3fa34dff", "#9fd1a6ff")'
    edit = {"gradient": {"angle": 90, "stops": [[0, "#3fa34d"], [0.4, "red"], [1, "white"]]}}
    console.panel_edit(["rect1"], {"type": "set", "member": "fill", "value": edit})
    assert console.value("r.fill.angle") == "90"
    console.ok("undo()")
    assert console.value("r.fill") == 'gradient("#3fa34dff", "#9fd1a6ff")'
    console.ok("undo()")
    assert console.value("r.fill") == "'#3fa34dff'"


def test_a_solid_key_blends_into_a_gradient_key(console):
    console.ok(
        "r = Rect(x=0, y=0, fill='blue')\n"
        "r.key(fill='blue', at=0, ease='linear')\n"
        "r.key(fill=gradient('blue', 'white', angle=90), at=1, ease='linear')"
    )
    console.ok("playhead.time = 0.5")
    assert console.value("type(r.fill).__name__") == "'Gradient'"
    assert console.value("r.fill.angle") == "90"
    assert console.value("r.fill.stops[0]") == "(0, '#0000ffff')"
    # Setting a gradient there edits the keys through the animated-edit path, as a color does.
    console.ok("r.fill = gradient('red', 'blue', angle=90)")
    assert console.value("len(r.keys('fill'))") == "2"
    assert console.value("Gradient.from_json(r.keys('fill')[0][2]) == gradient('red', 'blue', angle=90)") == "True"


def test_an_animated_gradient_fill_cannot_be_unset(console):
    console.ok("r = Rect(x=0, y=0)\nr.key(fill=gradient('red', 'blue'), at=0)")
    assert any("fill is animated; clear its keys first" in line for line in console.errors("r.fill = None"))


def test_the_built_in_shape_style_takes_a_gradient(console):
    console.ok("project.styles.shape.fill = gradient('navy', 'teal', angle=135)")
    assert console.value("project.styles.shape.fill == gradient('navy', 'teal', angle=135)") == "True"
    console.ok("r = Rect()")
    assert console.value("r.fill == gradient('navy', 'teal', angle=135)") == "True"
    console.ok("project.styles.shape.fill = gradient('red', 'blue')")
    assert console.value("r.fill == gradient('red', 'blue')") == "True"
    console.ok("undo()")
    assert console.value("r.fill == gradient('navy', 'teal', angle=135)") == "True"


def test_a_named_style_with_a_gradient_and_an_own_fill_over_it(console):
    console.ok("project.styles.new('hero', fill=gradient('gold', 'white'))")
    console.ok("a = Rect(style='hero')\nb = Rect(style='hero', fill='red')")
    assert console.value("a.fill == gradient('gold', 'white')") == "True"
    # An element's own fill wins over its style's gradient.
    assert console.value("b.fill") == "'#ff0000ff'"
    assert any(
        "project.styles.hero.stroke_color: expected a color, not a gradient" in line
        for line in console.errors("project.styles.hero.stroke_color = gradient('red', 'blue')")
    )


def test_a_styles_view_fill_edit_is_one_undo_step(console):
    console.ok("project.styles.new('hero', fill='#3fa34d')")
    hero = {"type": "style", "name": "hero"}
    fill = {"type": "set", "member": "fill", "value": {"mode": "gradient"}}
    assert console.panel_edit([], fill, target=hero)["type"] == "property_applied"
    assert console.value("project.styles.hero.fill") == 'gradient("#3fa34dff", "#9fd1a6ff")'
    console.ok("undo()")
    assert console.value("project.styles.hero.fill") == "'#3fa34dff'"
