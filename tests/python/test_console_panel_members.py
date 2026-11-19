"""Console members added for the properties panel (feature 009, research R-06)."""


def errors(lines):
    return [line["text"] for line in lines if line["kind"] == "error"]


def close(a, b, tolerance=0.15):
    """Positions are stored to two decimals, so a kept box may differ by rounding."""
    return all(abs(x - y) <= tolerance for x, y in zip(a, b))


def bounds(console, name):
    text = console.value(f"({name}.left, {name}.top, {name}.right, {name}.bottom)")
    return tuple(round(float(v), 1) for v in text.strip("()").split(","))


# ---- G2: pivot ------------------------------------------------------------------------------


def test_setting_a_pivot_does_not_move_a_turned_and_scaled_element(console):
    console.ok("r = Rect(x=100, y=100, w=200, h=100); r.rotation = 30; r.scale = 1.5")
    before = bounds(console, "r")
    console.ok("r.pivot = (100, 100)")
    assert console.value("tuple(r.pivot)") == "(100, 100)"
    assert close(bounds(console, "r"), before)
    console.ok("r.rotation = 60")
    # It now turns about the new point.
    assert not close(bounds(console, "r"), before)


# ---- fill switch: ellipses and paths may have no fill ---------------------------------------


def test_an_ellipse_or_path_fill_can_be_removed_and_restored(console):
    console.ok("e = Ellipse(x=0, y=0)")
    console.ok("e.fill = None")
    assert console.value("e.fill") == "None"
    console.ok('e.fill = "#ff0000"')
    assert console.value("e.fill") != "None"
    console.ok("p = Path([(0, 0), (100, 0), (100, 100)], closed=True, x=300, y=0)")
    console.ok("p.fill = None")
    assert console.value("p.fill") == "None"


def test_a_rectangle_may_have_no_fill(console):
    # Feature 012, FR-022: as for ellipses.
    console.ok("r = Rect(x=0, y=0)")
    console.ok("r.fill = None")
    assert console.value("r.fill") == "None"


# ---- G5: offset of a relation ---------------------------------------------------------------


# ---- G3: fades ----------------------------------------------------------------------------


def test_born_here_fade_reads_back_as_a_fade_in(console):
    console.ok("r = Rect(x=0, y=0); cue(); cue()")
    console.ok("playhead.go(2, 0)")
    console.ok("r.born_here(fade=0.3)")
    assert console.value("r.fade_in") == "0.3"
    assert console.value("r.fade_out") == "None"


def test_fades_are_set_and_removed_as_opacity_keys(console):
    console.ok("r = Rect(x=0, y=0)")
    console.ok("r.fade_in = 0.5")
    assert console.value("r.fade_in") == "0.5"
    assert console.value("[(k[1], k[2]) for k in r.keys('opacity')]") == "[(0.0, 0), (0.5, 1)]"
    console.ok("r.fade_in = None")
    assert console.value("r.keys('opacity')") == "[]"
    console.ok("undo()")
    assert console.value("r.fade_in") == "0.5"


def test_a_fade_out_on_an_empty_segment_makes_it_that_long(console):
    console.ok("r = Rect(x=0, y=0)")
    console.ok("r.fade_out = 0.4")
    assert console.value("r.fade_out") == "0.4"
    assert console.value("[(k[1], k[2]) for k in r.keys('opacity')]") == "[(0.0, 1), (0.4, 0)]"


def test_a_fade_out_stays_readable_when_the_segment_grows_and_reanchors(console):
    console.ok("r = Rect(x=0, y=0); s = Rect(x=300, y=0)")
    console.ok("r.fade_out = 0.4")
    console.ok("s.key(x=300, at=0); s.key(x=600, at=2)")
    assert console.value("r.fade_out") == "0.4"
    console.ok("r.fade_out = 0.4")
    assert console.value("[(k[1], k[2]) for k in r.keys('opacity')]") == "[(1.6, 1), (2.0, 0)]"


def test_fade_in_and_out_together(console):
    console.ok("r = Rect(x=0, y=0); s = Rect(x=300, y=0); s.key(x=600, at=2)")
    console.ok("r.fade_in = 0.3; r.fade_out = 0.5")
    assert console.value("(r.fade_in, r.fade_out)") == "(0.3, 0.5)"


def test_a_custom_opacity_animation_is_left_alone(console):
    console.ok("r = Rect(x=0, y=0); r.key(opacity=0.5, at=0.2); r.key(opacity=0.8, at=1)")
    assert console.value("r.fade_in") == "'custom'"
    lines = console.run("r.fade_in = 0.3")
    assert any("edit its keys" in e for e in errors(lines))
    assert errors(console.run("r.fade_out = -1"))


# ---- G4: centering a selection on the slide ---------------------------------------------------


def test_a_selection_is_centered_together(console):
    console.ok("a = Rect(x=0, y=0, w=100, h=100); b = Rect(x=300, y=200, w=100, h=100)")
    console.ok("scene.pick('rect1', 'rect2').center_on_slide()")
    # The combined box 0..400 × 0..300 is now centered on the 1920 × 1080 slide.
    assert bounds(console, "a")[:2] == (760, 390)
    assert bounds(console, "b")[:2] == (1060, 590)
    console.ok("undo()")
    assert bounds(console, "a")[:2] == (0, 0)


def test_children_of_a_row_or_column_cannot_be_centered(console):
    console.ok("c = Column(Rect(w=50, h=50), Rect(w=50, h=50)); r = Rect(x=0, y=0)")
    before = bounds(console, "r")
    lines = console.run("scene.pick('rect1', 'rect3').center_on_slide()")
    assert any("placed by column1" in e for e in errors(lines))
    assert bounds(console, "r") == before


# ---- G1: a child's own alignment ----------------------------------------------------------------


def test_align_self_reads_and_clears_a_childs_alignment_in_a_column(console):
    console.ok("c = Column(Rect(w=200, h=50), Rect(w=100, h=50), x=0, y=0)")
    assert console.value("c.children[1].align_self") == "None"
    centered = bounds(console, "c.children[1]")
    console.ok("c.children[1].align_to(x=1)")
    assert console.value("c.children[1].align_self") == "(1, None)"
    assert bounds(console, "c.children[1]")[0] == 100
    console.ok("c.children[1].align_self = None")
    assert console.value("c.children[1].align_self") == "None"
    assert bounds(console, "c.children[1]") == centered
    console.ok("undo()")
    assert console.value("c.children[1].align_self") == "(1, None)"


def test_align_self_in_a_sized_group(console):
    console.ok("g = Group(Rect(w=100, h=50), w=600, h=300, x=0, y=0)")
    console.ok("g.children[0].align_self = (0, 1)")
    assert console.value("g.children[0].align_self") == "(0, 1)"
    assert bounds(console, "g.children[0]")[:2] == (0, 250)


def test_align_self_needs_a_parent_that_places_it(console):
    console.ok("r = Rect(x=0, y=0); f = Group(Rect(x=300, y=0), Rect(x=500, y=0))")
    assert any("rows, columns and sized groups" in e for e in errors(console.run("r.align_self = (0, 0)")))
    assert errors(console.run("f.children[0].align_self = None"))
    console.ok("c = Column(Rect(w=50, h=50))")
    assert errors(console.run("c.children[0].align_self = (None, 1)"))
