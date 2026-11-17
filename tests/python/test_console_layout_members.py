"""Console members added for the creation tools and layout GUI (feature 010, research R-08)."""


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


def segments(console) -> int:
    return int(console.value("len(scene.segments)"))


# ---- group.add_item() ----------------------------------------------------------------------


def test_add_item_copies_the_last_childs_kind_and_style(console):
    console.ok(
        "col = Column(Rect(w=80, h=40, fill='#ff0000'), Rect(w=80, h=40, fill='#00ff00'), gap=10)"
    )
    console.ok("item = col.add_item()")
    assert console.value("item.kind") == "'rect'"
    assert console.value("item.fill") == "'#00ff00ff'"
    assert console.value("len(col.children)") == "3"
    assert console.value("col.children[2] == item") == "True"


def test_add_item_text_takes_the_last_texts_style_and_new_words(console):
    console.ok("col = Column(Text('One'), Text(\"<text color='red'>Two</text>\"))")
    console.ok("col.children[1].size = 60")
    console.ok("item = col.add_item('Three')")
    assert console.value("item.kind") == "'text'"
    assert console.value("item.markup") == "'Three'"
    assert console.value("item.size") == "60"


def test_add_item_is_born_one_segment_after_the_last_child(console):
    console.ok("cue(); cue(); cue()")
    console.ok("col = Column(Text('A'), Text('B')); col.children[1].born = 2")
    console.ok("item = col.add_item('C')")
    assert console.value("item.born") == "3"
    assert segments(console) == 4


def test_add_item_adds_a_cue_when_the_last_child_is_born_in_the_last_segment(console):
    console.ok("cue()")
    console.ok("col = Column(Text('A'), Text('B')); col.children[1].born = 2")
    assert segments(console) == 2
    console.ok("item = col.add_item('C')")
    assert console.value("item.born") == "3"
    assert segments(console) == 3
    # The cue and the child are one undo step.
    console.ok("undo()")
    assert segments(console) == 2
    assert console.value("len(col.children)") == "2"


def test_add_item_after_a_child_alive_everywhere_is_alive_everywhere(console):
    console.ok("col = Column(Rect(w=50, h=50))")
    console.ok("item = col.add_item()")
    assert console.value("item.born") == "None"


def test_add_item_in_an_empty_group_makes_default_text(console):
    console.ok("col = Column(Rect(w=50, h=50)); r = col.children[0]; col.remove(r); r.delete()")
    console.ok("item = col.add_item('First')")
    assert console.value("item.kind") == "'text'"
    # The default style is copied in when the text is created (feature 015).
    assert console.value("item.size") == "48"
    assert console.value("item.born") == "None"
    lines = console.run("col.add_item()")
    assert any("text is empty" in e for e in errors(lines))


def test_add_item_refuses_empty_text_and_selects_the_child(console):
    console.ok("col = Column(Text('A'))")
    lines = console.run("col.add_item()")
    assert any("text is empty" in e for e in errors(lines))
    lines = console.ok("col.add_item('B')")
    assert console.state["selection"] == ["text2"] or "text2" in str(console.state["selection"])


def test_add_item_is_one_undo_step(console):
    console.ok("col = Column(Rect(w=50, h=50), Rect(w=50, h=50))")
    console.ok("col.add_item()")
    console.ok("undo()")
    assert console.value("len(col.children)") == "2"


# ---- group.remove() --------------------------------------------------------------------------


def bounds(console, name):
    text = console.value(f"({name}.left.x, {name}.top.y, {name}.right.x, {name}.bottom.y)")
    return tuple(round(float(v), 1) for v in text.strip("()").split(","))


def test_remove_keeps_the_child_where_it_is_after_the_group(console):
    console.ok("a = Rect(w=80, h=40); col = Column(Rect(w=80, h=40), a, gap=10, x=100, y=100)")
    before = bounds(console, "a")
    console.ok("col.remove(a)")
    assert console.value("a.parent") == "None"
    assert bounds(console, "a") == before
    assert console.value("len(col.children)") == "1"
    order = eval(console.value("[e.id for e in scene.elements]"))
    assert order.index(console.value("a.id").strip("'")) == order.index("column1") + 1
    console.ok("undo()")
    assert console.value("a.parent") == "<group column1>"


def test_remove_refuses_an_element_that_is_not_a_child(console):
    console.ok("col = Column(Rect(w=80, h=40)); other = Rect(x=500, y=500)")
    lines = console.run("col.remove(other)")
    assert any("a child of column1" in e for e in errors(lines))


# ---- Row() and Column() of placed elements --------------------------------------------------


def test_wrapping_placed_elements_in_a_free_group_stays_in_that_group(console):
    console.ok("a = Rect(x=100, y=100, w=50, h=50); b = Rect(x=100, y=200, w=50, h=50)")
    console.ok("g = Group(a, b, Rect(x=400, y=400, w=20, h=20))")
    console.ok("col = Column(a, b, gap=10)")
    assert console.value("col.parent") == "<group group1>"
    assert console.value("a.parent") == "<group column1>"
    assert bounds(console, "a")[:2] == (100.0, 100.0)


def test_wrapping_elements_with_different_parents_takes_them_to_the_top_level(console):
    console.ok("a = Rect(x=100, y=100, w=50, h=50); g = Group(Rect(x=400, y=400, w=50, h=50), Rect(x=600, y=400, w=20, h=20))")
    console.ok("b = g.children[0]; col = Column(a, b, gap=10)")
    assert console.value("col.parent") == "None"
    assert console.value("a.parent") == "<group column1>"
    assert console.value("b.parent") == "<group column1>"
    assert console.value("len(g.children)") == "1"
    assert bounds(console, "col")[:2] == (100.0, 100.0)
    console.ok("undo()")
    assert console.value("b.parent") == "<group group1>"


def test_wrapping_children_of_a_column_takes_the_first_slot(console):
    console.ok("a, b, c, d = Rect(w=50, h=50), Rect(w=50, h=50), Rect(w=50, h=50), Rect(w=50, h=50)")
    console.ok("outer = Column(a, b, c, d)")
    console.ok("inner = Row(b, c, gap=5)")
    assert console.value("inner.parent") == "<group column1>"
    assert console.value("[e.id for e in outer.children]") == "['rect1', 'row1', 'rect4']"
    assert console.value("[e.id for e in inner.children]") == "['rect2', 'rect3']"
    console.ok("undo()")
    assert console.value("len(outer.children)") == "4"


def test_wrapping_then_adding_children_of_a_column_keeps_the_new_column_inside(console):
    console.ok("a, b, c = Rect(w=50, h=50), Rect(w=50, h=50), Rect(w=50, h=50)")
    console.ok("outer = Column(a, b, c)")
    console.ok("outer.add(Column(b, c))")
    assert console.value("[e.id for e in outer.children]") == "['rect1', 'column2']"
    console.ok("outer.add(a)")
    assert console.value("[e.id for e in outer.children]") == "['rect1', 'column2']"


def test_new_elements_and_positions_behave_as_before(console):
    console.ok("col = Column(Rect(w=50, h=50), Rect(w=50, h=50), x=10, y=20)")
    assert console.value("(col.x, col.y)") == "(10, 20)"
    assert console.value("col.parent") == "None"


# ---- grid() ------------------------------------------------------------------------------------


def tops_lefts(console, ids):
    return [bounds(console, i)[:2] for i in ids]


def test_grid_arranges_a_collection_in_reading_order(console):
    console.ok("for i in range(4): Rect(x=500 - i * 100, y=300 + i * 10, w=80, h=60)")
    console.ok("grid(scene.pick('rect1', 'rect2', 'rect3', 'rect4'), 2, 2, gap=(30, 20), at=(100, 100))")
    # Reading order is by top then left: rect1 (y 300) first … rect4 (y 330) last.
    assert tops_lefts(console, ["rect1", "rect2", "rect3", "rect4"]) == [
        (100.0, 100.0), (210.0, 100.0), (100.0, 180.0), (210.0, 180.0),
    ]


def test_grid_by_id_and_down_columns(console):
    console.ok("for i in range(4): Rect(x=i * 100, y=500, w=80, h=60)")
    console.ok("grid(scene.pick('rect3', 'rect1', 'rect4', 'rect2'), 2, 2, at=(0, 0), order='columns', by='id')")
    assert tops_lefts(console, ["rect1", "rect2", "rect3", "rect4"]) == [
        (0.0, 0.0), (0.0, 60.0), (80.0, 0.0), (80.0, 60.0),
    ]


def test_grid_adds_rows_for_more_elements_and_uses_the_current_top_left(console):
    console.ok("for i in range(5): Rect(x=200 + i * 50, y=100 + i * 50, w=40, h=40)")
    cells = console.value("len(grid(scene.pick(*[f'rect{i}' for i in range(1, 6)]), 2, 1))")
    assert cells == "5"
    assert bounds(console, "rect5")[:2] == (200.0, 180.0)


def test_grid_cell_size_and_wrapping_in_a_group(console):
    console.ok("a = Rect(x=0, y=0, w=50, h=50); b = Rect(x=300, y=0, w=50, h=50)")
    console.ok("grid(scene.pick('rect1', 'rect2'), 2, 1, cell=(200, 100), at=(0, 0), group=True)")
    assert bounds(console, "rect2")[:2] == (200.0, 0.0)
    assert console.value("rect1.parent.name") == "'grid1'"
    console.ok("c = Rect(x=0, y=500, w=10, h=10); d = Rect(x=50, y=500, w=10, h=10)")
    console.ok("grid(scene.pick('rect3', 'rect4'), 2, group='tiles')")
    assert console.value("rect3.parent.name") == "'tiles'"


def test_grid_refuses_children_of_a_row_or_column(console):
    console.ok("col = Column(Rect(w=50, h=50), Rect(w=50, h=50)); r = Rect(x=500, y=500)")
    lines = console.run("grid(scene.pick('rect1', 'rect3'), 2)")
    assert any("column1 places its children; take rect1 out first" in e for e in errors(lines))


def test_grid_copies_a_template_as_before(console):
    console.ok("t = Rect(x=50, y=50, w=40, h=30)")
    cells = console.value("[c.id for c in grid(t, 3, 2, gap=10)]")
    assert cells == "['rect1', 'rect2', 'rect3', 'rect4', 'rect5', 'rect6']"
    assert bounds(console, "rect1")[:2] == (0.0, 0.0)
    assert bounds(console, "rect6")[:2] == (100.0, 40.0)


def test_grid_is_one_undo_step(console):
    console.ok("for i in range(3): Rect(x=i * 300, y=i * 100, w=50, h=50)")
    before = tops_lefts(console, ["rect1", "rect2", "rect3"])
    console.ok("grid(scene.pick('rect1', 'rect2', 'rect3'), 3, at=(0, 0), group=True)")
    console.ok("undo()")
    assert tops_lefts(console, ["rect1", "rect2", "rect3"]) == before
    assert console.value("rect1.parent") == "None"


def test_arrange_grid_still_works(console):
    console.ok("for i in range(4): Rect(x=i * 300, y=0, w=50, h=50)")
    console.ok("scene.pick('rect1', 'rect2', 'rect3', 'rect4').arrange_grid(2, gap=10, at=(0, 0))")
    assert tops_lefts(console, ["rect1", "rect4"]) == [(0.0, 0.0), (60.0, 60.0)]


# ---- stagger_births(fade=) --------------------------------------------------------------------


def test_stagger_with_fade_writes_the_same_keys_as_fade_in(console):
    console.ok("cue(); cue()")
    console.ok("a = Rect(x=0, y=0, w=50, h=50); b = Rect(x=0, y=100, w=50, h=50)")
    console.ok("scene.pick('rect1', 'rect2').stagger_births(start=2, fade=0.5)")
    assert console.value("(rect1.born, rect2.born)") == "(2, 3)"
    assert console.value("(rect1.fade_in, rect2.fade_in)") == "(0.5, 0.5)"


def test_stagger_without_fade_adds_none(console):
    console.ok("cue()")
    console.ok("a = Rect(x=0, y=0, w=50, h=50); b = Rect(x=0, y=100, w=50, h=50)")
    console.ok("scene.pick('rect1', 'rect2').stagger_births(start=1, fade=0)")
    assert console.value("(rect1.fade_in, rect2.fade_in)") == "(None, None)"


def test_stagger_still_refuses_too_few_segments(console):
    console.ok("a = Rect(x=0, y=0); b = Rect(x=0, y=200); c = Rect(x=0, y=400)")
    lines = console.run("scene.pick('rect1', 'rect2', 'rect3').stagger_births(start=1, fade=0.3)")
    assert any("2 more segments are needed" in e for e in errors(lines))
