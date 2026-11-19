"""User Story 5: copying and pasting groups whose properties are bound (feature 017)."""

CALLOUT = """
title = Text("Title", x=100, y=40, name="title")
card = Group(
    Text("hello", x=0, y=0, name="text"),
    Rect(w=10, h=10, x=0, y=40, name="box"),
    Arrow((0, 100), (10, 110), name="arrow"),
    name="card", x=100, y=200,
)
text, box, arrow = card.children
box.w = text.ref.w + 20
box.fill = expr("mix(#ff0000, #0000ff, 0.5)")
arrow.start = box.ref.bottom_center
"""

LAST_CARD = "[e for e in project.scenes[{scene}].elements if e.name.startswith('card')][-1]"


def build(console):
    console.ok(CALLOUT)


def test_a_pasted_callout_reads_its_own_parts(console):
    build(console)
    console.ok("card.copy()")
    console.ok("copy = paste()[0]")
    assert console.value("copy.name") == "'card_2'"
    # The copy's box follows the copy's text, not the original's.
    console.ok("ctext, cbox, carrow = copy.children")
    assert console.value("cbox.definition('w')") == 'Expr("text.w + 20")'
    console.ok("ctext.markup = 'a much longer line of text'")
    assert console.value("cbox.w > box.w") == "True"


def test_every_pasted_expression_resolves_inside_its_own_copy(console):
    build(console)
    console.ok("card.copy()")
    console.ok("two = project.add_scene('two'); three = project.add_scene('three')")
    for scene in (0, 1, 2):
        console.ok(f"project.scenes[{scene}].open()")
        for _ in range(3 if scene else 4):
            # Pasting with a copy selected would nest it, so select a top-level element first.
            console.ok("[e.select() for e in project.scenes[%d].elements[:1]]" % scene)
            console.ok("paste()")
    total = 0
    for scene in range(3):
        console.ok(f"project.scenes[{scene}].open()")
        count = int(
            console.value(
                f"len([e for e in project.scenes[{scene}].elements if e.name.startswith('card')])"
            )
        )
        total += count
        for index in range(count):
            console.ok(
                f"c = [e for e in project.scenes[{scene}].elements if e.name.startswith('card')][{index}]"
            )
            # Each reference of the card's own parts reads a part of the same card.
            refs = eval(console.value("c.children[1]._references()"))
            own = eval(console.value("[x.id for x in c.children]"))
            assert refs and all(owner in own for owner in refs.values()), refs
    assert total >= 7  # the rest nested into a selected copy


def test_an_outside_reference_binds_where_it_exists_and_falls_back_elsewhere(console):
    build(console)
    console.ok("text, box, arrow = card.children")
    console.ok("box.x = title.ref.x + 5")
    console.ok("card.copy()")
    console.ok("two = project.add_scene('two')")
    console.ok("two.open()")
    console.ok("moved = paste()[0]")
    # No `title` in that scene: the position keeps the value it had at paste time.
    assert console.value("moved.children[1].x") == console.value("card.children[1].x")
    console.ok("project.scenes[0].open()")
    console.ok("again = paste()[0]")
    assert console.value("again.children[1].definition('x')") == 'Expr("title.x + 5")'


def test_pasting_next_to_a_same_named_part_renames_the_copy(console):
    console.ok("g = Group(Rect(w=10, h=10, name='box'), x=0, y=0, name='g')")
    console.ok("g.children[0].copy()")
    console.ok("g.select()")
    console.ok("paste()")
    assert console.value("sorted(c.name for c in g.children)") == "['box', 'box_2']"


def test_a_copy_that_had_to_be_renamed_reads_itself_by_its_new_name(console):
    build(console)
    console.ok("box.h = card.ref.text.w + 1")
    assert console.value("box.definition('h')") == 'Expr("card.text.w + 1")'
    console.ok("card.copy()")
    console.ok("copy = paste()[0]")
    assert console.value("copy.children[1].definition('h')") == 'Expr("card_2.text.w + 1")'
