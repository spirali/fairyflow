"""Python functions in property expressions (feature 021): the registry, binding to a function,
and the rule that a function cannot touch the document."""

import contextlib
import time

import pytest
from test_console_api import errors

WAVE = "import math\n@ff2.function\ndef wave(t, n):\n    return 300 + 100 * math.sin(n * t)\n"


def setup(console):
    console.ok("dot = Rect(x=100, y=100, w=20, h=20, name='dot')")
    console.ok("box = Rect(x=300, y=100, w=200, h=50, name='box')")


# ---- the registry ----------------------------------------------------------


def test_a_decorator_registers_under_the_function_name_or_a_given_name(console):
    lines = console.ok(WAVE)
    assert any("defined only in the console" in line["text"] for line in lines)
    console.ok("@ff2.function(name='other')\ndef _f(x):\n    return x")
    assert console.value("sorted(ff2.functions())") == "['other', 'wave']"
    assert console.value("ff2.functions()['wave']") == "'console'"


def test_register_unregister_and_replace(console):
    console.ok("ff2.register_function('twice', lambda x: x * 2)")
    assert console.value("ff2.functions()") == "{'twice': 'console'}"
    console.ok("twice = ff2.register_function('twice', lambda x: x * 3)")
    assert console.value("twice(2)") == "6"
    console.ok("ff2.unregister_function('twice')")
    assert console.value("ff2.functions()") == "{}"


def test_built_in_and_invalid_names_are_refused(console):
    assert "built-in expression function" in errors(
        console.run("ff2.register_function('sin', lambda x: x)")
    )[0]
    assert "not a valid function name" in errors(
        console.run("ff2.register_function('2x', lambda x: x)")
    )[0]
    assert "not a valid function name" in errors(
        console.run("ff2.register_function('true', lambda x: x)")
    )[0]
    assert console.value("'sin' in ff2.BUILTIN_FUNCTIONS") == "True"


# ---- binding ---------------------------------------------------------------


def test_a_property_binds_to_a_function_from_text_or_refs(console):
    setup(console)
    console.ok(WAVE)
    console.ok("dot.y = expr('wave(2, 3)')")
    assert console.value("dot.definition('y')").startswith('Expr("wave(2, 3)")')
    assert abs(float(console.value("dot.y")) - (300 + 100 * -0.27941549819892586)) < 0.01
    assert console.value("dot.definition('y')").endswith("— calls Python function `wave`")
    console.ok("dot.x = wave(box.ref.x, 3)")
    assert 'wave(box.x, 3)' in console.value("dot.definition('x')")
    # Plain values run the function now.
    assert isinstance(eval(console.value("wave(1.0, 3)")), float)


def test_the_function_follows_its_arguments(console):
    setup(console)
    console.ok("shift = ff2.register_function('shift', lambda x, w: x + w + 30)")
    console.ok("dot.x = shift(box.ref.x, box.ref.w)")
    assert console.value("dot.x") == "530.0" or console.value("dot.x") == "530"
    console.ok("box.w = 100")
    assert float(console.value("dot.x")) == 430.0


def test_an_unknown_function_is_refused_and_changes_nothing(console):
    setup(console)
    text = errors(console.run("dot.y = expr('nope(1)')"))[0]
    assert "unknown function `nope`" in text
    assert console.value("dot.definition('y')") == "Const(100)"


def test_a_result_of_the_wrong_type_is_refused(console):
    setup(console)
    console.ok("ff2.register_function('pair', lambda t: (1, 2))")
    text = errors(console.run("dot.fill = expr('pair(1)')"))[0]
    assert "fill" in text and "color" in text
    assert console.value("dot.definition('fill')").startswith("Const")


def test_an_exception_at_bind_time_refuses_with_its_message(console):
    setup(console)
    console.ok("def bad(x):\n    raise ValueError('bad')\nff2.register_function('bad', bad)")
    text = errors(console.run("dot.y = expr('bad(1)')"))[0]
    assert "ValueError: bad" in text
    assert console.value("dot.definition('y')") == "Const(100)"


def test_a_color_comes_from_a_hex_string(console):
    setup(console)
    console.ok("ff2.register_function('tint', lambda t: '#ff0000')")
    console.ok("dot.fill = expr('tint(1)')")
    assert "tint(1)" in console.value("dot.definition('fill')")


def test_removing_the_function_leaves_the_fallback_and_a_missing_function_problem(console):
    setup(console)
    console.ok("ff2.register_function('up', lambda x: x + 50)")
    console.ok("dot.y = expr('up(box.y)')")
    assert float(console.value("dot.y")) == 150.0
    console.ok("ff2.unregister_function('up')")
    # The fallback is the value it had when it was bound.
    assert float(console.value("dot.y")) == 150.0
    row = {r["member"]: r for r in console.view("rect1")["single"]["rows"]}["y"]
    assert row["binding"]["error"] == "missing function `up`"
    # Bringing the function back clears the problem.
    console.ok("ff2.register_function('up', lambda x: x + 70)")
    assert float(console.value("dot.y")) == 170.0
    row = {r["member"]: r for r in console.view("rect1")["single"]["rows"]}["y"]
    assert row["binding"]["error"] is None
    assert "defined only in the console" in row["binding"]["note"]


# ---- the document is off limits inside a function (FR-009) -----------------


def test_a_function_cannot_read_or_change_the_document(console):
    setup(console)
    console.ok(
        "def reads(x):\n    return scene.find(lambda e: True).count\n"
        "def selects(x):\n    return len(sel)\n"
        "def creates(x):\n    Rect(x=1, y=1, w=1, h=1)\n    return x\n"
        "def sets(x):\n    box.x = 1\n    return x\n"
    )
    for name in ("reads", "selects", "creates", "sets"):
        console.ok(f"ff2.register_function('{name}', {name})")
        text = errors(console.run(f"dot.y = expr('{name}(1)')"))[0]
        assert "cannot read or change the document" in text, (name, text)
    assert console.value("box.x") == "300"
    assert console.value("len(scene.find(lambda e: True))") == "2"
    # The same code outside a function call still works.
    console.ok("box.x = 1")
    assert console.value("box.x") == "1"


# ---- skipping calls (US3) --------------------------------------------------


def stats(console, name="f"):
    return eval(console.value(f"ff2.function_stats().get('{name}', {{'calls': 0, 'hits': 0}})"))


def test_the_same_inputs_call_the_function_once(console):
    setup(console)
    console.ok("f = ff2.register_function('f', lambda x: x + 1)")
    console.ok("dot.y = expr('f(box.x)')")
    for _ in range(3):
        assert float(console.value("dot.y")) == 301.0
    assert stats(console)["calls"] == 1
    assert stats(console)["hits"] >= 2


def test_scrubbing_back_over_times_already_shown_calls_nothing(console):
    setup(console)
    console.ok("box.key(x=0, at=0)\nbox.key(x=400, at=1)")
    console.ok("f = ff2.register_function('f', lambda x: x + 1)")
    console.ok("dot.y = expr('f(box.x)')")
    times = (0.0, 0.2, 0.4, 0.6)
    for t in times:
        console.ok(f"playhead.time = {t}")
        console.value("dot.y")
    seen = stats(console)["calls"]
    for t in reversed(times):
        console.ok(f"playhead.time = {t}")
        console.value("dot.y")
    assert stats(console)["calls"] == seen


def test_zero_and_negative_zero_are_different_inputs(console):
    setup(console)
    console.ok("ff2.register_function('f', lambda x: x)")
    console.ok("dot.y = expr('f(0)')")
    console.ok("dot.x = expr('f(-0)')")
    assert stats(console)["calls"] == 2


def test_registering_again_clears_the_cache_and_the_counts(console):
    setup(console)
    console.ok("ff2.register_function('f', lambda x: x + 1)")
    console.ok("dot.y = expr('f(box.x)')")
    assert float(console.value("dot.y")) == 301.0
    console.ok("ff2.register_function('f', lambda x: x + 2)")
    # The editor may already have drawn again, which makes the one new call.
    assert stats(console)["calls"] <= 1
    assert float(console.value("dot.y")) == 302.0
    assert stats(console)["calls"] == 1


def test_baking_a_constant_argument_calls_the_function_once(console):
    setup(console)
    console.ok("box.key(x=300, at=0)\nbox.key(x=300, at=1)")
    console.ok("ff2.register_function('f', lambda x: x + 1)")
    console.ok("dot.y = expr('f(box.x)')")
    before = stats(console)["calls"]
    console.send(type="play")
    deadline = time.monotonic() + 10
    while not console.state.get("playing") and time.monotonic() < deadline:
        with contextlib.suppress(TimeoutError):
            console._next(0.2)
    # The bake used the results the cache already had: no new call for 31 moments.
    assert stats(console)["calls"] == before


# ---- element views (US4) ---------------------------------------------------


def card_setup(console):
    console.ok("card = Group(Rect(x=0, y=0, w=100, h=40, name='a'), Rect(x=0, y=50, w=100, h=60, name='b'), name='card', x=300, y=300)")
    console.ok("badge = Rect(x=0, y=0, w=20, h=20, name='badge')")


def test_a_view_offers_the_members_expressions_have(console):
    card_setup(console)
    console.ok(
        "def probe(c):\n"
        "    return [c.x, c.y, c.w, c.h, c.left, c.right, c.top, c.bottom, c.center_x, c.center_y,\n"
        "            tuple(c.center), tuple(c.top_left), tuple(c.bottom_right), tuple(c.point(0.5, 1)),\n"
        "            c.name, c.visible, [k.name for k in c.children], c.child('b').h]\n"
        "out = []\n"
        "def grab(c):\n    out.append(probe(c))\n    return 1.0\n"
        "ff2.register_function('grab', grab)"
    )
    console.ok("badge.y = expr('grab(card)')")
    got = eval(console.value("out[-1]"))
    assert got[2] == 100  # w
    assert got[3] == 110  # h: the two children stacked
    assert got[16] == ["a", "b"]
    assert got[14] == "card" and got[15] is True
    assert got[17] == 60
    assert got[13] == (got[0] + got[2] / 2, got[1] + got[3])  # point(0.5, 1)


def test_a_missing_child_raises_a_key_error_naming_both(console):
    card_setup(console)
    console.ok("def f(c):\n    return c.child('nope').h\nff2.register_function('f', f)")
    text = errors(console.run("badge.y = expr('f(card)')"))[0]
    assert "KeyError" in text and "card has no child 'nope'" in text


def test_a_view_is_read_only_and_expires_with_its_call(console):
    card_setup(console)
    console.ok(
        "kept = []\n"
        "def f(c):\n    kept.append(c)\n"
        "    try:\n        c.x = 1\n    except AttributeError:\n        kept.append('refused')\n"
        "    return 1.0\n"
        "ff2.register_function('f', f)"
    )
    console.ok("badge.y = expr('f(card)')")
    assert console.value("'refused' in kept") == "True"
    assert console.value("card.x") == "300"
    text = errors(console.run("kept[0].w"))[0]
    assert "element view used after its call returned" in text


def test_a_ref_argument_binds_the_element_by_name(console):
    card_setup(console)
    console.ok("badge_y = ff2.register_function('badge_y', lambda c: c.bottom - 20)")
    console.ok("badge.y = badge_y(card.ref)")
    assert 'badge_y(card)' in console.value("badge.definition('y')")
    assert float(console.value("badge.y")) == 300 + 110 - 20


def test_moving_a_card_sideways_makes_no_new_call_but_resizing_does(console):
    card_setup(console)
    console.ok("f = ff2.register_function('f', lambda c: c.h)")
    console.ok("badge.y = expr('f(card)')")
    assert float(console.value("badge.y")) == 110.0
    calls = stats(console)["calls"]
    console.ok("card.x = 500")
    assert float(console.value("badge.y")) == 110.0
    assert stats(console)["calls"] == calls
    console.ok("card.children[1].h = 100")
    assert float(console.value("badge.y")) == 150.0
    assert stats(console)["calls"] == calls + 1


def test_adding_a_child_calls_again_a_function_that_listed_the_children(console):
    card_setup(console)
    console.ok("n = ff2.register_function('n', lambda c: float(len(c.children)))")
    console.ok("badge.y = expr('n(card)')")
    assert float(console.value("badge.y")) == 2.0
    console.ok("card.add(Rect(x=0, y=0, w=5, h=5, name='c'))")
    assert float(console.value("badge.y")) == 3.0


def test_renaming_a_child_a_function_looks_up_shows_a_problem_naming_it(console):
    card_setup(console)
    console.ok("h = ff2.register_function('h', lambda c: c.child('b').h)")
    console.ok("badge.y = expr('h(card)')")
    console.ok("card.children[1].name = 'renamed'")
    row = {r["member"]: r for r in console.view("rect3")["single"]["rows"]}["y"]
    assert "card has no child 'b'" in row["binding"]["error"]


def test_a_function_reading_its_own_property_is_a_cycle_and_is_refused(console):
    card_setup(console)
    console.ok("f = ff2.register_function('f', lambda c: c.bottom)")
    text = errors(console.run("card.y = expr('f(card)')"))[0]
    assert "cycle" in text.lower() or "depend" in text.lower()
    assert console.value("card.definition('y')") == "Const(300)"
    # Reading a sibling's size, not its own, is fine.
    console.ok("g = ff2.register_function('g', lambda c: c.child('a').h)")
    console.ok("badge.x = expr('g(card)')")


def test_nested_calls_complete_without_deadlock_and_are_cached(console):
    setup(console)
    console.ok(
        "ff2.register_function('inner', lambda x: x + 1)\n"
        "ff2.register_function('outer', lambda b: b.y * 2)"
    )
    console.ok("box.y = expr('inner(1)')")
    console.ok("dot.x = expr('outer(box)')")
    assert float(console.value("dot.x")) == 4.0
    seen = (stats(console, "inner")["calls"], stats(console, "outer")["calls"])
    assert float(console.value("dot.x")) == 4.0
    assert (stats(console, "inner")["calls"], stats(console, "outer")["calls"]) == seen


# ---- missing functions after a restart -------------------------------------


def test_a_project_opens_without_its_functions_and_keeps_the_fallback(tmp_path):
    from conftest import ConsoleClient, start_editor, stop_editor, wait_saved

    project, data = tmp_path / "talk", tmp_path / "data"
    editor = start_editor(project, data)
    client = ConsoleClient(editor)
    client.ok("dot = Rect(x=100, y=100, w=20, h=20, name='dot')")
    client.ok("box = Rect(x=300, y=100, w=200, h=50, name='box')")
    client.ok("ff2.register_function('up', lambda x: x + 50)")
    client.ok("dot.y = expr('up(box.y)')")
    assert float(client.value("dot.y")) == 150.0
    wait_saved()
    client.close()
    stop_editor(editor)

    # The same project, with no function registered.
    editor = start_editor(project, data)
    client = ConsoleClient(editor)
    assert float(client.value("dot.y")) == 150.0
    assert 'Expr("up(box.y)")' in client.value("dot.definition('y')")
    row = {r["member"]: r for r in client.view("rect1")["single"]["rows"]}["y"]
    assert row["binding"]["error"] == "missing function `up`"
    client.close()
    stop_editor(editor)


def test_the_field_check_accepts_a_function_name_being_typed(console):
    setup(console)
    console.ok("ff2.register_function('my_ff', lambda x, y: x + y)")

    def checked(text):
        console.send(type="check_expression", request=900, id="rect1", key="y", text=text)
        return console.wait_for("expression_checked")["error"]

    assert checked("my_ff(1, 2)") is None
    bare = checked("my_ff")
    assert bare is not None and "unknown name" not in bare["message"]
    assert "call it as my_ff(...)" in bare["message"]
    assert "unknown name" in checked("my_f")["message"]


BUILTIN_CASES = [
    "sin(1)",
    "cos(2)",
    "sqrt(2)",
    "round(2.5)",
    "round(-2.5)",
    "floor(-1.5)",
    "ceil(1.2)",
    "clamp(5, 0, 3)",
    "min(2, 3)",
    "max(2, 3)",
    "atan2(1, 2)",
    "pow(2, 0.5)",
    "lerp(0, 10, 0.25)",
    "deg(1)",
    "rad(90)",
    "distance((0, 0), (3, 4))",
    "length((3, 4))",
]


@pytest.mark.parametrize("text", BUILTIN_CASES)
def test_a_builtin_gives_the_same_value_in_the_console_and_in_an_expression(console, text):
    """Feature 024 (FR-016): one implementation for `ff2.<fn>` and bound expressions. Variables
    store four decimals, so values are compared at that precision."""
    console.ok("g = Group(Rect(x=0, y=0, w=10, h=10), name='g')")
    console.ok(f"g.vars.v = expr({text!r})")
    bound = float(console.value("g.vars.v"))
    plain = float(console.value(f"ff2.{text}"))
    assert abs(bound - plain) < 1e-4, (text, bound, plain)


def test_builtin_errors_are_the_expression_errors(console):
    """Feature 024 (FR-016): a non-finite result and a wrong argument count fail as in expressions."""
    assert "not a finite number" in " ".join(console.errors("ff2.sqrt(-1)"))
    assert "takes 2 or more numbers" in " ".join(console.errors("ff2.min(1)"))
    assert console.value("ff2.mix('#000000', '#ffffff', 0.5)") == "'#808080ff'"
