"""Math elements from the console (feature 031)."""

import json
import time

import pytest

from conftest import ConsoleClient, read_scene, start_editor, stop_editor, wait_saved

errors = ConsoleClient.error_texts

QUADRATIC = "x = (-b plus.minus sqrt(b^2 - 4 a c)) / (2 a)"


def number(console, text: str) -> float:
    return float(console.value(text))


def assert_changes_nothing(console, command: str) -> list[str]:
    """Runs a command that must fail, and checks that it left no change and no undo step."""
    console.ok("Rect(name='marker')")
    before = console.value("[(e.id, e.kind) for e in scene.all_elements]")
    found = console.errors(command)
    assert found, command
    assert console.value("[(e.id, e.kind) for e in scene.all_elements]") == before
    # The latest undo step is still the marker's.
    console.ok("undo()")
    assert console.value("'marker' in [e.name for e in scene.all_elements]") == "False"
    return found


# ----- Creating (US1) -----


def test_a_formula_is_one_step_with_a_size_and_a_baseline(console, editor):
    console.ok(f'q = Math("{QUADRATIC}", name="quad")')
    assert console.value("q.kind") == "'math'"
    w, h, baseline, top = (number(console, f"q.{m}") for m in ("w", "h", "baseline", "top"))
    assert w > 0 and h > 0
    assert top < baseline < top + h
    wait_saved()
    [stored] = read_scene(editor.project, "scene-1")["elements"]
    assert (stored["kind"], stored["source"]) == ("math", QUADRATIC)
    console.ok("undo()")
    assert console.state["tree"] == []
    console.ok("redo()")
    assert console.value("quad.source") == repr(QUADRATIC)


def test_an_empty_formula_has_no_size(console):
    console.ok('m = scene.Math("", x=50, y=60)')
    assert console.value("(m.w, m.h)") == "(0, 0)"


def test_a_source_that_is_not_text_is_refused(console):
    found = assert_changes_nothing(console, "Math(3)")
    assert "Math(): source must be a string, got 3 (int)" in found[-1]


def test_braces_are_typsts_and_never_substituted(console):
    console.ok('a = Math("x^{n}", x=0, y=0)')
    console.ok('b = Math("x^3", x=0, y=200)')
    before = number(console, "a.w")
    console.ok("slide.vars.n = 3")
    assert console.value("a.source") == "'x^{n}'"
    # The braces are drawn, so the formula stays wider than the substituted one would be.
    assert number(console, "a.w") == before > number(console, "b.w")


def test_a_formula_moves_scales_fades_and_stacks_as_text_does(console):
    console.ok(f'm = Math("{QUADRATIC}", x=100, y=200)')
    w = number(console, "m.w")
    console.ok("m.move(10, 5)")
    assert console.value("(m.x, m.y)") == "(110, 205)"
    console.ok("m.scale = 2")
    assert number(console, "m.w") == pytest.approx(2 * w, abs=0.1)
    console.ok("m.key(opacity=0.5, at=0)")
    assert console.value("m.definition('opacity')") == "Keys(1 keys)"
    console.ok('r = Row(Text("a"), Math("a^2"), gap=20)')
    assert number(console, "r.children[1].left") == pytest.approx(
        number(console, "r.children[0].right") + 20, abs=0.1
    )


# ----- Errors (US2) -----


@pytest.mark.parametrize(
    "command, message",
    [
        ('Math("x + foo(3)")', "Math(): line 1, column 5: unknown variable: foo"),
        ("Math('#read(\"secret.txt\")')", "Formulas can't read files or packages"),
    ],
)
def test_creating_invalid_math_says_where_and_changes_nothing(console, command, message):
    assert message in assert_changes_nothing(console, command)[-1]


def test_an_invalid_new_source_is_refused(console):
    console.ok('m = Math("x", x=0, y=0)')
    found = assert_changes_nothing(console, 'm.source = "a $ b"')
    assert "ValueError: source: line 1, column 3: unexpected dollar sign" in found[-1]
    assert console.value("m.source") == "'x'"


def test_each_new_source_is_one_step(console):
    console.ok('m = Math("x", x=0, y=0)')
    console.ok('m.source = "y"')
    assert console.value("m.source") == "'y'"
    console.ok("undo()")
    assert console.value("m.source") == "'x'"


def test_members_of_text_and_code_are_refused_by_name(console):
    console.ok('m = Math("x", x=0, y=0)')
    for member in ("font", "weight", "italic", "rich", "language", "theme"):
        expected = f"{member}: math elements have no {member}"
        assert expected in console.errors(f"m.{member}")[-1]
    for command, member in [
        ("m.font = 'serif'", "font"),
        ("m.tag('x')", "tag"),
        ("m.lines(1, 2)", "lines"),
    ]:
        found = assert_changes_nothing(console, command)
        assert f"{member}: math elements have no {member}" in found[-1]


@pytest.mark.timing
def test_a_new_formula_of_a_hundred_symbols_shows_within_200_ms(console):
    console.send(type="viewport", width=960, height=540, dpr=1)
    console.ok('m = Math("x", x=100, y=400)')
    source = " + ".join(f"a_{i} x^{i}" for i in range(20)) + " = 0"
    drain(console)
    start = time.monotonic()
    console.send(type="console_run", text=f"m.source = {json.dumps(source)}")
    # The first frame after the command shows the formula it changed.
    while not isinstance(console.socket.recv(timeout=2), bytes):
        pass
    assert time.monotonic() - start < 0.2


def drain(console) -> None:
    """Reads, and acknowledges frames, until the editor has been quiet for a moment."""
    try:
        while True:
            console._next(0.3)
    except TimeoutError:
        pass


def test_a_formula_a_file_broke_can_still_be_copied(tmp_path):
    project = tmp_path / "talk"
    (project / "scenes").mkdir(parents=True)
    (project / "project.toml").write_text(
        'schema_version = 9\nresolution = [1920, 1080]\nscenes = ["a"]\n'
    )
    formula = {"id": "math1", "kind": "math", "source": "x + foo(3)", "x": 0, "y": 0}
    (project / "scenes" / "a.json").write_text(
        json.dumps({"schema_version": 9, "id": "aaaa", "elements": [formula]})
    )
    editor = start_editor(project)
    client = ConsoleClient(editor)
    try:
        client.ok("math1.duplicate()")
        assert client.value("math2.source") == "'x + foo(3)'"
        client.ok("scene.duplicate()")
    finally:
        client.close()
        stop_editor(editor)


# ----- Styles and colors (US3) -----


def test_a_formula_takes_color_and_size_from_its_style(console):
    console.ok('project.styles.new("body", base="text", color="#1f3a93", size=40)')
    console.ok('t = Text("Solve:", style="body")\nm = Math("x^2", x=0, y=0)\nm.style = "body"')
    assert console.value("(m.color, m.size) == (t.color, t.size)") == "True"
    assert console.value("(m.color, m.size)") == "('#1f3a93ff', 40)"
    console.ok('project.styles.body.color = "#0a7f3f"')
    assert console.value("(m.color, t.color)") == "('#0a7f3fff', '#0a7f3fff')"
    console.ok('m.color = "red"')
    assert console.value("(m.color, t.color)") == "('#ff0000ff', '#0a7f3fff')"
    console.ok('m.inherit("color")')
    assert console.value("m.color") == "'#0a7f3fff'"


def test_a_selection_of_math_and_text_restyles_in_one_step(console):
    console.ok('project.styles.new("body", base="text", size=40)')
    console.ok('Text("a", x=0, y=0, name="t")\nMath("x", x=0, y=200, name="m")')
    console.ok('scene.pick("t", "m").style = "body"')
    assert console.value("(t.style, m.style, m.size)") == "('body', 'body', 40)"
    console.ok('scene.pick("t", "m").size = 50')
    assert console.value("(t.size, m.size)") == "(50, 50)"
    console.ok('scene.pick("t", "m").color = "red"')
    assert console.value("(t.color, m.color)") == "('#ff0000ff', '#ff0000ff')"
    console.ok("undo()")
    assert console.value("t.color == m.color != '#ff0000ff'") == "True"


# ----- Geometry (US5) -----


def test_a_formula_sits_on_a_tags_baseline_and_arrows_follow_it(console):
    console.ok('t = Text("so «x:the root» is", x=100, y=300)')
    console.ok('r = Math("x_1", x=0, y=0)')
    console.ok('r.x = t.ref.tag("x").right + 8\nr.y = t.ref.tag("x").baseline - r.ref.ascent')
    assert number(console, "r.baseline") == pytest.approx(
        number(console, 't.tag("x").baseline'), abs=0.01
    )
    assert 0 < number(console, "r.ascent") < number(console, "r.h")
    console.ok('q = Math("x^2", x=900, y=500)\na = Arrow((100, 600), (200, 600))')
    console.ok("a.end = q.ref.left_center")
    end = number(console, "a.end.x")
    console.ok("q.move(50, 0)")
    assert number(console, "a.end.x") == pytest.approx(end + 50, abs=0.01)
