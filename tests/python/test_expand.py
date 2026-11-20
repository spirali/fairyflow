"""`expand()` makes an element fill its parent."""


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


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
