"""Styles from the console (feature 028)."""

import json

import pytest
from conftest import ConsoleClient, read_scene, start_editor, stop_editor, wait_saved


def stored(editor, console) -> list[dict]:
    """The elements of the project's first scene, as its file holds them."""
    wait_saved()
    name = json.loads(console.value("project.scenes[0].name").replace("'", '"'))
    return read_scene(editor.project, name)["elements"]


def manifest(editor) -> str:
    wait_saved()
    return (editor.project / "project.toml").read_text()


def connector(console) -> None:
    """A line `a` that uses the style `connector`, which sets a green 4 px stroke."""
    console.ok("a = Line(stroke='#00ff00', stroke_width=4)")
    console.ok("project.styles.from_element(a, 'connector')")


# Making and applying styles (US1).


def test_a_style_made_from_an_element_holds_what_was_set_on_it(editor, console):
    console.ok("a = Line(stroke='#00ff00', stroke_width=4)")
    before = console.value("(a.stroke, a.dash, a.end_head)")
    console.ok("project.styles.from_element(a, 'connector')")
    assert console.value("(a.style, a.overrides)") == "('connector', {})"
    assert console.value("(a.stroke, a.dash, a.end_head)") == before
    table = manifest(editor).split("[styles.connector]")[1].split("[")[0]
    keys = [line.split("=")[0].strip() for line in table.splitlines() if "=" in line]
    assert keys == ["stroke_color", "stroke_width"]
    console.ok("undo()")
    assert console.value("(a.style, 'connector' in project.styles)") == "(None, False)"
    assert console.value("sorted(a.overrides)") == "['stroke_color', 'stroke_width']"


def test_new_elements_follow_the_style_they_name(console):
    connector(console)
    console.ok("b = Line(style='connector')")
    assert console.value("(b.style, b.overrides, b.stroke_width)") == "('connector', {}, 4)"
    console.ok("c = Line(style='connector', stroke_width=9)")
    assert console.value("(c.overrides, c.stroke_width)") == "({'stroke_width': 9}, 9)"


def test_an_arrow_stays_an_arrow_under_another_style(editor, console):
    connector(console)
    console.ok("b = Arrow((0, 0), (300, 0), style='connector')")
    assert console.value("(b.style, b.overrides, b.stroke_width)") == "('connector', {}, 4)"
    assert console.value("b.end_head") != "None"
    assert stored(editor, console)[1]["arrow"] is True
    console.ok("b.style = None")
    assert console.value("(b.style, b.stroke_width)") == "(None, 2)"
    assert console.value("b.end_head") != "None"


@pytest.mark.parametrize("make", ["Rect(", "Text('x', ", "Line("])
def test_an_unknown_style_is_refused(console, make):
    lines = console.errors(f"{make}style='crad')")
    assert 'no style "crad"' in lines[0]
    assert console.value("len(scene.elements)") == "0"


def test_the_style_is_set_on_one_element_or_a_selection(console):
    connector(console)
    console.ok("b = Line(stroke_width=7); c = Line()")
    console.ok("scene.pick('path2', 'path3').style = 'connector'")
    assert console.value("(b.style, c.style)") == "('connector', 'connector')"
    assert console.value("(b.stroke_width, c.stroke_width)") == "(7, 4)"
    console.ok("undo()")
    assert console.value("(b.style, c.style)") == "(None, None)"


def test_a_style_cannot_be_keyed_or_bound(console):
    connector(console)
    # An expression is bound by assigning it.
    for command in ("a.key(style='connector')", "a.style = rel(0.5)"):
        assert "style" in console.errors(command)[0], command
    assert console.errors("project.constants.x = 1")


def test_images_and_groups_have_no_style(console):
    console.ok("g = Group(name='g')")
    assert "have no style" in console.errors("g.style = 'shape'")[0]


# Changing styles (US2).


def test_a_change_reaches_every_user_in_every_scene_in_one_step(console):
    connector(console)
    console.ok("b = Line(style='connector', stroke_width=6)")
    console.ok("other = project.add_scene('other'); c = other.Line(style='connector')")
    console.ok("project.styles.connector.stroke_width = 3")
    assert console.value("(a.stroke_width, b.stroke_width, c.stroke_width)") == "(3, 6, 3)"
    console.ok("undo()")
    assert console.value("(a.stroke_width, b.stroke_width, c.stroke_width)") == "(4, 6, 4)"


def test_a_style_based_on_another_follows_it(console):
    connector(console)
    console.ok("project.styles.new('optional', base='connector', dash=[12, 6])")
    console.ok("b = Line(style='optional')")
    console.ok("project.styles.connector.stroke_width = 8")
    assert console.value("(b.stroke_width, b.dash)") == "(8, [12, 6])"
    assert console.value("project.styles.optional.chain") == "['optional', 'connector']"
    assert console.value("project.styles.optional.stroke_width") == "None"
    lines = console.errors("project.styles.connector.base = 'optional'")
    assert "is a cycle" in lines[0]
    assert console.value("project.styles.connector.base") == "None"
    assert "built-in" in console.errors("project.styles.line.base = 'connector'")[0]


def test_setting_clearing_and_naming_constants(editor, console):
    connector(console)
    style = "project.styles.connector"
    console.ok(f"del {style}.stroke_width")
    assert console.value(f"({style}.stroke_width, a.stroke_width)") == "(None, 2)"
    console.ok(f"{style}.dash = [4, 2]; {style}.dash_offset = 1")
    assert console.value("(a.dash, a.dash_offset)") == "([4, 2], 1)"
    assert "must be 0 or more" in console.errors(f"{style}.stroke_width = -1")[0]
    assert "thik" in console.errors(f"{style}.stroke_width = 'thik'")[0]
    assert console.errors(f"{style}.colour = 'red'")
    # A text property is never read as a constant's name.
    console.ok("project.styles.text.font = 'heading'")
    assert console.value("project.styles.text.font") == "'heading'"


def test_a_change_that_changes_nothing_is_no_undo_step(console):
    connector(console)
    console.ok("project.styles.connector.stroke_width = 4")
    console.ok("undo()")
    assert console.value("'connector' in project.styles") == "False"


def test_updating_a_style_moves_the_overrides_into_it(console):
    connector(console)
    console.ok("b = Line(style='connector'); a.stroke_width = 12")
    console.ok("project.styles.connector.update_from(a)")
    assert console.value("(a.overrides, b.stroke_width)") == "({}, 12)"
    console.ok("undo()")
    assert console.value("(a.overrides, b.stroke_width)") == "({'stroke_width': 12}, 4)"
    console.ok("c = Line()")
    assert 'uses style "line"' in console.errors("project.styles.connector.update_from(c)")[0]


def test_renaming_keeps_users_and_dependants_linked(console):
    connector(console)
    console.ok("project.styles.new('optional', base='connector')")
    console.ok("project.styles.connector.rename('link')")
    assert console.value("(a.style, project.styles.optional.base)") == "('link', 'link')"
    assert console.value("list(project.styles)[-2:]") == "['link', 'optional']"
    assert "built-in" in console.errors("project.styles.line.rename('wire')")[0]
    assert console.errors("project.styles.link.rename('optional')")


def test_deleting_a_style_changes_nothing_on_screen(console):
    connector(console)
    console.ok("project.styles.new('optional', base='connector', dash=[12, 6])")
    console.ok("b = Line(style='optional')")
    look = "(a.stroke, a.dash, b.stroke, b.dash)"
    before = console.value(look)
    console.ok("del project.styles.connector")
    assert console.value(look) == before
    assert console.value("(a.style, sorted(a.overrides))") == (
        "(None, ['stroke_color', 'stroke_width'])"
    )
    assert console.value("project.styles.optional.base") == "None"
    assert console.value("project.styles.optional.stroke_width") == "4"
    console.ok("undo()")
    assert console.value("(a.style, project.styles.optional.base)") == (
        "('connector', 'connector')"
    )
    assert "built-in" in console.errors("del project.styles.arrow")[0]


def test_a_built_in_style_changes_the_elements_without_a_style(console):
    console.ok("r = Rect(); t = Text('hi'); w = Line(); w2 = Arrow((0, 0), (200, 0))")
    console.ok(
        "project.styles.shape.corner_radius = 12\n"
        "project.styles.text.size = 80\n"
        "project.styles.line.stroke_width = 5\n"
        "project.styles.arrow.end_head = 'dot'"
    )
    assert console.value("(r.corner_radius, t.size, w.stroke_width)") == "(12, 80, 5)"
    assert "dot" in console.value("w2.end_head")
    console.ok("n = Rect()")
    assert console.value("(n.corner_radius, n.overrides)") == "(12, {})"


# Own values and resets (US3).


def test_inherit_clears_what_is_set_on_an_element(console):
    connector(console)
    console.ok("a.stroke_width = 9; a.line_cap = 'round'")
    assert console.value("sorted(a.overrides)") == "['line_cap', 'stroke_width']"
    console.ok("a.inherit('stroke_width')")
    assert console.value("(a.overrides, a.stroke_width)") == "({'line_cap': 'round'}, 4)"
    console.ok("a.inherit()")
    assert console.value("(a.overrides, a.line_cap)") == "({}, 'flat')"
    console.ok("undo()")
    assert console.value("a.overrides") == "{'line_cap': 'round'}"


def test_inherit_on_a_selection_is_one_step(console):
    console.ok("a = Line(stroke_width=9); b = Line(stroke_width=11)")
    console.ok("scene.pick('path1', 'path2').inherit()")
    assert console.value("(a.stroke_width, b.stroke_width)") == "(2, 2)"
    console.ok("undo()")
    assert console.value("(a.stroke_width, b.stroke_width)") == "(9, 11)"


def test_inherit_refuses_a_keyed_member(console):
    console.ok("a = Line(stroke_width=9); a.key(stroke_width=3, at=1)")
    lines = console.errors("a.inherit('stroke_width')")
    assert "stroke_width is keyed; remove its keys first" in lines[0]
    assert console.errors("a.inherit('x')")


def test_overrides_are_read_only(console):
    console.ok("a = Line(stroke_width=9)")
    assert console.errors("a.overrides = {}")


# Constants (US5).


MANIFEST = """schema_version = 9
resolution = [1920, 1080]
scenes = ["a"]

[constants]
accent = { color = "#f5a623" }
thick = 6
dashed = { dash = [12, 6] }
corner = { point = [100, 200] }
title = "#f5a623"

[styles.connector]
stroke_color = "accent"
stroke_width = "thick"
dash = "dashed"
"""


@pytest.fixture
def constants(tmp_path):
    project = tmp_path / "talk"
    (project / "scenes").mkdir(parents=True)
    (project / "project.toml").write_text(MANIFEST)
    (project / "scenes" / "a.json").write_text(
        json.dumps({"schema_version": 9, "id": "aaaa", "elements": []})
    )
    editor = start_editor(project)
    client = ConsoleClient(editor)
    yield client
    client.close()
    stop_editor(editor)


def test_constants_read_as_the_console_values_of_their_types(constants):
    console = constants
    console.ok("c = project.constants")
    # The same kind of value as `ff2.color()`, written as files write colors.
    assert console.value("type(c.accent) is type(ff2.color('red'))") == "True"
    assert console.value("c.accent") == "'#f5a623ff'"
    assert console.value("(c.thick, c.dashed, c.corner, c.title)") == (
        "(6, [12, 6], Point(100, 200), '#f5a623')"
    )


def test_a_style_uses_constants(constants):
    console = constants
    console.ok("a = Line(style='connector')")
    assert console.value("(a.stroke, a.dash)") == "(('accent', 6), [12, 6])"
    assert console.value("project.styles.connector.stroke_width") == "'thick'"
    # A text constant is no color.
    lines = console.errors("project.styles.connector.stroke_color = 'title'")
    assert '{ color = "…" }' in lines[0]
