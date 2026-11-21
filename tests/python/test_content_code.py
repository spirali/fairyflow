"""Code elements from the console (User Story 2)."""

from conftest import read_scene, wait_saved


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


def test_code_is_stored_with_its_language(console, editor):
    console.ok('Code("fn main() {}", language="rust", x=10, y=20)')
    wait_saved()
    stored = read_scene(editor.project, "scene-1")["elements"][0]
    assert (stored["kind"], stored["language"]) == ("code", "rust")


def test_angle_brackets_are_ordinary_characters(console):
    console.ok('c = Code("Vec<u8> <div>", language="rust")')
    assert console.value("c.source") == "'Vec<u8> <div>'"


def test_a_tag_does_not_change_the_measured_size(console):
    console.ok('a = Code("fn main() {}", language="rust")')
    console.ok('b = Code("fn «f:main»() {}", language="rust", x=0, y=200)')
    assert console.value("a.w") == console.value("b.w")
    assert console.value("a.h") == console.value("b.h")


def test_a_tagged_token_has_geometry(console):
    console.ok('c = Code("fn «f:main»() {}", language="rust", x=100, y=100)')
    assert 100 < float(console.value("c.tag('f').x")) < float(console.value("c.right"))


def test_lines_are_addressable_without_tags(console):
    console.ok('c = Code("one\\ntwo\\nthree", language="text", x=100, y=100)')
    first = float(console.value("c.line(1).y"))
    second = float(console.value("c.line(2).y"))
    assert first == 100 and second > first
    assert float(console.value("c.lines(1, 3).h")) == float(console.value("c.h"))


def test_a_line_out_of_range_is_refused(console):
    console.ok('c = Code("one", language="text")')
    assert errors(console.run("c.line(9)"))


def test_an_unknown_language_warns_and_still_renders(console):
    console.send(type="viewport", width=960, height=540, dpr=1)
    console.wait_for("geometry")
    console.ok('c = Code("hello", language="klingon")')
    console.wait_for_notice("klingon")
    assert float(console.value("c.w")) > 0


def test_plain_text_is_not_an_unknown_language(console):
    console.send(type="viewport", width=960, height=540, dpr=1)
    console.wait_for("geometry")
    console.ok('Code("hello", language="text")')
    console.wait_for("geometry", timeout=5)
    assert console.notices == []


def test_settings_can_change(console):
    console.ok('c = Code("x", language="rust", size=40)')
    console.ok('c.language = "python"')
    assert console.value("c.language") == "'python'"
    assert console.value("c.size") == "40"


def test_rich_is_off_for_code_by_default_and_one_undo_step(console, editor):
    console.ok('c = Code("fn <text weight=\'800\'>main</text>() {}", language="rust")')
    assert console.value("c.rich") == "False"
    console.ok("c.rich = True")
    assert console.value("c.rich") == "True"
    wait_saved()
    assert read_scene(editor.project, "scene-1")["elements"][0]["rich"] is True
    console.ok("undo()")
    assert console.value("c.rich") == "False"
    wait_saved()
    assert "rich" not in read_scene(editor.project, "scene-1")["elements"][0]


def test_rich_takes_a_bool_and_refuses_a_broken_span(console):
    console.ok('c = Code("a <text size=\'9\'>b", language="rust")')
    assert errors(console.run('c.rich = "yes"'))
    # Plain code shows the angle brackets; with spans on, the unclosed one is an error.
    assert errors(console.run("c.rich = True"))
    assert console.value("c.rich") == "False"
