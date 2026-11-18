"""Painting order: `send_forward()`, `send_backward()`, `send_to_front()`, `send_to_back()`,
`index` and `scene.add()` (feature 016, US3 and US4)."""


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


def order(console, expression="scene.elements"):
    return console.value(f"[e.id for e in {expression}]")


def four(console):
    console.ok("a, b, c, d = [Rect(i * 20, 0, 10, 10) for i in range(4)]")


def test_each_member_moves_one_element_at_the_top_level(console):
    four(console)
    console.ok("b.send_forward()")
    assert order(console) == "['rect1', 'rect3', 'rect2', 'rect4']"
    console.ok("b.send_backward()")
    assert order(console) == "['rect1', 'rect2', 'rect3', 'rect4']"
    console.ok("b.send_to_front()")
    assert order(console) == "['rect1', 'rect3', 'rect4', 'rect2']"
    console.ok("b.send_to_back()")
    assert order(console) == "['rect2', 'rect1', 'rect3', 'rect4']"


def test_each_member_works_inside_a_group_too(console):
    console.ok("g = Group(Rect(0, 0, 5, 5), Rect(10, 0, 5, 5), Rect(20, 0, 5, 5))")
    console.ok("g.children[0].send_to_front()")
    assert order(console, "g.children") == "['rect2', 'rect3', 'rect1']"
    console.ok("g.children[2].send_backward()")
    assert order(console, "g.children") == "['rect2', 'rect1', 'rect3']"


def test_index_reads_and_sets_the_position(console):
    four(console)
    assert console.value("(a.index, d.index)") == "(0, 3)"
    console.ok("d.index = 1")
    assert order(console) == "['rect1', 'rect4', 'rect2', 'rect3']"
    assert console.value("d.index") == "1"


def test_index_out_of_range_is_refused_and_changes_nothing(console):
    four(console)
    lines = console.run("a.index = 9")
    assert errors(lines) == ["ValueError: rect1.index: must be 0–3, not 9"]
    assert order(console) == "['rect1', 'rect2', 'rect3', 'rect4']"


def test_the_edge_changes_nothing_and_makes_no_undo_step(console):
    four(console)
    lines = console.run("d.send_forward(); a.send_backward(); d.send_to_front(); a.send_to_back()")
    assert errors(lines) == [] and [x for x in lines if x["kind"] == "output"] == []
    # The last undo step is still the creation of the four rectangles, all in one cell.
    console.ok("undo()")
    assert console.value("len(scene.elements)") == "0"


def test_a_block_of_siblings_moves_one_place_and_keeps_its_order(console):
    four(console)
    console.ok("Collection([b, c]).send_forward()")
    assert order(console) == "['rect1', 'rect4', 'rect2', 'rect3']"
    # Pressed again, the block is at the end and stays put.
    console.ok("Collection([b, c]).send_forward()")
    assert order(console) == "['rect1', 'rect4', 'rect2', 'rect3']"


def test_an_element_at_the_edge_does_not_block_the_others(console):
    four(console)
    console.ok("Collection([a, c]).send_backward()")
    assert order(console) == "['rect1', 'rect3', 'rect2', 'rect4']"


def test_a_collection_moves_to_the_ends_keeping_its_order(console):
    four(console)
    console.ok("Collection([b, a]).send_to_front()")
    assert order(console) == "['rect3', 'rect4', 'rect1', 'rect2']"
    console.ok("Collection([d, c]).send_to_back()")
    assert order(console) == "['rect3', 'rect4', 'rect1', 'rect2']"


def test_elements_in_different_parents_move_only_within_their_own_parent(console):
    console.ok("a = Rect(0, 0, 5, 5); b = Rect(10, 0, 5, 5)")
    console.ok("g = Group(Rect(0, 0, 5, 5), Rect(10, 0, 5, 5)); g.children[0].name = 'inner'")
    console.ok("Collection([a, inner]).send_to_front()")
    assert order(console) == "['rect2', 'group1', 'rect1']"
    assert order(console, "g.children") == "['rect4', 'rect3']"
    console.ok("undo()")
    assert order(console) == "['rect1', 'rect2', 'group1']"
    assert order(console, "g.children") == "['rect3', 'rect4']"


def test_in_a_column_the_order_is_the_slot(console):
    console.ok("col = Column(Text('one'), Text('two'), Text('three'))")
    first = console.value("col.children[0].y")
    console.ok("col.children[0].send_forward()")
    assert console.value("[c.markup for c in col.children]") == "['two', 'one', 'three']"
    assert console.value("col.children[1].y") == first or float(console.value("col.children[1].y")) > float(first)


def test_a_relation_is_kept_when_the_order_changes(console):
    console.ok("a = Rect(0, 0, 100, 50); n = Text('x'); n.left = a.right + (10, 0)")
    before = console.value("(n.x, n.y)")
    console.ok("n.send_to_back()")
    assert console.value("(n.x, n.y)") == before


def test_scene_add_moves_an_element_out_of_a_group_and_keeps_its_place(console):
    console.ok("g = Group(Rect(100, 100, 50, 50), Rect(200, 100, 50, 50))")
    console.ok("inner = g.children[1]")
    before = console.value("(inner.x, inner.y, inner.w, inner.h)")
    console.ok("scene.add(inner, 0)")
    assert order(console) == "['rect2', 'group1']"
    assert console.value("(inner.x, inner.y, inner.w, inner.h)") == before
    assert console.value("len(g.children)") == "1"


def test_scene_add_without_an_index_goes_last_and_a_top_level_element_just_moves(console):
    console.ok("g = Group(Rect(100, 100, 50, 50)); r = Rect(0, 0, 5, 5)")
    console.ok("scene.add(g.children[0])")
    assert order(console) == "['group1', 'rect2', 'rect1']"
    console.ok("scene.add(r, 0)")
    assert order(console) == "['rect2', 'group1', 'rect1']"
