"""Programmable components (feature 023): generators, parameters and regeneration."""

import ast
import json

import pytest

from conftest import ConsoleClient, read_scene, start_editor, stop_editor, wait_saved
from test_console_api import errors

STACK = '''
from typing import Annotated

@ff.component
def stack(c, items: list[str] = ["a", "b"], gap: Annotated[float, ff.range(0, 80)] = 10.0):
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
    assert console.value("ff.components()") == "{'stack': 'console'}"


def test_a_parameter_without_a_hint_or_default_is_refused_by_name(console):
    text = errors(console.run("@ff.component\ndef bad(c, x):\n    pass"))[0]
    assert "TypeError" in text and "'x'" in text
    text = errors(console.run("@ff.component\ndef bad(c, x: float):\n    pass"))[0]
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
        "@ff.component\ndef plain(c):\n    c.add(Rect(w=10, h=10), at=(0, 0))\n"
        "    c.add(Rect(w=10, h=10), at=(20, 0))\n    c.add(Ellipse(w=10, h=10), at=(40, 0))\n"
    )
    console.ok("s = Component(plain, x=0, y=0, w=100, h=50, name='s')")
    assert console.value("[c.name for c in s.children]") == "['rect1', 'rect2', 'ellipse1']"


def test_elements_not_added_are_discarded(console):
    console.ok(
        "@ff.component\ndef few(c):\n    Rect(w=10, h=10, name='ignored')\n"
        "    c.add(Rect(w=10, h=10, name='kept'), at=(0, 0))\n"
    )
    console.ok("s = Component(few, x=0, y=0, w=100, h=50, name='s')")
    assert console.value("[c.name for c in s.children]") == "['kept']"


def test_generators_that_break_the_rules_change_nothing(console):
    console.ok(
        "@ff.component\ndef twins(c):\n    c.add(Rect(w=1, h=1, name='a'))\n"
        "    c.add(Rect(w=1, h=1, name='a'))\n"
        "@ff.component\ndef nest(c):\n    Component(twins, w=10, h=10)\n"
        "@ff.component\ndef peek(c):\n    print(project.defaults)\n"
        "@ff.component\ndef other(c):\n    print(rect1.x)\n"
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
    prologue = "@ff.component\ndef broken(c, n: float = 1):\n    if n > 1:\n        raise RuntimeError('too big')\n    c.add(Rect(w=10, h=10), at=(0, 0))\n"
    console.ok(prologue)
    console.ok("s = Component(broken, w=100, h=100, name='s')")
    text = "\n".join(errors(console.run("s.params.n = 2")))
    assert "RuntimeError: too big" in text
    assert "regenerating" in text
    assert float(console.value("s.params.n")) == 1


def test_resizing_regenerates_and_moving_does_not(console):
    console.ok(
        "calls = []\n@ff.component\ndef counted(c):\n    calls.append(1)\n"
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
        "s.cell1.expand()",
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
    console.ok("ff.unregister_component('stack')")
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
    console.ok("ff.unregister_component('stack')")
    console.ok("t = paste()[0]")
    assert console.value("sorted(c.name for c in t.children)") == console.value(
        "sorted(c.name for c in s.children)"
    )
    assert console.value("t.generator") == "'stack'"
    assert console.value("float(t.params.gap)") == "10.0"


# ---- code changes reach the slides (US4) ------------------------------------------------


def generator_source(height):
    return (
        "import fairyflow as ff\nfrom fairyflow import Rect\n"
        "@ff.component\n"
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


def reopened_with_changed_code(tmp_path):
    """A project whose `block` generator changed while the editor was closed, opened again with
    the project trusted again. Returns the editor and a console once the stale check has run."""
    project, data = tmp_path / "talk", tmp_path / "data"
    editor = start_editor(project, data)
    client = ConsoleClient(editor)
    (project / "prologue.py").write_text(generator_source(40))
    client.ok("reload_prologue()")
    client.ok("s = Component(block, x=0, y=0, w=200, h=300, name='s')")
    wait_saved()
    client.close()
    stop_editor(editor)
    (project / "prologue.py").write_text(generator_source(60))
    editor = start_editor(project, data)
    client = ConsoleClient(editor)
    client.wait_for("trust_question")
    client.send(type="trust_answer", trust=True)
    client.wait_for_notice("differs from its generator", timeout=10)
    return editor, client


def test_code_changed_while_closed_is_offered_and_updated_in_one_undo_step(tmp_path):
    editor, console = reopened_with_changed_code(tmp_path)
    try:
        assert console.value("[c.h for c in s.children]") == "[40, 40]"
        assert console.value("s.stale") == "'code changed'"
        assert console.value("[e.name for e in ff.stale()]") == "['s']"
        console.ok("ff.update_stale()")
        assert console.value("[c.h for c in s.children]") == "[60, 60]"
        assert console.value("s.stale") == "None"
        assert console.value("ff.stale()") == "[]"
        console.ok("undo()")
        assert console.value("[c.h for c in s.children]") == "[40, 40]"
    finally:
        console.close()
        stop_editor(editor)


def test_regenerate_with_unchanged_code_makes_no_undo_step(console, editor):
    (editor.project / "prologue.py").write_text(generator_source(40))
    console.ok("reload_prologue()")
    console.ok("s = Component(block, x=0, y=0, w=200, h=300, name='s')")
    console.ok("s.regenerate()")
    # The only step is the creation.
    console.ok("undo()")
    assert errors(console.run("scene['s']"))
    console.ok("redo()")
    # One command: the file watcher also loads the saved prologue, a moment later, and that would
    # register `block` again between two commands.
    lines = console.run("ff.unregister_component('block')\ns.regenerate()")
    assert "is not registered" in " ".join(errors(lines))


# ---- ports (US6) ----------------------------------------------------------------------


PORTED = '''
@ff.component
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


# ---- parameters over time (US5) ---------------------------------------------------------


def test_a_parameter_keys_and_binds_like_a_variable(console):
    console.ok(STACK)
    console.ok("s = Component(stack, x=0, y=0, w=200, h=400, items=['a', 'b'], name='s')")
    console.ok("slider = Rect(x=100, y=0, w=10, h=10, name='slider')")
    # Reads like its value.
    assert float(console.value("s.params.gap")) == 10
    assert console.value("s.params.gap + 1") in ("11", "11.0")
    console.ok("s.params.gap = expr('slider.x / 10')")
    assert console.value("s.params.gap.definition()") == 'Expr("slider.x / 10")'
    assert console.value("s.cell1.y") in ("50", "50.0")
    console.ok("slider.x = 300")
    assert console.value("s.cell1.y") in ("70", "70.0")
    console.ok("undo()")
    assert console.value("s.cell1.y") in ("50", "50.0")


def test_keying_a_parameter_bakes_the_component(console):
    console.ok(STACK)
    console.ok("s = Component(stack, x=0, y=0, w=200, h=400, items=['a', 'b'], name='s')")
    console.ok("s.params.gap.key(40, at=1)")
    assert console.value("s.params.gap.definition()") == "Keys(2 keys)"
    console.ok("s.params.gap.ease_key('ease_in', 1)")
    console.ok("s.params.gap.remove_key(1)")
    assert console.value("s.params.gap.definition()") == "Keys(1 keys)"
    # Without keys it holds its first key's value.
    console.ok("s.params.gap.remove_key(0)")
    assert console.value("s.params.gap.definition()") in ("Const(10)", "Const(10.0)")


def test_recording_a_parameter_keys_it_as_a_size_is_keyed(console):
    console.ok(STACK)
    console.ok("s = Component(stack, x=0, y=0, w=200, h=400, name='s')")
    console.send(type="set_record", on=True)
    console.wait_for("state")
    # At the end of the empty segment: a transition from the old value, as for a size.
    console.ok("playhead.time = 0\ns.params.gap = 20")
    console.ok("s.w = 220")
    assert console.value("playhead.time") == "0.5"
    assert console.value("s.params.gap.definition()") == "Keys(2 keys)"
    # Inside the segment: a key at the playhead.
    console.ok("playhead.time = 0.2\ns.params.gap = 40")
    assert console.value("s.params.gap.definition()") == "Keys(3 keys)"
    assert float(console.value("s.params.gap")) == 40
    console.ok("playhead.time = 0")
    assert float(console.value("s.params.gap")) == 10
    console.ok("playhead.time = 0.5")
    assert float(console.value("s.params.gap")) == 20
    # A list parameter is still set as a whole.
    console.ok("s.params.items = ['x']")
    assert console.value("s.params.items") == "['x']"


def test_setting_a_keyed_parameter_shifts_its_keys_as_a_keyed_size(console):
    console.ok(STACK)
    console.ok("s = Component(stack, x=0, y=0, w=200, h=400, name='s')")
    console.ok("s.params.gap.key(20, at=0); s.params.gap.key(30, at=1)")
    console.ok("playhead.time = 0.5\ns.params.update(gap=40, items=['x'])")
    assert console.value("s.params.gap.definition()") == "Keys(2 keys)"
    assert float(console.value("s.params.gap")) == 40
    assert console.value("s.params.items") == "['x']"
    console.ok("playhead.time = 0")
    assert float(console.value("s.params.gap")) == 35
    # On a key, that key changes.
    console.ok("s.params.gap = 5")
    assert float(console.value("s.params.gap")) == 5
    console.ok("undo()")
    console.ok("undo()")
    assert console.value("s.params.items") == "['a', 'b']"
    assert float(console.value("s.params.gap")) == 20


def test_list_parameters_are_not_keyed_or_bound(console):
    console.ok(STACK)
    console.ok("s = Component(stack, x=0, y=0, w=200, h=400, name='s')")
    for command in ("s.params.items.key(['x'])", "s.params.items = expr('1')"):
        text = " ".join(errors(console.run(command)))
        assert "TypeError: list parameters are set as a whole, not keyed or bound" in text, text


def test_the_panel_shows_one_row_per_parameter_and_edits_echo(console):
    console.ok(STACK)
    console.ok("s = Component(stack, x=0, y=0, w=200, h=400, items=['a', 'b'])")
    view = console.view("component1")
    rows = view["single"]["component"]["params"]
    assert [(r["name"], r["type"], r["kind"]) for r in rows] == [
        ("items", "list:string", "const"),
        ("gap", "number", "const"),
    ]
    gap = rows[1]
    assert (gap["min"], gap["max"], gap["editable"]) == (0, 80, True)
    outcome = console.panel_edit(
        ["component1"], {"type": "param", "action": "set", "name": "gap", "value": "24", "text": None}
    )
    assert outcome["type"] == "property_applied", outcome
    echoed = [m["text"] for m in console.messages if m["type"] == "console_line" and m["kind"] == "echo"]
    assert "component1.params.gap = 24" in echoed, echoed
    assert float(console.value("component1.params.gap")) == 24
    console.panel_edit(
        ["component1"],
        {"type": "param", "action": "set", "name": "items", "value": '["push", "pop", "peek"]', "text": None},
    )
    assert console.value("component1.params.items") == "['push', 'pop', 'peek']"


def test_a_parameter_row_says_where_its_value_comes_from_and_removes_its_key_here(console):
    console.ok(STACK)
    console.ok("s = Component(stack, x=0, y=0, w=200, h=400)")
    console.ok("s.params.gap.key(10, at=0); s.params.gap.key(40, at=1)")

    def source():
        rows = console.view("component1")["single"]["component"]["params"]
        return {r["name"]: r["source"] for r in rows}

    assert source() == {"items": "static", "gap": "on_key"}
    console.ok("playhead.time = 0.5")
    assert source()["gap"] == "interpolated"
    console.ok("playhead.time = 1")
    assert source()["gap"] == "on_key"
    outcome = console.panel_edit(
        ["component1"], {"type": "param", "action": "remove_key", "name": "gap", "value": None, "text": None}
    )
    assert outcome["type"] == "property_applied", outcome
    echoed = [m["text"] for m in console.messages if m["type"] == "console_line" and m["kind"] == "echo"]
    assert "component1.params.gap.remove_key(1, 1)" in echoed, echoed
    assert console.value("s.params.gap.definition()") == "Keys(1 keys)"
    console.ok("s.params.gap = expr('5 + 5')")
    assert source()["gap"] == "bound"


def test_a_panel_edit_that_breaks_references_asks_and_the_answer_runs_with_force(console):
    console.ok(STACK)
    console.ok("s = Component(stack, x=0, y=0, w=200, h=400, items=['a', 'b'], name='s')")
    console.ok("follower = Rect(x=0, y=0, w=10, h=10, name='follower')")
    console.ok("follower.y = s.cell1.ref.top")
    console.messages.clear()
    console.send(
        type="panel_edit", request=1, targets=["component1"],
        change={"type": "param", "action": "set", "name": "items", "value": '["a"]', "text": None},
    )
    question = console.wait_for("confirm_break")
    # The edit itself changed nothing.
    assert console.wait_for("property_error")["request"] == 1
    while console.wait_for("console_state")["state"] != "idle":
        pass
    assert len(question["references"]) == 1, question
    assert question["references"][0].endswith('" follower.y -> s.cell1'), question
    assert question["command"] == 'component1.params.update(items=["a"], force=True)', question
    assert console.value("s.params.items") == "['a', 'b']"
    console.ok(question["command"])
    assert console.value("s.params.items") == "['a']"
    assert console.value("[c.name for c in s.children if c.name.startswith('cell')]") == "['cell0']"


RENAMING = '''
@ff.component
def ends(c, prefix: str = "cell", n: float = 2):
    for i in range(int(n)):
        c.add(Rect(w=c.w, h=40, name=f"{prefix}{i}"), at=(0, i * 60))
    c.port("input", at=(0, c.h / 2))
    c.port("output", child=f"{prefix}0", anchor="right")
    if n > 2:
        c.port("extra", at=(c.w, c.h))
'''


def test_ports_by_child_name_survive_renamed_children(console):
    console.ok(RENAMING)
    console.ok("s = Component(ends, x=100, y=100, w=200, h=200, n=3, name='s')")
    assert console.value("tuple(s.ports['output'])") in ("(300, 120)", "(300.0, 120.0)")
    console.ok("a = Arrow((0, 0), (10, 10), name='a')")
    console.ok("a.start = s.ports.input.ref")
    console.ok("a.end = s.ports.output.ref")
    # The generator renames its children and keeps its ports: the arrow stays attached.
    console.ok("s.params.prefix = 'box'")
    assert console.value("[c.name for c in s.children]") == "['box0', 'box1', 'box2']"
    assert console.value("tuple(a.end)") in ("(300, 120)", "(300.0, 120.0)")


def test_removing_a_used_port_is_refused_unless_forced(console):
    console.ok(RENAMING)
    console.ok("s = Component(ends, x=100, y=100, w=200, h=200, n=3, name='s')")
    console.ok("a = Arrow((0, 0), (10, 10), name='a')")
    console.ok("a.end = s.ports.extra.ref")
    text = " ".join(errors(console.run("s.params.n = 2")))
    assert "a.end -> s.ports.extra" in text and "force=True" in text, text
    assert float(console.value("s.params.n")) == 3
    console.ok("s.params.update(n=2, force=True)")
    assert console.value("list(s.ports)") == "['input', 'output']"


def test_a_port_named_like_a_python_keyword_is_refused_by_name(console):
    # Port and parameter names are identifiers that are not Python keywords (recorded in
    # programmable-components-validation.md), so `s.ports.input` always works.
    console.ok(
        "@ff.component\ndef kw(c):\n    c.add(Rect(w=10, h=10, name='body'), at=(0, 0))\n"
        "    c.port('in', at=(0, 0))\n"
    )
    text = " ".join(errors(console.run("s = Component(kw, x=0, y=0, w=10, h=10, name='s')")))
    assert '"in" is not a valid name' in text, text


MEASURED = '''
@ff.component
def measured(c, size: float = 40.0):
    w, h = c.measure("Hello", size=size, weight="bold")
    text = Text("Hello", name="word")
    text.size = size
    text.weight = "bold"
    c.add(Rect(w=w, h=h, name="box"), at=(0, 0))
    c.add(text, at=(0, h))
'''


def test_measure_takes_the_size_and_font_of_a_text(console):
    console.ok(MEASURED)
    console.ok("s = Component(measured, x=0, y=0, w=400, h=200, name='s')")
    # A rect stores hundredths of a pixel and a text's size is not rounded; how many decimals
    # the text has depends on the machine's fonts. 33.33 gives it more than two here.
    for size in (40, 33.33):
        console.ok(f"s.params.size = {size}")
        box, word = ast.literal_eval(console.value("[(e.w, e.h) for e in s.children]"))
        assert box == pytest.approx(word, abs=0.006), (size, box, word)
    small = console.value("s.children[0].w")
    console.ok("s.params.size = 20")
    assert float(console.value("s.children[0].w")) < float(small)


def test_measure_names_an_argument_it_does_not_take(console):
    console.ok("@ff.component\ndef bad(c):\n    c.measure('x', colour='red')\n")
    text = " ".join(errors(console.run("Component(bad, x=0, y=0, w=100, h=100)")))
    assert "c.measure() has no argument 'colour'; it takes style, size, font, weight, italic" in text, text


# ----- Choice parameters (feature 035) -----

QUBIT = '''
from typing import Literal

@ff.component
def qubit(c, axis: Literal["", "x", "y", "z", "h"] = "", angle: float = 0.0):
    c.add(Rect(w=10, h=10, name=f"r_{axis or 'none'}"), at=(0, 0))
'''


def test_a_literal_declares_a_choice_parameter(console):
    console.ok(QUBIT)
    console.ok("s = Component(qubit, x=0, y=0, w=100, h=50, name='s', axis='x')")
    assert console.value("s.params.axis.choices") == "('', 'x', 'y', 'z', 'h')"
    assert console.value("s.params.angle.choices") == "()"
    assert console.value("[c.name for c in s.children]") == "['r_x']"


def test_a_bad_literal_declaration_is_refused_by_name(console):
    for source in (
        'def bad(c, a: Literal[1, 2] = 1): pass',
        'def bad(c, a: Literal["a", "b"] = "q"): pass',
    ):
        text = errors(console.run("from typing import Literal\n@ff.component\n" + source))[0]
        assert "TypeError" in text and "'a'" in text


def test_an_unlisted_choice_is_refused_and_changes_nothing(console):
    console.ok(QUBIT)
    console.ok("s = Component(qubit, x=0, y=0, w=100, h=50, name='s', axis='x')")
    text = errors(console.run("s.params.axis = 'diag'"))[0]
    assert "parameter axis: 'diag' is not one of" in text
    assert console.value("s.params.axis") == "'x'"
    console.ok("s.params.axis = 'z'")
    assert console.value("s.params.axis") == "'z'"


def test_a_choice_can_be_keyed_with_listed_values_only(console):
    console.ok(QUBIT)
    console.ok("s = Component(qubit, x=0, y=0, w=100, h=50, name='s', axis='x')")
    text = errors(console.run("s.params.axis.key('diag', at=1)"))[0]
    assert "is not one of" in text
    console.ok("s.params.axis.key('z', at=1)")
    assert console.value("s.params.axis.definition()").startswith("Keys")


# ----- Outputs (feature 035) -----

GATE = '''
@ff.component
def gate(c, angle: float = 90.0):
    c.add(Rect(w=10, h=10, name="r"), at=(0, 0))
    c.output("theta", angle)
    c.output("label", "a")
    c.output("on_axis", True)
'''


def test_outputs_are_reported_and_read_back_at_the_playhead(console):
    console.ok(GATE)
    console.ok("s = Component(gate, x=0, y=0, w=100, h=50, name='s', angle=45)")
    assert console.value("s.outputs.theta") == "45.0"
    assert console.value("s.outputs.label") == "'a'"
    assert console.value("s.outputs.on_axis") == "True"
    assert console.value("list(s.outputs)") == "['label', 'on_axis', 'theta']"
    assert console.value("s.outputs") == "Outputs(label='a', on_axis=True, theta=45.0)"
    console.ok("s.params.angle = 10")
    assert console.value("s.outputs.theta") == "10.0"


def test_outputs_are_read_only_and_unknown_names_say_what_exists(console):
    console.ok(GATE)
    console.ok("s = Component(gate, x=0, y=0, w=100, h=50, name='s')")
    text = errors(console.run("s.outputs.theta = 1"))[0]
    assert "outputs are read-only" in text
    text = errors(console.run("s.outputs.nope"))[0]
    assert "has no output 'nope'" in text and "theta" in text


def test_a_bad_output_fails_the_run_and_keeps_the_previous_output(console):
    for body, message in (
        ('c.output("a", 1); c.output("a", 2)', "already an output named 'a'"),
        ('c.output("previous", 1)', "not a valid output name"),
        ('c.output("at_end", 1)', "not a valid output name"),
        ('c.output("a", float("nan"))', "must be a number, bool, string or color"),
        ('c.output("a", [1, 2])', "must be a number, bool, string or color"),
    ):
        console.ok(f"@ff.component\ndef bad(c):\n    c.add(Rect(w=1, h=1, name='r'), at=(0, 0))\n    {body}\n")
        text = errors(console.run("s = Component(bad, x=0, y=0, w=10, h=10, name='s')"))
        assert any(message in line for line in text), (body, text)


def test_outputs_are_readable_from_expressions(console):
    console.ok(GATE)
    console.ok("s = Component(gate, x=0, y=0, w=100, h=50, name='s', angle=30)")
    console.ok("r = Rect(w=10, h=10, name='reader')")
    console.ok("r.x = expr('s.outputs.theta')")
    assert float(console.value("r.x")) == 30.0


# ----- Carry (feature 035) -----

TURN = '''
@ff.component
def turn(c, theta: float = 0.0, angle: float = 90.0):
    c.add(Rect(w=10, h=10, name="r"), at=(0, 0))
    c.output("theta", theta + angle)
'''


def test_a_carry_is_set_read_and_removed_and_leaves_the_value_alone(console):
    console.ok(TURN)
    console.ok("s = Component(turn, x=0, y=0, w=100, h=50, name='s', theta=5)")
    assert console.value("s.params.theta.carry") == "None"
    console.ok('s.params.theta.carry = expr("self.outputs.previous.theta")')
    assert "self.outputs.previous.theta" in console.value("s.params.theta.carry")
    # Setting the value keeps the carry, and removing the carry keeps the value.
    console.ok("s.params.theta = 7")
    assert "self.outputs.previous.theta" in console.value("s.params.theta.carry")
    console.ok("s.params.theta.carry = None")
    assert console.value("s.params.theta.carry") == "None"
    assert float(console.value("s.params.theta")) == 7.0


def test_a_carry_without_an_earlier_segment_reading_is_refused(console):
    console.ok(TURN)
    console.ok("s = Component(turn, x=0, y=0, w=100, h=50, name='s')")
    text = errors(console.run('s.params.theta.carry = expr("self.outputs.theta")'))[0]
    assert "a carry reads an earlier segment" in text
    assert console.value("s.params.theta.carry") == "None"
