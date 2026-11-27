"""Ellipses and lines (User Story 4)."""


def click(console, x, y):
    console.send(type="hit_test", x=x, y=y)
    return console.wait_for("hit_result")["id"]


def test_creating_and_restyling_an_ellipse(console):
    console.ok('e = Ellipse(x=100, y=100, w=200, h=100, fill="red", stroke="white", stroke_width=4)')
    assert console.value("e.fill") == "'#ff0000ff'"
    console.ok('e.fill = "blue"')
    assert console.value("e.fill") == "'#0000ffff'"
    console.ok("e.stroke = None")
    assert console.value("e.stroke") == "None"


def test_creating_and_restyling_a_line(console):
    console.ok('l = Line(x=10, y=20, x2=110, y2=70, stroke="white", stroke_width=3)')
    assert console.value("l.x2") == "110"
    assert console.value("l.y2") == "70"
    console.ok("l.x2 = 210")
    assert console.value("l.x") == "10"
    assert console.value("l.w") == "200"
    console.ok('l.stroke = ("red", 5)')
    assert console.value("l.stroke") == "('#ff0000ff', 5)"


def test_a_head_needs_a_stroke(console):
    # Feature 012: a line is a path; heads are drawn on its stroke (feature 028: without one
    # they are not drawn, and cannot be set).
    console.ok("l = Line(x=0, y=0, x2=100, y2=0)")
    console.ok('l.end_head = "triangle"')
    console.ok("l.stroke = None")
    assert console.value("l.end_head[0]") == "'none'"
    assert console.errors('l.start_head = "dot"')
    console.ok("l.stroke = ('#ffffff', 2)")
    assert console.value("l.end_head[0]") == "'triangle'"


def test_an_ellipse_is_clicked_only_inside_it(console):
    console.ok("Ellipse(x=100, y=100, w=200, h=200)")
    assert click(console, 200, 200) == "ellipse1"
    assert click(console, 104, 104) is None


def test_a_line_is_clicked_within_six_pixels(console):
    console.ok('Line(x=100, y=300, x2=500, y2=300, stroke="white", stroke_width=2)')
    assert click(console, 300, 305) == "path1"
    assert click(console, 300, 307) is None


def test_a_line_moves_by_both_ends(console):
    console.ok("l = Line(x=10, y=10, x2=20, y2=20)")
    console.ok("l.move(5, 5)")
    assert console.value("l.x") == "15"
    assert console.value("l.x2") == "25"


# ---- Feature 012, User Story 5: rectangles without fill --------------------


def test_a_rectangle_takes_no_fill_like_an_ellipse(console):
    console.ok("r = Rect(x=100, y=100, w=200, h=100)")
    console.ok("r.fill = None")
    assert console.value("r.fill") == "None"
    console.ok("e = Ellipse(x=400, y=100)")
    console.ok("e.fill = None")
    assert console.value("e.fill") == "None"


def test_rect_fill_none_still_means_the_default_at_creation(console):
    console.ok("r = Rect(x=100, y=100, fill=None)")
    assert console.value("r.fill") != "None"


def test_a_rectangle_without_fill_or_stroke_is_still_selectable_by_its_box(console):
    console.ok("r = Rect(x=100, y=100, w=200, h=100)")
    console.ok("r.fill = None")
    console.ok("r.stroke = None")
    console.ok("e = Ellipse(x=600, y=100, w=200, h=200)")
    console.ok("e.fill = None")
    console.ok("e.stroke = None")
    assert click(console, 200, 150) == "rect1"
    assert click(console, 700, 200) == "ellipse1"
