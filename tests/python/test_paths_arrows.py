"""Paths and arrows from the console (feature 008)."""

import math

import pytest
from conftest import ConsoleClient

errors = ConsoleClient.error_texts


def point(console, text):
    return tuple(round(v, 1) for v in eval(console.value(f"({text}.x, {text}.y)")))


# ---- User Story 1: attached arrows -----------------------------------------


def test_an_arrow_between_two_points(console):
    console.ok("a = Arrow((100, 100), (500, 300))")
    assert console.value("a.kind") == "'path'"
    assert point(console, "a.start") == (100, 100)
    assert point(console, "a.end") == (500, 300)
    assert console.value("a.end_head") == "('triangle', 20)"
    assert console.value("a.start_head") == "('none', 20)"


def test_each_arrow_command_is_one_undo_step(console):
    console.ok("box = Rect(1000, 400, 200, 100)")
    console.ok("a = Arrow((100, 450), box.center)")
    console.ok("undo()")
    assert errors(console.run("path1"))
    console.ok("redo()")
    console.ok("path1.end = (300, 300)")
    console.ok("undo()")
    assert point(console, "path1.end") == (1100, 450)


def test_moving_an_arrow_moves_a_fixed_end_too(console):
    console.ok("a = Arrow((100, 100), (500, 200))")
    console.ok("a.move(10, 20)")
    assert point(console, "a.start") == (110, 120)
    assert point(console, "a.end") == (510, 220)


def test_start_and_end_belong_to_arrows(console):
    console.ok("box = Rect(0, 0, 10, 10)")
    assert errors(console.run("box.end"))
    lines = console.run("Arrow((0, 0), None)")
    assert errors(lines)


def test_fill_keeps_heads_and_attachment(console):
    """Feature 024 (FR-001): setting an arrow's fill changes nothing else."""
    console.ok("box = Rect(1000, 400, 200, 100)")
    console.ok("a = Arrow((100, 450), (900, 450))")
    console.ok("a.end = box.ref.left_center")
    console.ok('a.start_head = "dot"')
    console.ok('a.fill = "red"')
    assert console.value("a.start_head") == "('dot', 20)"
    assert console.value("a.end_head") == "('triangle', 20)"
    console.ok("box.move(0, 100)")
    assert point(console, "a.end") == (1000, 550)


# ---- User Story 2: heads and curves ----------------------------------------


def test_heads_take_a_style_or_a_style_and_size(console):
    console.ok("a = Arrow((100, 100), (500, 100))")
    console.ok('a.start_head = "dot"')
    assert console.value("a.start_head") == "('dot', 20)"
    console.ok('a.end_head = ("chevron", 30)')
    assert console.value("a.end_head") == "('chevron', 30)"
    assert errors(console.run('a.end_head = "arrowish"'))
    assert console.value("a.end_head") == "('chevron', 30)"


def test_a_curve_bends_the_arrow_to_the_left(console):
    console.ok("a = Arrow((100, 500), (900, 500), curve=0.25)")
    # Going right, left is up: the box rises a quarter of the length above the chord.
    assert console.value("a.y") == "500"
    assert round(float(console.value("a.end.y"))) == 500
    top = float(console.value("scene.find(lambda e: e.kind == 'path')[0].y"))
    assert top == 500
    box_top = float(console.value("a._box()[1]"))
    assert 290 < box_top < 310


def test_an_arrow_without_a_stroke_draws_no_head(console):
    console.ok("a = Arrow((100, 100), (500, 100))")
    console.ok('a.stroke = ("red", 6)')
    assert console.value("a.stroke") == "('#ff0000ff', 6)"
    console.ok("a.stroke = None")
    assert console.value("(a.stroke, a.end_head[0])") == "(None, 'none')"


# ---- User Story 3: paths ----------------------------------------------------


def test_a_path_from_points_and_nodes(console):
    console.ok("p = Path([(0, 0), Node(100, 0, out=(40, 0), smooth=True), (100, 100)], x=200, y=300)")
    assert console.value("p.kind") == "'path'"
    assert console.value("len(p.nodes)") == "3"
    assert console.value("(p.nodes[1].x, p.nodes[1].y)") == "(300, 300)"
    assert console.value("p.nodes[1].in_") == "(-40, 0)"
    assert console.value("p.nodes[1].smooth") == "True"
    assert console.value("p.nodes[-1].y") == "400"


def test_node_members_change_one_node_each_as_one_undo_step(console):
    console.ok("p = Path([(0, 0), (100, 0), (100, 100)], x=200, y=300)")
    console.ok("p.nodes[2].x = 400")
    assert console.value("p.nodes[2].x") == "400"
    console.ok("p.nodes[0].move(-10, 5)")
    assert console.value("(p.nodes[0].x, p.nodes[0].y)") == "(190, 305)"
    console.ok("p.nodes[1].out = (30, 30)")
    console.ok("p.nodes[1].smooth = True")
    assert console.value("p.nodes[1].in_") == "(-30, -30)"
    console.ok("undo()")
    assert console.value("p.nodes[1].smooth") == "False"


def test_inserting_a_node_keeps_the_shape(console):
    console.ok("p = Path([(0, 0), (100, 0)], x=0, y=0)")
    console.ok("p.insert_node(0, t=0.5)")
    assert console.value("len(p.nodes)") == "3"
    assert console.value("(p.nodes[1].x, p.nodes[1].y)") == "(50, 0)"
    assert console.value("p.w") == "100"


def test_a_path_keeps_two_nodes(console):
    console.ok("p = Path([(0, 0), (100, 0), (50, 50)])")
    console.ok("p.delete_node(1)")
    assert console.value("len(p.nodes)") == "2"
    assert errors(console.run("p.delete_node(0)"))
    assert errors(console.run("p.delete_node(5)"))


def test_deleting_an_end_node_keeps_the_arrows_ends(console):
    # Feature 012: an end node may go; its neighbour becomes the end and the ends stay put.
    console.ok("a = Arrow((0, 0), (800, 0))")
    console.ok("a.insert_node(0)")
    console.ok("a.insert_node(1)")
    assert console.value("len(a.nodes)") == "4"
    console.ok("a.delete_node(0)")
    assert point(console, "a.start") == (0, 0)
    assert point(console, "a.end") == (800, 0)
    console.ok("a.delete_node(2)")
    assert console.value("len(a.nodes)") == "2"
    assert point(console, "a.end") == (800, 0)
    assert errors(console.run("a.delete_node(0)"))


def test_closed_fill_and_stroke(console):
    console.ok('p = Path([(0, 0), (100, 0), (100, 100)], closed=True, fill="red")')
    assert console.value("p.closed") == "True"
    assert console.value("p.fill") == "'#ff0000ff'"
    console.ok("p.closed = False")
    assert console.value("p.closed") == "False"
    console.ok('p.stroke = ("white", 3)')
    assert console.value("p.stroke") == "('#ffffffff', 3)"


# ---- User Story 4: shape animation -----------------------------------------


def test_keying_a_shape_and_playing_it(console):
    console.ok("p = Path([(0, 0), (100, 0)], x=100, y=100)")
    console.ok('cue("move")')
    console.ok("playhead.go(1, 0)")
    console.ok('p.key("shape")')
    console.ok("p.key(shape=[(100, 300), (200, 300)], at=1)")
    assert errors(console.run("p.key(shape=[(0, 0)], at=1)"))
    console.ok("playhead.go(1, 0.5)")
    assert console.value("p.nodes[0].y") == "200"
    assert console.value("len(p.keys('shape'))") == "2"


def test_inserting_a_node_on_an_animated_path_keeps_every_key(console):
    console.ok("p = Path([(0, 0), (100, 0)], x=100, y=100)")
    console.ok('p.key("shape", at=0)')
    console.ok("p.key(shape=[(100, 300), (200, 300)], at=1)")
    console.ok("p.insert_node(0)")
    console.ok("playhead.go(1, 1)")
    assert console.value("len(p.nodes)") == "3"
    assert console.value("(p.nodes[1].x, p.nodes[1].y)") == "(150, 300)"
    console.ok("undo()")
    assert console.value("len(p.nodes)") == "2"


def test_with_record_on_moving_a_node_keys_the_whole_shape(console):
    console.ok("p = Path([(0, 0), (100, 0)], x=100, y=100)")
    console.ok("playhead.go(1, 1)")
    console.send(type="set_record", on=True)
    console.ok("p.nodes[1].y = 200")
    # At a segment's end, record makes a transition into the new shape.
    assert int(console.value("len(p.keys('shape'))")) >= 1
    assert console.value("len(p.keys('x'))") == "0"


# ---- User Story 6: arrow to a token ----------------------------------------


# ---- Feature 012: one path kind ---------------------------------------------


def test_lines_arrows_and_paths_are_all_paths(console):
    console.ok("l = Line(0, 0, 300, 0)")
    console.ok("a = Arrow((0, 100), (300, 100))")
    console.ok("p = Path([(0, 0), (100, 50)], x=0, y=200)")
    for name in ("l", "a", "p"):
        assert console.value(f"{name}.kind") == "'path'"
    assert console.value("l.end_head") == "('none', 20)"
    assert console.value("a.end_head") == "('triangle', 20)"
    assert console.value("p.start_head") == "('none', 20)"


def test_any_open_path_takes_heads_and_a_line_becomes_an_arrow(console):
    console.ok("l = Line(0, 0, 300, 0)")
    console.ok('l.end_head = "triangle"')
    assert console.value("l.end_head") == "('triangle', 20)"
    console.ok('p = Path([(0, 0), (100, 0), (100, 100)], x=400, y=0)')
    console.ok('p.start_head = ("dot", 12)')
    assert console.value("p.start_head") == "('dot', 12)"


def test_start_and_end_on_a_free_path(console):
    console.ok("l = Line(100, 100, 400, 100)")
    assert point(console, "l.start") == (100, 100)
    assert point(console, "l.end") == (400, 100)
    assert console.value("l.x2") == "400"
    console.ok("l.x2 = 500")
    assert point(console, "l.end") == (500, 100)


def test_setting_an_end_pins_a_free_path_without_moving_it(console):
    console.ok("p = Path([(0, 0), (100, -50), (200, 0)], x=100, y=300)")
    before = console.value("[(round(n.x, 1), round(n.y, 1)) for n in p.nodes]")
    console.ok("p.end = (300, 300)")
    assert console.value("[(round(n.x, 1), round(n.y, 1)) for n in p.nodes]") == before
    console.ok("box = Rect(600, 250, 100, 100)")
    console.ok("p.end = box.left_center")
    assert point(console, "p.end") == (600, 300)


def test_unpinning_keeps_the_shape_and_makes_the_path_rigid(console):
    console.ok("a = Arrow((100, 100), (500, 100), curve=0.25)")
    before = console.value("[(round(n.x, 1), round(n.y, 1)) for n in a.nodes]")
    console.ok("a.end = None")
    assert console.value("[(round(n.x, 1), round(n.y, 1)) for n in a.nodes]") == before
    console.ok("a.move(10, 0)")
    assert point(console, "a.end") == (510, 100)


def test_closing_a_pinned_path_asks_to_unpin_it_first(console):
    console.ok("a = Arrow((0, 0), (300, 0))")
    console.ok("a.insert_node(0)")
    lines = errors(console.run("a.closed = True"))
    assert lines and "unpin it first" in lines[0]
    console.ok("a.end = None")
    console.ok("a.closed = True")
    assert console.value("a.end_head") == "('triangle', 20)"


def test_heads_need_a_stroke(console):
    console.ok("p = Path([(0, 0), (100, 100), (200, 0)], x=0, y=0, fill='red', closed=True)")
    console.ok("p.stroke = None")
    console.ok("p.closed = False")
    lines = errors(console.run('p.end_head = "triangle"'))
    assert lines and "needs a stroke" in lines[0]


def test_moving_a_pinned_end_node_moves_that_end_alone(console):
    # Feature 012, FR-007a: the node tool's drag in the console.
    console.ok("a = Arrow((100, 400), (900, 400))")
    console.ok("a.insert_node(0)")
    console.ok("a.nodes[1].move(0, -100)")
    middle = console.value("(round(a.nodes[1].x, 1), round(a.nodes[1].y, 1))")
    console.ok("a.nodes[2].move(0, 200)")
    assert point(console, "a.end") == (900, 600)
    assert console.value("(round(a.nodes[1].x, 1), round(a.nodes[1].y, 1))") == middle
    assert point(console, "a.start") == (100, 400)


# ---- feature 017, User Story 4: points, paths and attached arrows -----------------


def _shapes(console):
    console.ok("box = Rect(x=100, y=100, w=100, h=60, name='box')")
    console.ok("circle = Ellipse(x=500, y=100, w=100, h=100, name='circle')")


def test_an_arrow_stays_short_of_both_outlines_as_a_box_moves(console):
    _shapes(console)
    console.ok("arrow = Arrow((0, 0), (10, 10), name='arrow')")
    console.ok("arrow.start = box.ref.edge_toward(circle.ref.center, 8)")
    console.ok("arrow.end = circle.ref.edge_toward(box.ref.center, 8)")
    assert console.value("arrow.definition('end')") == 'Expr("circle.edge_toward(box.center, 8)")'
    before = console.value("arrow.start")
    console.ok("box.y = 300")
    assert console.value("arrow.start") != before
    # The gap to the circle's outline stays 8 px, wherever the box is.
    console.ok("import math")
    gap = console.value("round(math.hypot(arrow.end.x - 550, arrow.end.y - 150) - 50, 2)")
    assert abs(float(gap) - 8) < 0.2


def test_a_dot_rides_a_path_and_a_pivot_binds_to_the_start(console):
    console.ok("route = Path([(0, 0), (100, 0), (100, 100)], x=300, y=400, name='route')")
    console.ok("dot = Rect(w=10, h=10, name='dot')")
    console.ok("dot.pos = route.ref.at(0.5)")
    assert console.value("dot.pos") == "Point(400, 400)"
    console.ok("hand = Rect(w=10, h=100, name='hand')")
    console.ok("hand.pivot = hand.ref.top_left")
    assert console.value("hand.definition('pivot')") == 'Expr("hand.top_left")'


def test_the_ends_of_an_arrow_read_as_points(console):
    console.ok("arrow = Arrow((10, 20), (110, 20), name='arrow')")
    assert console.value("(arrow.start, arrow.end)") == "(Point(10, 20), Point(110, 20))"


# ---- releasing an end over an element on the canvas --------------------------------


def release_end(console, path: str, start, end) -> None:
    """Drags from `start` to `end` with the select tool, the path selected, and waits for the
    command the release runs."""
    console.ok(f"{path}.select()")
    console.messages.clear()
    request = console._next_request
    console.send(type="pointer_down", x=start[0], y=start[1], tool="select", extend=False)
    console.send(type="pointer_move", x=end[0], y=end[1])
    console.send(type="pointer_up", x=end[0], y=end[1])
    while True:
        message = console.wait_for("console_state")
        if message["state"] == "idle":
            break
    assert console._next_request == request
    failures = [m["text"] for m in console.messages if m["type"] == "property_error"]
    assert not failures, failures


@pytest.mark.parametrize("constructor", ["Arrow((100, 300), (400, 700))", "Line(100, 300, 400, 700)"])
@pytest.mark.parametrize("first", ["start", "end"])
def test_both_ends_released_over_elements_follow_them(console, constructor, first):
    console.ok("box = Rect(x=800, y=100, w=200, h=100, name='box')")
    console.ok("disc = Ellipse(x=800, y=600, w=200, h=200, name='disc')")
    console.ok(f"a = {constructor}")
    targets = {"start": (900, 150), "end": (900, 700)}
    for side in (first, "end" if first == "start" else "start"):
        release_end(console, "a", point(console, f"a.{side}"), targets[side])
        assert "edge_toward" in console.value(f"a.definition({'pos' if side == 'start' else 'end'!r})")
    # Each end stays 8 pixels outside its element's outline, and follows it.
    for move in ("pass", "box.x = 1200"):
        console.ok(move)
        start, end = point(console, "a.start"), point(console, "a.end")
        left, top = float(console.value("box.x")), 100
        dx = max(left - start[0], 0, start[0] - left - 200)
        dy = max(top - start[1], 0, start[1] - top - 100)
        assert 4 < max(dx, dy) < 9, ("box", start)
        # The circle's centre is (900, 700) and its radius 100.
        assert math.dist(end, (900, 700)) == pytest.approx(108, abs=0.2), ("disc", end)


def test_attaching_an_end_by_release_is_one_undo_step(console):
    console.ok("box = Rect(x=800, y=100, w=200, h=100, name='box')")
    console.ok("a = Line(100, 300, 400, 700)")
    release_end(console, "a", (100, 300), (900, 150))
    console.ok("undo()")
    assert point(console, "a.start") == (100, 300)
    console.ok("a.move(10, 0)")
    assert point(console, "a.end") == (410, 700), "the line is free again"


# ---- Arrow to token ----------------------------------------------------------------


def test_arrow_to_points_at_a_tag_as_the_editor_button_does(console):
    console.ok('c = Code("def f():\\n    «ret:return» 42", "python", x=600, y=400, size=48, name="c")')
    console.ok('a = c.arrow_to("ret")')
    left, top, height = eval(console.value('(c.tag("ret").x, c.tag("ret").y, c.tag("ret").h)'))
    middle = top + height / 2
    assert point(console, "a.start") == pytest.approx((400, middle), abs=0.1)
    assert point(console, "a.end") == pytest.approx((left, middle), abs=0.1)
    assert console.value("sel[0].id == a.id") == "True"
    # The end follows the tag.
    console.ok("c.x = 900")
    assert point(console, "a.end") == pytest.approx((left + 300, middle), abs=0.1)


# ---- changing an attached end --------------------------------------------------------


def test_assigning_a_point_to_an_attached_start_moves_it_there(console):
    console.ok("box = Rect(x=800, y=100, w=200, h=100)")
    console.ok("a = Arrow((100, 300), (400, 700))")
    console.ok("a.start = box.ref.left_center")
    assert point(console, "a.start") == (800, 150)
    console.ok("a.start = (100, 100)")
    assert point(console, "a.start") == (100, 100)


def drag_end(console, path: str, start, end) -> str:
    """Drags an end of the path to an empty part of the slide and returns the echoed command."""
    console.ok(f"{path}.select()")
    console.send(type="pointer_down", x=start[0], y=start[1], tool="select", extend=False)
    console.send(type="pointer_move", x=end[0], y=end[1])
    console.send(type="pointer_up", x=end[0], y=end[1])
    while True:
        line = console.wait_for("console_line")
        if line["kind"] == "echo":
            return line["text"]


@pytest.mark.parametrize("side", ["start", "end"])
def test_dragging_an_attached_end_to_an_empty_place_does_what_its_echo_says(console, side):
    console.ok("box = Rect(x=800, y=100, w=200, h=100)")
    console.ok("a = Arrow((100, 300), (400, 700))")
    console.ok(f"a.{side} = box.ref.left_center")
    echo = drag_end(console, "a", point(console, f"a.{side}"), (1200, 800))
    assert echo.endswith(f"path1.{side} = (1200, 800)"), echo
    assert point(console, f"a.{side}") == (1200, 800)


def test_moving_an_end_to_another_element_turns_the_other_end_toward_it(console):
    console.ok("disc = Ellipse(x=200, y=440, w=200, h=200)")
    console.ok("upper = Rect(x=1400, y=100, w=200, h=100)")
    console.ok("lower = Rect(x=1400, y=900, w=200, h=100)")
    console.ok("a = Arrow((600, 500), (900, 600))")

    def toward(x, y):
        """Where the start is when it stops 8 pixels outside the disc, facing `(x, y)`."""
        length = math.dist((300, 540), (x, y))
        return (300 + 108 * (x - 300) / length, 540 + 108 * (y - 540) / length)

    release_end(console, "a", point(console, "a.end"), (1500, 150))
    release_end(console, "a", point(console, "a.start"), (300, 540))
    assert point(console, "a.start") == pytest.approx(toward(1500, 150), abs=0.2)
    release_end(console, "a", point(console, "a.end"), (1500, 950))
    assert "rect2" in console.value("a.definition('end')")
    assert point(console, "a.start") == pytest.approx(toward(1500, 950), abs=0.2)


@pytest.mark.parametrize("member, moved", [("x2", (100, 150)), ("y2", (800, 100))])
def test_assigning_a_coordinate_to_an_attached_end_moves_it_there(console, member, moved):
    console.ok("box = Rect(x=800, y=100, w=200, h=100)")
    console.ok("a = Arrow((100, 300), (400, 700))")
    console.ok("a.end = box.ref.left_center")
    console.ok(f"a.{member} = 100")
    assert point(console, "a.end") == moved
    console.ok("box.move(50, 50)")
    assert point(console, "a.end") == moved, "the end is free of the box"
    console.ok("undo()")
    console.ok("undo()")
    assert point(console, "a.end") == (800, 150)


@pytest.mark.parametrize("side", ["start", "end"])
def test_dragging_an_end_off_its_element_turns_the_other_end_toward_it(console, side):
    centers = {"start": (300, 540), "end": (1500, 540)}
    other = "end" if side == "start" else "start"
    console.ok("left = Ellipse(x=200, y=440, w=200, h=200)")
    console.ok("right = Ellipse(x=1400, y=440, w=200, h=200)")
    console.ok("a = Arrow((600, 500), (900, 600))")
    # The end attached second aims at the center of the element of the first.
    for attached in (side, other):
        release_end(console, "a", point(console, f"a.{attached}"), centers[attached])
    before = (point(console, "a.start"), point(console, "a.end"))

    target = (900, 100)
    release_end(console, "a", point(console, f"a.{side}"), target)
    (echo,) = [m["text"] for m in console.messages if m.get("kind") == "echo"]
    assert point(console, f"a.{side}") == target
    # The other end stops 8 pixels outside its circle, facing the dragged end.
    x, y = centers[other]
    length = math.dist((x, y), target)
    facing = (x + 108 * (target[0] - x) / length, y + 108 * (target[1] - y) / length)
    assert point(console, f"a.{other}") == pytest.approx(facing, abs=0.2)
    after = (point(console, "a.start"), point(console, "a.end"))

    # One undo step, and the echo does the same.
    console.ok("undo()")
    assert (point(console, "a.start"), point(console, "a.end")) == before
    console.ok(echo)
    assert (point(console, "a.start"), point(console, "a.end")) == after


def test_moving_an_arrow_leaves_an_attached_end_attached(console):
    console.ok("box = Rect(x=500, y=500, w=50, h=50); p = Arrow((100, 100), (300, 100))")
    console.ok("p.end = box.ref.left_center")
    console.ok("p.move(100, 80)")
    assert console.value("p.start") == "Point(200, 180)"
    assert console.value("p.end") == "Point(500, 525)"
    console.ok("box.move(10, 0)")
    assert console.value("p.end") == "Point(510, 525)"
