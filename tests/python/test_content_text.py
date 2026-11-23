"""Text elements from the console (User Story 1)."""

import json

from conftest import ConsoleClient, read_scene, start_editor, stop_editor, wait_saved


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


def settle(client):
    """Reads messages until the frame for the latest change has been rendered."""
    client.wait_for("geometry", timeout=5)


def test_two_lines_are_broken_where_the_author_broke_them(console):
    console.ok('t = Text("first\\nsecond", x=100, y=100, name="note")')
    one = console.value('Text("first", x=0, y=0).h')
    two = console.value("note.h")
    assert float(two) == 2 * float(one)


def test_a_styled_part_is_stored_in_the_markup(console, editor):
    console.ok("""Text("a <text color='red' font='monospace'>b</text> c", x=10, y=20)""")
    wait_saved()
    stored = read_scene(editor.project, "scene-1")["elements"][0]
    assert stored["kind"] == "text"
    assert stored["markup"] == "a <text color='red' font='monospace'>b</text> c"
    assert (stored["x"], stored["y"]) == (10, 20)


def test_a_tag_matches_the_position_of_its_word(console):
    console.ok('t = Text("hello «who:world» end", x=100, y=200)')
    assert float(console.value("t.tag('who').x")) > 100
    right = float(console.value("t.tag('who').right"))
    assert float(console.value("t.tag('who').left")) < right < float(console.value("t.right"))
    word = float(console.value("t.tag('who').w"))
    console.ok('w = Text("world", x=0, y=0)')
    assert abs(word - float(console.value("w.w"))) < 1.0


def test_a_tag_has_a_baseline_inside_its_box(console):
    console.ok('t = Text("«a:word»", x=0, y=100)')
    baseline = float(console.value("t.tag('a').baseline"))
    assert 100 < baseline < 100 + float(console.value("t.h"))


def test_invalid_markup_says_where_and_changes_nothing(console):
    console.ok('t = Text("good", x=0, y=0)')
    lines = console.run('t.markup = "bad < here"')
    assert errors(lines)
    assert console.value("t.markup") == "'good'"


def test_invalid_markup_is_refused_at_creation(console):
    assert errors(console.run('Text("«nope")'))
    assert console.state["tree"] == []


def test_default_size_comes_from_the_project(tmp_path):
    project = tmp_path / "talk"
    (project / "scenes").mkdir(parents=True)
    (project / "project.toml").write_text(
        'schema_version = 8\nresolution = [1920, 1080]\nscenes = ["a"]\n\n[defaults.text]\nsize = 100\n'
    )
    (project / "scenes" / "a.json").write_text(
        json.dumps({"schema_version": 8, "id": "aaaa", "elements": []})
    )
    editor = start_editor(project)
    client = ConsoleClient(editor)
    try:
        client.ok('t = Text("x", x=0, y=0)')
        assert float(client.value("t.h")) > 100
    finally:
        client.close()
        stop_editor(editor)


def test_a_missing_font_warns_once(console):
    console.send(type="viewport", width=960, height=540, dpr=1)
    console.wait_for("geometry")
    console.ok("""Text("<text font='NoSuchFont'>a</text>", x=0, y=0)""")
    console.wait_for_notice("NoSuchFont")
    console.ok("""Text("<text font='NoSuchFont'>b</text>", x=0, y=100)""")
    console.ok("Rect()")
    assert sum("NoSuchFont" in text for text in console.notices) == 1


def test_an_empty_text_has_no_size(console):
    console.ok('t = Text("", x=50, y=60)')
    assert console.value("t.w") == "0"
    assert console.value("t.h") == "0"


def test_a_member_of_another_kind_is_refused(console):
    console.ok('t = Text("a", x=0, y=0)')
    assert errors(console.run("t.fill"))


def test_a_base_style_is_stored_and_resizes_the_text(console, editor):
    console.ok('t = Text("Hello", x=10, y=20)')
    small = float(console.value("t.h"))
    console.ok('t.color = "red"')
    console.ok("t.size = 120")
    console.ok('t.font = "DejaVu Sans Mono"')
    assert float(console.value("t.h")) > small
    assert console.value("t.color") == "'#ff0000ff'"
    wait_saved()
    stored = read_scene(editor.project, "scene-1")["elements"][0]
    assert (stored["color"], stored["size"], stored["font"]) == ("#ff0000ff", 120, "DejaVu Sans Mono")
    assert stored["markup"] == "Hello"
    # Every text keeps a concrete style (feature 015): None is refused.
    assert errors(console.run("t.size = None"))
    console.ok("t.size = 48")
    console.ok('t.font = "sans-serif"')
    assert float(console.value("t.h")) == small
    assert errors(console.run('t.color = "nope"'))
    assert errors(console.run("t.size = -1"))


def test_rich_is_on_for_text_by_default_and_is_stored_only_when_off(console, editor):
    console.ok('t = Text("a <text weight=\'bold\'>b</text>")')
    assert console.value("t.rich") == "True"
    console.ok("t.rich = False")
    assert console.value("t.rich") == "False"
    wait_saved()
    assert read_scene(editor.project, "scene-1")["elements"][0]["rich"] is False
    console.ok("undo()")
    assert console.value("t.rich") == "True"
    wait_saved()
    assert "rich" not in read_scene(editor.project, "scene-1")["elements"][0]


def test_a_text_that_is_not_rich_keeps_spans_as_words_and_a_bad_value_is_refused(console):
    console.ok('t = Text("good", x=0, y=0)')
    assert errors(console.run("t.rich = 1"))
    assert errors(console.run('t.markup = "a <text size=\'9\'>b"'))
    console.ok("t.rich = False")
    console.ok('t.markup = "a <text size=\'9\'>b"')
    # Turning spans back on over a broken one is refused and changes nothing.
    assert errors(console.run("t.rich = True"))
    assert console.value("t.rich") == "False"
