"""Programmable components (feature 023): generators, parameters and regeneration."""

import json

from conftest import read_scene
from test_console_api import errors

STACK = '''
from typing import Annotated

@ff2.component
def stack(c, items: list[str] = ["a", "b"], gap: Annotated[float, ff2.range(0, 80)] = 10.0):
    y = 0
    for i, item in enumerate(items):
        cell = c.add(Rect(w=c.w, h=40, name=f"cell{i}"), at=(0, y))
        c.add(Text(item, name=f"label{i}"), center=(c.w / 2, y + 20))
        y += 40 + gap
'''


def children(console, name="s"):
    return json.loads(console.value(f"[c.name for c in {name}.children]").replace("'", '"'))


def test_a_generator_registers_with_its_signature(console):
    console.ok(STACK)
    assert console.value("ff2.components()") == "{'stack': 'console'}"


def test_a_parameter_without_a_hint_or_default_is_refused_by_name(console):
    text = errors(console.run("@ff2.component\ndef bad(c, x):\n    pass"))[0]
    assert "TypeError" in text and "'x'" in text
    text = errors(console.run("@ff2.component\ndef bad(c, x: float):\n    pass"))[0]
    assert "TypeError" in text and "'x'" in text


def test_a_component_is_created_with_the_generators_output(console):
    console.ok(STACK)
    console.ok("s = Component(stack, x=200, y=200, w=300, h=400, items=['a', 'b', 'c'], name='s')")
    names = console.value("sorted(c.name for c in s.children)")
    assert names == "['cell0', 'cell1', 'cell2', 'label0', 'label1', 'label2']"
    assert float(console.value("s.params.gap")) == 10
    assert console.value("s.params.items") == "['a', 'b', 'c']"
    assert console.value("s.generator") == "'stack'"


def test_unnamed_children_are_named_by_kind_and_creation_order(console):
    console.ok(
        "@ff2.component\ndef plain(c):\n    c.add(Rect(w=10, h=10), at=(0, 0))\n"
        "    c.add(Rect(w=10, h=10), at=(20, 0))\n    c.add(Ellipse(w=10, h=10), at=(40, 0))\n"
    )
    console.ok("s = Component(plain, x=0, y=0, w=100, h=50, name='s')")
    assert console.value("[c.name for c in s.children]") == "['rect1', 'rect2', 'ellipse1']"


def test_elements_not_added_are_discarded(console):
    console.ok(
        "@ff2.component\ndef few(c):\n    Rect(w=10, h=10, name='ignored')\n"
        "    c.add(Rect(w=10, h=10, name='kept'), at=(0, 0))\n"
    )
    console.ok("s = Component(few, x=0, y=0, w=100, h=50, name='s')")
    assert console.value("[c.name for c in s.children]") == "['kept']"


def test_generators_that_break_the_rules_change_nothing(console):
    console.ok(
        "@ff2.component\ndef twins(c):\n    c.add(Rect(w=1, h=1, name='a'))\n"
        "    c.add(Rect(w=1, h=1, name='a'))\n"
        "@ff2.component\ndef nest(c):\n    Component(twins, w=10, h=10)\n"
        "@ff2.component\ndef peek(c):\n    print(project.defaults)\n"
        "@ff2.component\ndef other(c):\n    print(rect1.x)\n"
    )
    console.ok("before = Rect(x=1, y=1, w=5, h=5, name='before')")
    for generator, words in (
        ("twins", "a"),
        ("nest", "do not nest"),
        ("peek", "cannot read the project"),
        ("other", "cannot read other elements"),
    ):
        text = " ".join(errors(console.run(f"Component({generator}, w=10, h=10, name='comp')")))
        assert words in text, (generator, text)
        assert console.value("[e.name for e in scene.elements]") == "['before']"


def test_changing_a_parameter_regenerates_as_one_undo_step(console):
    console.ok(STACK)
    console.ok("s = Component(stack, x=200, y=200, w=300, h=400, items=['a', 'b'], name='s')")
    before = console.value("[(c.name, c.y) for c in s.children]")
    ids = console.value("[c.id for c in s.children]")
    console.ok("s.params.gap = 24")
    after = console.value("[(c.name, c.y) for c in s.children]")
    assert after != before
    # Names keep their IDs, so an arrow attached to one still reaches it.
    assert console.value("[c.id for c in s.children]") == ids
    console.ok("undo()")
    assert console.value("[(c.name, c.y) for c in s.children]") == before
    assert float(console.value("s.params.gap")) == 10


def test_setting_the_same_value_again_creates_no_undo_step(console):
    console.ok(STACK)
    console.ok("s = Component(stack, x=0, y=0, w=300, h=400, name='s')")
    console.ok("s.params.gap = 24")
    lines = console.ok("s.params.gap = 24")
    assert not any("changed" in line["text"] for line in lines if line["kind"] == "result")
    console.ok("undo()")
    assert float(console.value("s.params.gap")) == 10


def test_wrong_types_and_ranges_are_refused_and_change_nothing(console):
    console.ok(STACK)
    console.ok("s = Component(stack, x=0, y=0, w=300, h=400, name='s')")
    text = errors(console.run("s.params.gap = 'x'"))[0]
    assert "TypeError: stack.params.gap expects a number, got str" in text
    assert "ValueError" in errors(console.run("s.params.gap = 100"))[0]
    assert "must be between 0 and 80" in errors(console.run("s.params.gap = 100"))[0]
    assert "expects a list" in errors(console.run("s.params.items = 3"))[0]
    assert float(console.value("s.params.gap")) == 10


def test_a_generator_that_raises_shows_where_and_changes_nothing(console):
    prologue = "@ff2.component\ndef broken(c, n: float = 1):\n    if n > 1:\n        raise RuntimeError('too big')\n    c.add(Rect(w=10, h=10), at=(0, 0))\n"
    console.ok(prologue)
    console.ok("s = Component(broken, w=100, h=100, name='s')")
    text = "\n".join(errors(console.run("s.params.n = 2")))
    assert "RuntimeError: too big" in text
    assert "regenerating" in text
    assert float(console.value("s.params.n")) == 1


def test_resizing_regenerates_and_moving_does_not(console):
    console.ok(
        "calls = []\n@ff2.component\ndef counted(c):\n    calls.append(1)\n"
        "    c.add(Rect(w=c.w, h=c.h, name='backdrop'), at=(0, 0))\n"
    )
    console.ok("s = Component(counted, x=0, y=0, w=100, h=50, name='s')")
    made = int(console.value("len(calls)"))
    console.ok("s.x = 40")
    console.ok("s.opacity = 0.5")
    assert int(console.value("len(calls)")) == made
    console.ok("s.size = (200, 80)")
    assert console.value("(s.backdrop.w, s.backdrop.h)") == "(200, 80)"
    assert int(console.value("len(calls)")) > made


def test_the_palette_command_places_the_only_registered_generator(console):
    console.send(type="layout_action", request=7, action={"type": "component", "generator": None})
    console.wait_for("property_error")
    assert any("No component generators are registered" in n.get("text", "") for n in console.messages if n["type"] == "property_error")
    console.ok(STACK)
    console.send(type="layout_action", request=8, action={"type": "component", "generator": None})
    console.wait_for("property_applied")
    for _ in range(20):
        lines = console.run("print(repr([e.generator for e in scene.elements]))")
        out = [l["text"] for l in lines if l["kind"] == "output"]
        if out and out[-1] == "['stack']":
            break
    else:
        raise AssertionError(lines)


# ---- locked inside, readable outside (US2) ----------------------------------------------


INSIDE = "RuntimeError: the inside of component s changes only through its parameters"


def stack(console, **params):
    console.ok(STACK)
    arguments = "".join(f", {k}={v!r}" for k, v in params.items())
    console.ok(f"s = Component(stack, x=200, y=200, w=300, h=400, name='s'{arguments})")


def test_editing_a_child_is_refused_with_one_message(console):
    stack(console)
    for edit in (
        "s.cell1.fill = 'red'",
        "del s.cell1",
        "s.cell1.name = 'other'",
        "s.cell1.x = 5",
        "s.cell1.delete()",
        "s.cell1.opacity = 0.5",
        "s.cell1.key(x=50, at=0.5)",
        "s.cell1.x = expr('cell0.x + 10')",
    ):
        text = "\n".join(errors(console.run(edit)))
        assert INSIDE in text, (edit, text)
    assert console.value("s.cell1.fill") != "'red'"


def test_an_arrow_follows_a_child_through_regeneration(console):
    stack(console)
    console.ok("note = Rect(x=40, y=40, w=60, h=30, name='note')")
    console.ok("a = Arrow((0, 0), (10, 10), name='link')")
    console.ok("a.end = s.cell1.ref.right_center")
    before = console.value("a.end")
    console.ok("s.params.gap = 40")
    after = console.value("a.end")
    assert after != before
    console.ok("s.size = (400, 400)")
    assert console.value("a.end") != after


def test_removing_a_referenced_child_is_refused_unless_forced(console):
    stack(console)
    console.ok("a = Arrow((0, 0), (10, 10), name='link')")
    console.ok("a.end = s.cell1.ref.left_center")
    text = "\n".join(errors(console.run("s.params.items = ['only']")))
    assert "this would break 1 reference" in text
    assert "link.end -> s.cell1" in text
    assert "force=True" in text
    assert console.value("[c.name for c in s.children if c.name.startswith('cell')]") == "['cell0', 'cell1']"
    console.ok("s.params.update(items=['only'], force=True)")
    assert console.value("[c.name for c in s.children if c.name.startswith('cell')]") == "['cell0']"
    # The binding reports the missing element, as for a deleted one, and keeps its fallback.
    console.ok("undo()")
    assert console.value("[c.name for c in s.children if c.name.startswith('cell')]") == "['cell0', 'cell1']"


# ---- a generator that is not there (US3) -------------------------------------------------


LOCKED = "generator 'stack' is not registered; the parameters and size of s are locked"


def test_without_the_generator_parameters_and_size_are_locked_and_moving_works(console):
    stack(console)
    before = console.value("[(c.name, c.y) for c in s.children]")
    console.ok("ff2.unregister_component('stack')")
    assert LOCKED in "\n".join(errors(console.run("s.params.gap = 1")))
    assert LOCKED in "\n".join(errors(console.run("s.size = (100, 100)")))
    assert console.value("[(c.name, c.y) for c in s.children]") == before
    # Moving, fading and lifetimes are the component's own and still work.
    console.ok("s.x = 10")
    console.ok("s.opacity = 0.5")
    # Registering the generator again unlocks it with no other change.
    console.ok(STACK)
    console.ok("s.params.gap = 20")
    assert float(console.value("s.params.gap")) == 20


def test_a_copy_keeps_the_children_without_the_generator(console):
    stack(console)
    console.ok("s.copy()")
    console.ok("ff2.unregister_component('stack')")
    console.ok("t = paste()[0]")
    assert console.value("sorted(c.name for c in t.children)") == console.value(
        "sorted(c.name for c in s.children)"
    )
    assert console.value("t.generator") == "'stack'"
    assert console.value("float(t.params.gap)") == "10.0"


# ---- code changes reach the slides (US4) ------------------------------------------------


def generator_source(height):
    return (
        "@ff2.component\n"
        "def block(c, n: float = 2):\n"
        "    for i in range(int(n)):\n"
        f"        c.add(Rect(w=c.w, h={height}, name=f'cell{{i}}'), at=(0, i * 100))\n"
    )


def test_reloading_the_prologue_updates_components_in_one_undo_step(console, editor):
    prologue = editor.project / "prologue.py"
    prologue.write_text(generator_source(40))
    console.ok("reload_prologue()")
    console.ok("s = Component(block, x=0, y=0, w=200, h=300, name='s')")
    assert console.value("[c.h for c in s.children]") == "[40, 40]"
    prologue.write_text(generator_source(60))
    console.ok("reload_prologue()")
    for _ in range(40):
        if console.value("[c.h for c in s.children]") == "[60, 60]":
            break
    else:
        raise AssertionError(console.value("[c.h for c in s.children]"))
    console.ok("undo()")
    assert console.value("[c.h for c in s.children]") == "[40, 40]"


# ---- ports (US6) ----------------------------------------------------------------------


PORTED = '''
@ff2.component
def ported(c, n: float = 1):
    box = c.add(Rect(w=100, h=50, name="body"), at=(0, 0))
    c.port("input", at=(0, 25))
    c.port("output", child=box, anchor="right")
'''


def test_ports_are_points_on_the_slide_with_a_ref_for_expressions(console):
    console.ok(PORTED)
    console.ok("s = Component(ported, x=300, y=200, w=100, h=50, name='s')")
    assert console.value("list(s.ports)") == "['input', 'output']"
    assert console.value("tuple(s.ports.input)") == "(300.0, 225.0)" or console.value("tuple(s.ports.input)") == "(300, 225)"
    assert console.value("tuple(s.ports['output'])") in ("(400.0, 225.0)", "(400, 225)")
    console.ok("a = Arrow((0, 0), (10, 10), name='link')")
    console.ok("a.end = s.ports.output.ref")
    assert console.value("a.definition('end')") == 'Expr("s.ports.output")'
    console.ok("s.x = 350")
    assert console.value("tuple(a.end)") in ("(450.0, 225.0)", "(450, 225)")
    assert "no port 'nope'" in "\n".join(errors(console.run("s.ports.nope")))
