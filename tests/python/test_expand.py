"""`expand()` makes an element fill its parent."""

from conftest import ConsoleClient

errors = ConsoleClient.error_texts


def test_a_top_level_rectangle_fills_the_slide(console):
    console.ok("r = Rect(x=300, y=200, w=100, h=50)")
    console.ok("r.expand()")
    assert console.value("(r.x, r.y)") == "(0, 0)"
    assert console.value("(r.w, r.h)") == "(1920, 1080)"


def test_a_child_fills_its_group(console):
    console.ok("r = Rect(x=10, y=10, w=100, h=50)")
    console.ok('g = Group(r, w=400, h=300)')
    console.ok("r.expand()")
    assert console.value("(r.x, r.y, r.w, r.h)") == "(0, 0, 400, 300)"


def test_expand_is_one_undo_step(console):
    console.ok("r = Rect(x=300, y=200, w=100, h=50)")
    console.ok("r.expand()")
    console.ok("undo()")
    assert console.value("(r.x, r.y, r.w, r.h)") == "(300, 200, 100, 50)"


def test_content_sized_elements_refuse_and_change_nothing(console):
    console.ok('t = Text("hi", x=5, y=6)')
    assert errors(console.run("t.expand()"))
    assert console.value("(t.x, t.y)") == "(5, 6)"


def test_a_collection_expands_every_element(console):
    console.ok("a = Rect(x=1, y=2, w=10, h=10); b = Ellipse(x=3, y=4, w=10, h=10)")
    console.ok("Collection([a, b]).expand()")
    assert console.value("(a.x, a.w, b.y, b.h)") == "(0, 1920, 0, 1080)"
    console.ok("undo()")
    assert console.value("(a.x, b.y)") == "(1, 4)"


def test_a_child_fills_a_group_away_from_the_origin(console):
    console.ok("r = Rect(x=10, y=10, w=100, h=50)")
    console.ok("g = Group(r, w=400, h=300); g.place(500, 300)")
    console.ok("r.expand()")
    assert console.value("(r.x, r.y, r.w, r.h)") == "(500, 300, 400, 300)"
    console.ok("undo()")
    assert console.value("(r.x, r.y, r.w, r.h)") == "(510, 310, 100, 50)"


def test_a_child_of_a_rotated_group_sits_at_its_corner(console):
    console.ok("r = Rect(x=10, y=10, w=100, h=50)")
    console.ok("g = Group(r, w=400, h=300); g.place(500, 300); g.rotation = 90")
    console.ok("r.expand()")
    assert console.value("(r.x, r.y) == (g.x, g.y)") == "True"


def test_a_child_of_a_column_is_refused_and_unchanged(console):
    console.ok("c = Column(Rect(w=50, h=50), Rect(w=50, h=50))")
    console.ok("r = c.children[0]")
    refused = errors(console.run("r.expand()"))
    assert "In a row or column, use stretch across instead." in str(refused)
    assert console.value("(r.w, r.h)") == "(50, 50)"


def test_a_run_inside_a_component_gives_the_components_reason(console):
    console.ok(
        "@ff2.component\ndef boxed(c):\n"
        "    c.add(Column(Rect(w=10, h=10, name='cell'), name='col'), at=(0, 0))\n"
    )
    console.ok("s = Component(boxed, w=100, h=100, name='s')")
    refused = str(errors(console.run("s.col.children[0].expand()")))
    assert "the inside of component s changes only through its parameters" in refused
