"""User Story 8: names and paths (feature 017)."""

from test_console_api import errors


def card(console):
    console.ok("card = Group(Rect(w=10, h=10), Rect(w=20, h=20, x=50, y=0), name='card', x=0, y=0)")


def test_children_are_reached_by_name_path_and_scene_lookup(console):
    card(console)
    # An element nobody named has no name; the console reaches it by its ID.
    assert console.value("card.children[0].name") == "None"
    console.ok("card.rect1.x = 10")
    assert console.value("card.rect1.x") == "10"
    assert console.value("scene['card.rect1'].x") == "10"
    assert console.value("card.rect2.full_name") == "'ids.rect2'"
    console.ok("card.rect2.name = 'second'")
    assert console.value("card.second.full_name") == "'card.second'"
    assert console.value("scene['card'].kind") == "'group'"


def test_a_name_that_is_not_there_says_so(console):
    card(console)
    assert "no element called" in errors(console.run("scene['card.nope']"))[0]
    assert "no attribute" in errors(console.run("card.nope"))[0]


def test_an_element_named_like_a_builtin_does_not_break_it(console):
    console.ok("Rect(name='print')")
    lines = console.ok("print('still prints')")
    assert any("still prints" in line["text"] for line in lines)


def test_assigning_a_variable_shadows_the_element_and_the_path_still_works(console):
    card(console)
    console.ok("rect1 = 5")
    assert console.value("rect1") == "5"
    assert console.value("card.rect1.x") == console.value("card.children[0].x")


def test_functions_can_read_elements(console):
    card(console)
    console.ok("def f(): return card.x")
    assert console.value("f()") == "0"


def test_renaming_checks_reserved_names_and_siblings(console):
    card(console)
    # An element member (`scene`) and a language function (`max`) are reserved.
    assert errors(console.run("card.rect1.name = 'max'"))
    assert errors(console.run("card.rect1.name = 'scene'"))
    # A console global (`gradient`) is reserved too (feature 033).
    assert errors(console.run("card.rect1.name = 'gradient'"))
    console.ok("card.rect1.name = 'first'")
    # A sibling's name is taken.
    assert errors(console.run("card.rect2.name = 'first'"))


def test_every_public_element_member_is_reserved():
    from fairyflow import _native
    from fairyflow.console import api

    reserved = set(_native.ConsoleDocument.reserved_names())
    missing = sorted(
        name for name in dir(api.Element) if not name.startswith("_") and name not in reserved
    )
    assert not missing, f"public Element members that a name could shadow: {missing}"


def test_renaming_rewrites_fifty_bindings_in_one_undo_step(console):
    console.ok("title = Rect(x=0, y=0, w=100, h=40, name='title')")
    console.ok("for i in range(50): Rect(name='r%d' % i).y = title.ref.bottom + i")
    console.ok("title.name = 'heading'")
    assert console.value("scene.diagnostics() if hasattr(scene, 'diagnostics') else []") == "[]"
    assert console.value("scene['r7'].definition('y')") == 'Expr("heading.bottom + 7")'
    console.ok("undo()")
    assert console.value("scene['r7'].definition('y')") == 'Expr("title.bottom + 7")'
    assert console.value("scene['title'].name") == "'title'"


def test_renaming_a_variable_rewrites_expressions_and_substitutions(console):
    console.ok("clock = Group(Rect(name='hand'), Text('at {hours}', name='readout'), name='clock', x=0, y=0)")
    console.ok("clock.vars.hours = 3")
    console.ok("clock.hand.x = clock.ref.vars.hours * 10")
    console.ok("clock.vars.hours.rename('hrs')")
    assert console.value("list(clock.vars)") == "['hrs']"
    assert console.value("clock.hand.definition('x')") == 'Expr("clock.vars.hrs * 10")'
    assert console.value("clock.readout.markup") == "'at {hrs}'"
