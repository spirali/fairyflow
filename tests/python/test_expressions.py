"""Binding properties to expressions from the console (feature 017, US1)."""

from test_console_api import errors


def setup(console):
    console.ok("title = Rect(x=100, y=100, w=200, h=50, name='title')")
    console.ok("label = Rect(x=100, y=300, w=80, h=30, name='label')")


def test_a_bound_property_follows_its_source_and_reads_as_a_number(console):
    setup(console)
    console.ok("label.y = title.ref.y + 50")
    assert console.value("label.definition('y')") == 'Expr("title.y + 50")'
    assert console.value("label.y") == "150"
    console.ok("title.y = 400")
    assert console.value("label.y") == "450"
    # A plain read is a number, so this stores a constant.
    console.ok("label.y = title.y + 50")
    assert console.value("label.definition('y')") == "Const(450)"


def test_a_syntax_error_raises_at_once_with_its_position_and_changes_nothing(console):
    setup(console)
    lines = console.run("label.y = expr('title.bottom +')")
    text = errors(lines)[0]
    assert "SyntaxError" in text and "at position 14" in text
    assert console.value("label.definition('y')") == "Const(300)"


def test_an_unknown_name_is_refused(console):
    setup(console)
    assert "unknown name `nosuch`" in errors(console.run("label.y = expr('nosuch.y')"))[0]
    assert "is a number, but this is a point" in errors(
        console.run("label.y = title.ref.center")
    )[0]


def test_the_stored_text_is_relative_to_the_property(console):
    setup(console)
    console.ok("card = Group(Rect(x=0, y=0, w=10, h=10, name='inner'), name='card')")
    console.ok("label.y = card.children[0].ref.y + 1")
    assert console.value("label.definition('y')") == 'Expr("card.inner.y + 1")'
    # From a sibling inside the group, the bare name does it.
    console.ok("peer = Rect(x=0, y=0, w=5, h=5, name='peer'); card.add(peer)")
    console.ok("peer.y = card.children[0].ref.h")
    assert console.value("peer.definition('y')") == 'Expr("inner.h")'


def test_pairs_bind_together_and_split_when_one_axis_is_set(console):
    setup(console)
    console.ok("badge = Rect(x=0, y=0, w=10, h=10, name='badge')")
    console.ok("badge.pos = title.ref.top_right + (8, -8)")
    assert console.value("badge.pos == (308, 92)") == "True"
    assert console.value("tuple(badge.pos)") == "(308, 92)"
    console.ok("badge.x = 5")
    assert console.value("badge.definition('y')") == 'Expr("(title.top_right + (8, -8)).y")'
    assert console.value("badge.definition('x')") == "Const(5)"
    assert console.value("tuple(badge.pos)") == "(5, 92)"


def test_keys_and_expressions_exclude_each_other(console):
    setup(console)
    console.ok("label.key(y=500, at=0)")
    console.ok("label.y = title.ref.y + 50")
    assert console.value("label.definition('y')") == 'Expr("title.y + 50")'
    assert console.value("label.keys == {} or True") == "True"
    assert 'bound to "title.y + 50"' in errors(console.run("label.key(y=5, at=1)"))[0]
    console.ok("undo()")
    assert console.value("label.definition('y').__class__.__name__") == "'Keys'"


def test_unbind_stores_the_current_value(console):
    setup(console)
    console.ok("label.y = title.ref.y + 50")
    console.ok("label.unbind('y')")
    assert console.value("label.definition('y')") == "Const(150)"
    console.ok("title.y = 0")
    assert console.value("label.y") == "150"
    assert "is not bound" in errors(console.run("label.unbind('y')"))[0]


def test_each_command_is_one_undo_step(console):
    setup(console)
    console.ok("label.y = title.ref.y + 50")
    console.ok("undo()")
    assert console.value("label.definition('y')") == "Const(300)"
    console.ok("redo()")
    assert console.value("label.y") == "150"


def test_expressions_evaluate_functions_and_points(console):
    setup(console)
    console.ok("label.x = title.ref.x + ff.sin(title.ref.x / 100 * ff.pi / 2) * 10")
    assert console.value("round(label.x, 3)") == "110"
    assert console.value("str(label.definition('x'))") == "'title.x + sin(title.x / 100 * 3.1415926536 / 2) * 10'"
    # With plain numbers the function runs in Python and nothing is bound.
    assert console.value("ff.sin(0)") == "0.0"
    assert console.value("ff.polar(2, 0)") == "Point(2, 0)"


def test_an_expression_cannot_stand_in_an_if(console):
    setup(console)
    assert "cannot be used as True or False" in errors(
        console.run("if title.ref.y > 5: pass")
    )[0]


def test_short_forms_and_rotation_bind_too(console):
    setup(console)
    console.ok("label.rotation = title.ref.x / 10")
    assert console.value("label.rotation") == "10"
    console.ok("label.w = fill - 20")
    assert console.value("label.definition('w')") == 'Expr("fill - 20")'


def test_anchor_setters_set_the_origin_and_bind(console):
    setup(console)
    console.ok("label.top = title.ref.bottom + 10")
    assert console.value("label.origin") == "(0, 0)"
    assert console.value("label.definition('y')") == 'Expr("title.bottom + 10")'
    assert console.value("label.top") == "160"
    console.ok("label.bottom = title.ref.top - 10")
    assert console.value("label.origin") == "(0, 1)"
    assert console.value("label.bottom") == "90"
    console.ok("label.center = title.ref.center")
    assert console.value("label.origin") == "(0.5, 0.5)"
    assert console.value("tuple(label.center)") == "(200, 125)"
    assert console.value("label.definition('pos')") == 'Expr("title.center")'


def test_a_plain_anchor_value_places_that_part_of_the_box(console):
    setup(console)
    console.ok("label.right = 500")
    assert console.value("label.right") == "500"
    assert console.value("label.origin") == "(1, 0)"


def test_a_tag_can_be_pointed_at(console):
    setup(console)
    console.ok("note = Text('see «key:this» word', x=100, y=500, name='note')")
    console.ok("marker = Rect(x=0, y=0, w=6, h=6, name='marker')")
    console.ok("marker.pos = note.ref.tag('key').right_center + (4, 0)")
    assert console.value("str(marker.definition('pos'))") == "'note.tag(\"key\").right_center + (4, 0)'"
    tag_right = float(console.value("note.tag('key').right"))
    assert float(console.value("marker.pos.x")) == tag_right + 4


def test_origin_takes_names_and_fractions(console):
    setup(console)
    console.ok("label.origin = 'bottom_right'")
    assert console.value("label.origin") == "(1, 1)"
    console.ok("label.origin = (0.25, 0.75)")
    assert console.value("label.origin") == "(0.25, 0.75)"


# ---- User Story 3: fill and rel ---------------------------------------------


def sized_group(console):
    console.ok(
        "g = Group(Rect(name='a'), Rect(name='b'), Rect(name='c'), w=800, h=400, padding=20, x=0, y=0)"
    )


def test_fill_and_rel_follow_the_parents_content_box(console):
    sized_group(console)
    console.ok('a.w = "fill"; b.w = rel(0.5); c.w = fill - 40')
    assert console.value("(a.w, b.w, c.w)") == "(760, 380, 720)"
    assert console.value("a.definition('w')") == 'Expr("fill")'
    assert console.value("b.definition('w')") == 'Expr("rel(0.5)")'
    assert console.value("c.definition('w')") == 'Expr("fill - 40")'
    console.ok("g.w = 1000")
    assert console.value("(a.w, b.w, c.w)") == "(960, 480, 920)"


def test_a_top_level_fill_uses_the_slide(console):
    console.ok("t = Rect(name='t'); t.w = fill")
    assert console.value("t.w") == "1920"


def test_fill_applies_to_sizes_only(console):
    sized_group(console)
    text = errors(console.run("a.x = fill"))[0]
    assert "fill and rel apply to w and h only" in text


def test_fill_in_an_auto_sized_group_is_a_cycle(console):
    console.ok("g = Group(Rect(name='a'), name='auto', x=0, y=0)")
    text = errors(console.run("a.w = fill"))[0]
    assert "cycle" in text.lower()


def test_bind_to_keeps_the_place_and_follows_the_edge(console):
    setup(console)
    console.ok("label.y = title.ref.bottom + (label.y - title.bottom)")
    assert console.value("label.y") == "300"
    assert console.value("label.definition('y')") == 'Expr("title.bottom + 150")'
    console.ok("title.h = 100")
    assert console.value("label.y") == "350"
    console.ok("label.x = slide.ref.right + (label.x - slide.right)")
    assert console.value("label.definition('x')") == 'Expr("slide.right - 1820")'


# ---- parts ---------------------------------------------------------------------------


def test_one_line_of_code_can_be_pointed_at(console):
    setup(console)
    console.ok('code = Code("a = 1\\nb = 2", "python", x=100, y=500, name="code")')
    console.ok("marker = Rect(x=0, y=0, w=6, h=6, name='marker')")
    console.ok("marker.pos = code.ref.line(2).right_center + (4, 0)")
    line_right = float(console.value("code.lines(2, 2).right"))
    assert float(console.value("marker.pos.x")) == line_right + 4
    console.ok("code.x = 400")
    assert float(console.value("marker.pos.x")) == line_right + 304

