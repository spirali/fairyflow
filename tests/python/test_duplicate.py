"""`duplicate()` on elements and collections (feature 016, US1)."""


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


def ids(console, expression):
    return console.value(f"[e.id for e in {expression}]")


def test_an_element_is_copied_right_after_itself_with_its_look_and_keys(console):
    console.ok("a = Rect(100, 50, 200, 80, fill='red', stroke='blue', stroke_width=3)")
    console.ok("b = Rect(0, 0, 10, 10)")
    console.ok("a.key(x=100, at=0); a.key(x=500, at=1)")
    console.ok("copy = a.duplicate()")
    assert console.value("copy.id") == "'rect3'"
    assert ids(console, "scene.elements") == "['rect1', 'rect3', 'rect2']"
    assert console.value("(copy.fill, copy.stroke, copy.w, copy.h)") == console.value(
        "(a.fill, a.stroke, a.w, a.h)"
    )
    assert console.value("(copy.x, copy.y)") == console.value("(a.x, a.y)")
    assert console.value("copy.keys('x')") == console.value("a.keys('x')")
    assert console.value("[e.id for e in sel]") == "['rect3']"


def test_one_cell_is_one_undo_step(console):
    console.ok("a = Rect(100, 50, 200, 80)")
    console.ok("a.duplicate()")
    assert console.value("len(scene.elements)") == "2"
    console.ok("undo()")
    assert console.value("len(scene.elements)") == "1"


def test_a_collection_copies_each_element_after_itself_in_its_own_parent(console):
    console.ok("a = Rect(0, 0, 10, 10); b = Rect(20, 0, 10, 10)")
    console.ok("g = Group(Rect(40, 0, 10, 10), Rect(60, 0, 10, 10))")
    console.ok("copies = Collection([a, g.children[0]]).duplicate()")
    assert console.value("len(copies)") == "2"
    first = console.value("copies[0].id").strip("'")
    assert ids(console, "scene.elements") == f"['rect1', '{first}', 'rect2', 'group1']"
    assert console.value("len(g.children)") == "3"
    assert console.value("g.children[1].id == copies[1].id") == "True"
    assert console.value("len(sel)") == "2"
    console.ok("undo()")
    assert console.value("len(scene.all_elements)") == "5"


def test_a_group_copies_its_whole_subtree_with_new_ids(console):
    console.ok("g = Group(Rect(0, 0, 10, 10), Text('hi'))")
    console.ok("c = g.duplicate()")
    assert console.value("len(c.children)") == "2"
    assert console.value("c.id != g.id and c.children[0].id != g.children[0].id") == "True"
    assert console.value("len(scene.all_elements)") == "6"


def test_a_copy_in_a_column_takes_the_next_slot(console):
    console.ok("col = Column(Rect(w=100, h=40), Rect(w=100, h=40), gap=10)")
    console.ok("c = col.children[0].duplicate()")
    assert console.value("[x.id for x in col.children].index(c.id)") == "1"
    assert console.value("len(col.children)") == "3"


def test_a_copy_does_not_take_the_name_and_says_nothing_about_it(console):
    console.ok("a = Rect(0, 0, 10, 10, name='title')")
    lines = console.ok("c = a.duplicate()")
    assert console.value("c.name") == "None"
    assert console.value("a.name") == "'title'"
    assert not any(line["kind"] == "output" for line in lines)


def test_relations_among_the_duplicated_elements_follow_the_copies(console):
    console.ok("box = Rect(0, 0, 100, 50)")
    console.ok("note = Text('hi'); note.left = box.right + (10, 0)")
    console.ok("both = Collection([box, note]).duplicate()")
    console.ok("both[0].move(0, 300)")
    # The copied note still sits right of the copied box, not of the original.
    assert console.value("round(both[1].left.x - both[0].right.x)") == "10"
    assert console.value("round(note.left.x - box.right.x)") == "10"
    # Duplicating the note alone keeps it attached to the box.
    console.ok("alone = note.duplicate()")
    console.ok("box.move(0, 100)")
    assert console.value("round(alone.left.x - box.right.x)") == "10"


def test_the_drawings_argument_is_checked_and_nothing_changes(console):
    console.ok("a = Rect(0, 0, 10, 10)")
    lines = console.run("a.duplicate(drawings='x')")
    assert errors(lines) == [
        "ValueError: rect1.duplicate(): drawings must be \"copy\" or \"share\", not 'x'"
    ]
    assert console.value("len(scene.elements)") == "1"
