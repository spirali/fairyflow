"""Rows, columns, sized groups and automatic placement from the console (feature 011)."""


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


def box(console, name):
    """The element's box on the slide; read through anchors, as `w` shows a relative size as such."""
    expression = (
        f"({name}.left.x, {name}.top.y, {name}.right.x - {name}.left.x, {name}.bottom.y - {name}.top.y)"
    )
    return tuple(round(float(v), 1) for v in console.value(expression).strip("()").split(","))


# ---- User Story 1: centered rows and columns without numbers ----------------------------


def test_a_column_is_centered_on_the_slide_with_its_gap(console):
    console.ok("""c = Column(Rect(w=200, h=80), Rect(w=100, h=80), gap=20)""")
    assert box(console, "c") == (860, 450, 200, 180)
    assert box(console, "c.children[0]") == (860, 450, 200, 80)
    assert box(console, "c.children[1]") == (910, 550, 100, 80)
    assert console.value("c.id") == "'column1'"
    console.ok("undo()")
    assert console.value("len(scene.elements)") == "0"


def test_a_column_stays_centered_when_a_child_grows(console):
    console.ok("c = Column(Rect(w=200, h=80), Rect(w=100, h=80), gap=20)")
    console.ok("c.children[0].w = 600")
    assert box(console, "c") == (660, 450, 600, 180)


def test_a_row_is_centered(console):
    console.ok("r = Row(Rect(w=100, h=100), Rect(w=100, h=100), gap=40)")
    assert box(console, "r") == (840, 490, 240, 100)
    assert console.value("r.id") == "'row1'"


def test_an_element_without_a_position_is_centered_and_one_with_a_position_stays(console):
    console.ok("a = Rect(w=100, h=50)")
    assert box(console, "a") == (910, 515, 100, 50)
    console.ok("b = Rect(100, 50, 20, 20)")
    assert box(console, "b") == (100, 50, 20, 20)
    assert errors(console.run("Rect(x=5)"))


def test_col_is_column_and_options_pass_through(console):
    assert console.value("Col.__func__ is Column.__func__") == "True"
    console.ok("c = Col(Rect(w=10, h=10), Rect(w=30, h=10), gap=5, align='start', name='points')")
    assert console.value("(points.gap, points.align, points.direction)") == "(5, (0, 0), 'column')"
    assert box(console, "c.children[0]") == (box(console, "c")[0], box(console, "c")[1], 10, 10)


def test_alignment_values(console):
    console.ok("g = Group(Rect(w=10, h=10))")
    assert console.value("g.align") == "(0.5, 0.5)"
    console.ok("g.align = (0, 1)")
    assert console.value("g.align") == "(0, 1)"
    console.ok("g.align = 'end'")
    assert console.value("g.align") == "(1, 1)"
    console.ok("g.align = 0.25")
    assert console.value("g.align") == "(0.25, 0.25)"
    assert errors(console.run("g.align = 'middle'"))
    assert errors(console.run("g.align = (1, 2, 3)"))


def test_moving_an_automatic_element_fixes_it_where_it_was(console):
    console.ok("a = Rect(w=100, h=50)")
    console.ok("a.move(10, 0)")
    assert box(console, "a") == (920, 515, 100, 50)
    assert "x" in console.value("a._data()")


def test_grouping_placed_elements_moves_nothing_and_ids_follow_the_constructor(console):
    console.ok("a = Rect(100, 100, 50, 50); b = Rect(300, 100, 50, 50)")
    console.ok("g = Group(a, b)")
    assert box(console, "a") == (100, 100, 50, 50)
    assert console.value("g.id") == "'group1'"
    console.ok("r = Row(Rect(400, 400, 10, 10), Rect(600, 400, 10, 10))")
    assert box(console, "r")[:2] == (400, 400)


# ---- User Story 2: a box of fixed size with content aligned inside ----------------------


def test_a_sized_card_centers_its_text_and_follows_moves_and_resizes(console):
    console.ok("card = Group(Rect(w=100, h=50), w=800, h=400, x=100, y=100)")
    assert box(console, "card") == (100, 100, 800, 400)
    assert box(console, "card.children[0]") == (450, 275, 100, 50)
    console.ok("card.move(200, 0)")
    console.ok("card.w = 1000")
    assert box(console, "card.children[0]") == (750, 275, 100, 50)


def test_padding_and_alignment_inside_a_card(console):
    console.ok("card = Group(Rect(w=100, h=50), w=800, h=400, x=100, y=100)")
    console.ok("card.padding = 40")
    console.ok("card.align = (0, 0)")
    assert box(console, "card.children[0]") == (140, 140, 100, 50)
    console.ok("card.align = 'center'")
    assert box(console, "card.children[0]") == (450, 275, 100, 50)


def test_align_to_without_a_target_aligns_in_the_sized_parent(console):
    console.ok("card = Group(Rect(w=100, h=50), w=800, h=400, x=100, y=100)")
    console.ok("t = card.children[0]")
    console.ok("t.align_to(x=1, y=0)")
    assert box(console, "t") == (800, 100, 100, 50)
    console.ok("card.w = 600")
    assert box(console, "t") == (600, 100, 100, 50)
    console.ok("t.align_to(x=0)")
    assert box(console, "t") == (100, 100, 100, 50)


def test_align_to_in_a_column_sets_only_the_cross_axis(console):
    console.ok("c = Column(Rect(w=200, h=10), Rect(w=50, h=10), x=0, y=0)")
    console.ok("c.children[1].align_to(x=1)")
    assert box(console, "c.children[1]") == (150, 10, 50, 10)
    assert errors(console.run("c.children[1].align_to(y=1)"))


def test_relating_to_an_unsized_group_names_the_fix(console):
    console.ok("g = Group(Rect(w=10, h=10, x=0, y=0), Rect(w=10, h=10, x=50, y=0))")
    lines = console.run("g.children[0].align_to(x=1, to=g)")
    assert any("give group1 a fixed size" in text for text in errors(lines))


def test_group_size_and_alignment_animate(console):
    console.ok("box = Group(Rect(w=20, h=10), w=200, h=100, x=0, y=0)")
    console.ok("cue()")
    console.ok("box.key(w=800, align=(1, 0.5), at=1)")
    assert console.value("[k[2] for k in box.keys('w')]").endswith("800]")
    assert console.value("[k[2] for k in box.keys('align_x')]").endswith("1]")
    assert errors(console.run("box.key(padding=10)"))


def test_keying_align_and_scale_by_name_keys_their_current_values(console):
    console.ok("box = Group(Rect(w=20, h=10), w=200, h=100, x=0, y=0)")
    console.ok("cue()")
    console.ok('box.key("w", "align", "scale", at=0)')
    assert console.value("[k[2] for k in box.keys('align_x')]") == "[0.5]"
    assert console.value("[k[2] for k in box.keys('scale_y')]") == "[1]"
    console.ok("box.key(w=800, align=(1, 0.5), at=1)")
    console.ok("playhead.go(2, 0.5)")
    assert box(console, "box")[2] == 500
    assert box(console, "box.children[0]")[0] == 0.75 * (500 - 20)


def test_keying_an_unsized_groups_width_fixes_it_first(console):
    console.ok("g = Group(Rect(w=30, h=10))")
    console.ok("cue()")
    console.ok("g.key(w=300, at=1)")
    assert console.value("g._data()['w']") == "30"


# ---- User Story 3: sizes relative to the parent --------------------------------------------


def test_a_background_with_padding_nests_the_padding_and_follows_the_text(console):
    console.ok("label = Group(Rect(w='fill', h='fill'), Group(Rect(w=200, h=80), padding=20), x=0, y=0)")
    assert box(console, "label.children[0]") == (0, 0, 240, 120)
    console.ok("label.children[1].children[0].w = 300")
    assert box(console, "label.children[0]") == (0, 0, 340, 120)


def test_fill_measures_the_usable_area_without_padding(console):
    console.ok("g = Group(Rect(w='fill', h='fill', fill='#334'), Rect(w=200, h=80), padding=20, x=0, y=0)")
    assert box(console, "g") == (-20, -20, 240, 120)
    assert box(console, "g.children[0]") == (0, 0, 200, 80)
    console.ok("g.children[1].w = 300")
    assert box(console, "g.children[0]") == (0, 0, 300, 80)
    assert console.value("g.children[0].w") == "rel(1)"


def test_relative_sizes_in_a_sized_group(console):
    console.ok("g = Group(Rect(w=rel(0.5), h=rel(1, -40)), w=600, h=300, x=0, y=0)")
    assert box(console, "g.children[0]")[2:] == (300, 260)
    console.ok("g.children[0].w = rel(1)")
    assert box(console, "g.children[0]")[2:] == (600, 260)
    console.ok("g.children[0].w = 100")
    assert box(console, "g.children[0]")[2:] == (100, 260)


def test_relative_sizes_are_refused_where_they_cannot_work(console):
    assert errors(console.run("Text('x', w=rel(1))"))[-1].endswith(
        "TypeError: Text(): rel() lengths are for rectangles, ellipses, images and groups"
    )
    assert "Code(): h: the size comes from the content" in errors(console.run("Code('x', h=10)"))[-1]
    assert any("fixed size" in text for text in errors(console.run("Row(Rect(w=rel(1), h=10))")))
    console.ok("t = Text('x')")
    assert errors(console.run("t.w = rel(1)"))
    console.ok("tiny = Rect(w=0.5, h=10, x=0, y=0)")
    assert box(console, "tiny")[2] == 0.5


# ---- User Story 4: one kind of container ---------------------------------------------------


def test_direction_on_and_off_keeps_children_where_expected(console):
    console.ok("a = Rect(100, 100, 50, 50); b = Rect(300, 100, 50, 50)")
    console.ok("g = Group(a, b)")
    console.ok("g.direction = 'row'")
    assert box(console, "b")[:2] == (150, 100)
    console.ok("g.direction = None")
    assert box(console, "b")[:2] == (150, 100)
    assert console.value("g.direction") == "None"


def test_turning_a_direction_on_drops_relations_and_says_so(console):
    console.ok("a = Rect(100, 100, 50, 50); b = Rect(0, 0, 50, 50)")
    console.ok("b.left = a.right + (20, 0)")
    console.ok("g = Group(a, b)")
    lines = console.run("g.direction = 'column'")
    assert any("removed the relation of 1 element" in line["text"] for line in lines)
    assert "at" not in console.value("b._data()")


def test_add_keeps_the_place_in_a_free_group_and_takes_the_slot_in_a_row(console):
    console.ok("g = Group(Rect(0, 0, 10, 10))")
    console.ok("c = Rect(500, 500, 10, 10)")
    console.ok("g.add(c)")
    assert box(console, "c")[:2] == (500, 500)
    console.ok("r = Row(Rect(w=10, h=10), Rect(w=10, h=10), x=0, y=0)")
    console.ok("d = Rect(700, 700, 10, 10)")
    console.ok("r.add(d, index=0)")
    assert box(console, "d")[:2] == (0, 0)
    console.ok("r.move_child(d, 2)")
    assert box(console, "d")[:2] == (20, 0)


def test_an_empty_group_and_leaving_a_group_keeps_pixel_sizes(console):
    console.ok("e = Group()")
    assert console.value("e.children.__len__()") == "0"
    console.ok("card = Group(Rect(w=rel(0.5), h=50), w=400, h=100, x=0, y=0)")
    console.ok("bar = card.children[0]")
    console.ok("card.ungroup()")
    assert console.value("bar.w") == "200"


def test_stack_no_longer_exists(console):
    assert any("NameError" in text for text in errors(console.run("Stack()")))
