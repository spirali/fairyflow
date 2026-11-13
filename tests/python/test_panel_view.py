"""What the properties panel shows for each kind and state (feature 009, contracts/panel-ui.md)."""

ROWS = {
    "rect": ["x", "y", "w", "h", "fill", "stroke", "corner_radius", "scale", "rotation", "opacity", "pivot"],
    "ellipse": ["x", "y", "w", "h", "fill", "stroke", "scale", "rotation", "opacity", "pivot"],
    # Feature 012: lines and arrows are paths, with the same rows; a pinned end adds its own.
    "line": [
        "x", "y", "fill", "stroke", "closed", "start_head", "end_head", "end", "start_gap",
        "scale", "rotation", "opacity", "pivot",
    ],
    # Feature 015: text and code show their whole style.
    "text": ["x", "y", "font", "size", "weight", "italic", "color", "scale", "rotation", "opacity", "pivot"],
    "code": [
        "x", "y", "font", "size", "weight", "italic", "color", "theme", "language",
        "scale", "rotation", "opacity", "pivot",
    ],
    "path": [
        "x", "y", "fill", "stroke", "closed", "start_head", "end_head", "end", "start_gap",
        "scale", "rotation", "opacity", "pivot",
    ],
    "arrow": [
        "x", "y", "fill", "stroke", "closed", "start_head", "end_head", "end", "start_gap", "end_gap",
        "scale", "rotation", "opacity", "pivot",
    ],
    "group": ["x", "y", "scale", "rotation", "opacity", "pivot"],
}

MAKE = {
    "rect": "Rect(x=10, y=10)",
    "ellipse": "Ellipse(x=300, y=10)",
    "line": "Line(0, 300, 200, 300)",
    "text": 'Text("Hi", x=10, y=500)',
    "code": 'Code("x = 1", "python", x=10, y=700)',
    "path": "Path([(0, 0), (100, 0), (100, 100)], x=600, y=600)",
    "arrow": "Arrow((900, 100), (1100, 300))",
    "group": "Group(Rect(x=1200, y=10), Rect(x=1500, y=10))",
}


def rows(view):
    return {row["member"]: row for row in view["single"]["rows"]}


def test_every_kind_shows_its_rows_in_order(console):
    for kind, make in MAKE.items():
        console.ok(f"_e = {make}")
        element = console.value("_e.id").strip("'")
        view = console.view(element)
        assert view["single"]["kind"] == ("path" if kind in ("line", "arrow") else kind)
        assert [r["member"] for r in view["single"]["rows"]] == ROWS[kind], kind


def test_optional_rows_and_units(console):
    console.ok("r = Rect(x=10, y=10); e = Ellipse(x=300, y=10); e.fill = None")
    rect = rows(console.view("rect1"))
    assert rect["stroke"]["optional"] and rect["stroke"]["value"]["type"] == "off"
    assert rect["w"]["units"] == ["px", "fill", "relative"]
    assert rect["fill"]["optional"] is True
    ellipse = rows(console.view("ellipse1"))
    assert ellipse["fill"]["optional"] and ellipse["fill"]["value"]["type"] == "off"


def test_a_relative_size_shows_its_form_and_pixels(console):
    console.ok("g = Group(Rect(w=rel(0.5), h=rel(1, -40)), w=600, h=300, x=0, y=0)")
    view = rows(console.view("rect1"))
    assert view["w"]["value"] == {"type": "length", "px": 300, "rel": [0.5, 0], "fill": False}
    assert view["h"]["value"]["rel"] == [1, -40]
    assert view["h"]["hint"] == "= 260 px"


def test_values_are_what_the_console_reads(console):
    console.ok('r = Rect(x=12.345, y=20, fill="#ff8800"); r.opacity = 0.5; r.rotation = 15')
    view = rows(console.view("rect1"))
    # Rounded to two decimals, as files store values.
    assert view["x"]["value"]["value"] == round(float(console.value("r.x")), 2)
    assert view["fill"]["value"]["value"] == "#ff8800"
    assert view["opacity"]["value"]["value"] == 0.5
    assert view["opacity"]["hint"] == "50%"
    assert view["rotation"]["value"]["value"] == 15


def test_an_image_without_a_size_is_automatic(console, editor):
    import shutil
    from pathlib import Path

    assets = editor.project / "assets"
    assets.mkdir(exist_ok=True)
    shutil.copy(Path(__file__).parents[1] / "fixtures" / "content" / "gradient.png", assets / "g.png")
    console.ok('i = Image("assets/g.png", x=0, y=0)')
    view = rows(console.view(console.value("i.id").strip("'")))
    assert view["w"]["state"] == "automatic"
    assert view["w"]["hint"] == "automatic"


def test_keyframe_states_and_counts(console):
    console.ok("r = Rect(x=0, y=100); cue(); r.key(y=100, at=0, segment=2); r.key(y=500, at=1, segment=2)")
    console.ok("r.stroke = ('#ffffff', 2); r.key(stroke_color='#ff0000', at=1, segment=2)")
    console.ok("playhead.go(2, 1)")
    view = rows(console.view("rect1"))
    assert (view["y"]["state"], view["y"]["keys"]) == ("on_key", 2)
    assert view["stroke"]["state"] == "on_key"
    assert view["x"]["state"] == "static"
    console.ok("playhead.go(2, 0.5)")
    view = rows(console.view("rect1"))
    assert view["y"]["state"] == "interpolated"
    assert view["y"]["value"]["value"] == 300
    assert view["stroke"]["state"] == "interpolated"


# ---- relations (User Story 3) -----------------------------------------------------------------


def test_a_related_position_shows_its_expression(console):
    console.ok("box = Rect(x=100, y=100); label = Text('Hi'); label.left = box.right + (10, 0)")
    view = console.view("text1")["single"]
    assert view["position"]["mode"] == "relation"
    relation = view["position"]["relation"]
    assert relation["expression"] == "rect1.right + (10, 0)"
    assert (relation["own_anchor"], relation["reference"], relation["anchor"]) == ("left", "rect1", "right")
    assert relation["offset"] == [10, 0]
    assert "start" not in relation["allowed_anchors"]
    assert rows({"single": view})["x"]["state"] == "relation"
    # The expression is the console's own: running it puts the label in the same place.
    console.ok(f"label.left = {relation['expression']}")
    assert console.view("text1")["single"]["position"]["relation"]["expression"] == relation["expression"]


def test_references_to_parts_and_the_slide(console):
    console.ok('c = Code("x = 1\\nreturn «ret:x»", "python", x=100, y=100)')
    console.ok("a = Text('A'); a.left = c.tag('ret').right")
    console.ok("b = Text('B'); b.top = c.line(2).bottom")
    console.ok("s = Text('S'); s.center = slide.center")
    assert console.view("text1")["single"]["position"]["relation"]["reference"] == "code1 › «ret»"
    assert console.view("text1")["single"]["position"]["relation"]["expression"] == 'code1.tag("ret").right'
    assert console.view("text2")["single"]["position"]["relation"]["reference"] == "code1 › line 2"
    assert console.view("text3")["single"]["position"]["relation"]["reference"] == "slide"


def test_an_arrow_reference_allows_its_ends_and_attached_ends_are_relations(console):
    console.ok("box = Rect(x=500, y=500); a = Arrow((100, 100), box.left)")
    console.ok("t = Text('T'); t.left = a.end + (5, 0)")
    view = console.view("text1")["single"]
    assert {"start", "end"} <= set(view["position"]["relation"]["allowed_anchors"])
    arrow = console.view("path1")["single"]
    assert arrow["position"]["end_relation"]["expression"] == "rect1.left"
    assert rows({"single": arrow})["end"]["state"] == "relation"


def test_a_reference_outside_its_lifetime_is_shown_as_holding(console):
    console.ok("box = Rect(x=100, y=100); label = Text('Hi'); label.left = box.right")
    console.ok("cue(); box.dies = 1")
    console.ok("playhead.go(2, 0)")
    view = console.view("text1")["single"]
    assert view["position"]["relation"]["error"] == {"type": "dead_reference"}
    assert rows({"single": view})["x"]["state"] == "error_dead_ref"


# ---- lifetime (User Story 4) ------------------------------------------------------------------


def test_the_lifetime_section_shows_born_dies_and_fades(console):
    console.ok("r = Rect(x=0, y=0); cue('reveal'); cue('end'); cue()")
    view = console.view("rect1")["single"]["lifetime"]
    assert view["born"] is None and view["dies"] is None
    assert view["fade_in"] == {"type": "none"}
    cues = [s["cue"] for s in view["segments"]]
    assert len(cues) == 4 and {"reveal", "end"} <= set(cues)
    console.ok("r.born = 2; r.dies = 3; r.fade_in = 0.3")
    console.ok("playhead.go(2, 0)")
    view = console.view("rect1")["single"]["lifetime"]
    assert view["born"] == {"index": 1, "cue": cues[1]}
    assert view["dies"] == {"index": 2, "cue": cues[2]}
    assert view["fade_in"] == {"type": "seconds", "value": 0.3}
    assert view["fade_out"] == {"type": "none"}
    assert view["playhead_segment"] == 1
    console.ok("r.key(opacity=0.4, at=0.1, segment=3)")
    assert console.view("rect1")["single"]["lifetime"]["fade_out"] == {"type": "custom"}


# ---- multi-selection (User Story 5) ------------------------------------------------------------


def test_shared_rows_mixed_values_and_strip_reasons(console):
    console.ok("a = Rect(x=0, y=0); b = Rect(x=300, y=0); t = Text('T', x=600, y=0)")
    console.ok("b.opacity = 0.5")
    view = console.view("rect1", "rect2")["multi"]
    assert view["count"] == 2
    shared = {r["member"]: r for r in view["rows"]}
    assert "x" not in shared and "y" not in shared
    assert shared["opacity"]["value"] == {"type": "mixed"}
    assert shared["fill"]["value"]["type"] == "color"
    assert view["strip"] == {"align": None, "distribute": "select at least 3 elements", "center": None}
    view = console.view("rect1", "rect2", "text1")["multi"]
    assert {r["member"] for r in view["rows"]} == {"scale", "rotation", "opacity"}
    assert view["strip"]["distribute"] is None
    assert view["kinds"] == [{"kind": "rect", "count": 2}, {"kind": "text", "count": 1}]


def test_a_child_of_a_column_disables_the_strip(console):
    console.ok("c = Column(Rect(w=50, h=50), Rect(w=50, h=50)); r = Rect(x=0, y=0); s = Rect(x=300, y=0)")
    view = console.view("rect1", "rect3", "rect4")["multi"]
    reason = "rect1 is placed by column1"
    assert view["strip"] == {"align": reason, "distribute": reason, "center": reason}


def test_setting_a_shared_value_sets_all_in_one_step(console):
    console.ok("a = Rect(x=0, y=0); b = Rect(x=300, y=0)")
    console.view("rect1", "rect2")
    outcome = console.panel_edit(["rect1", "rect2"], {"type": "set", "member": "opacity", "value": 0.3})
    assert outcome["type"] == "property_applied"
    assert console.value("(a.opacity, b.opacity)") == "(0.3, 0.3)"
    console.ok("undo()")
    assert console.value("(a.opacity, b.opacity)") == "(1, 1)"


# ---- groups (User Story 6) ----------------------------------------------------------------------


def test_group_views_for_free_sized_and_run_groups(console):
    console.ok("f = Group(Rect(x=0, y=0), Rect(x=300, y=0))")
    free = console.view("group1")["single"]["group"]
    assert free["direction"] == "none"
    assert free["w"]["optional"] and free["w"]["value"]["type"] == "off"
    assert free["gap"] is None and free["reserve"] is None
    assert free["align"]["value"] == {"type": "pair", "value": [0.5, 0.5]}
    assert [c["id"] for c in free["children"]] == ["rect1", "rect2"]

    console.ok("c = Column(Rect(w=200, h=50), Rect(w=100, h=50), gap=10, x=0, y=300)")
    run = console.view("column1")["single"]["group"]
    assert run["direction"] == "column"
    assert run["gap"]["value"] == {"type": "number", "value": 10}
    assert run["reserve"]["value"] == {"type": "bool", "value": True}

    console.ok("s = Group(Rect(w=100, h=50), w=600, h=300, padding=20, x=0, y=600)")
    sized = console.view("group2")["single"]["group"]
    assert sized["w"]["value"]["px"] == 600
    assert sized["padding"]["value"] == {"type": "number", "value": 20}


def test_how_a_child_sits_in_its_group(console):
    console.ok("c = Column(Rect(w=200, h=50), Rect(w=100, h=50), x=0, y=0)")
    child = console.view("rect2")["single"]
    assert child["child"]["mode"] == "in_run"
    assert child["child"]["cross"] == "x"
    assert child["child"]["cross_axis"] == "group"
    assert rows({"single": child})["x"]["editable"] is False
    assert rows({"single": child})["x"]["hint"] == "placed by column1"
    console.ok("c.children[1].align_to(x=1)")
    assert console.view("rect2")["single"]["child"]["cross_axis"] == "end"

    console.ok("g = Group(Rect(w=100, h=50), w=600, h=300, x=0, y=300)")
    auto = console.view("rect3")["single"]
    assert auto["child"]["mode"] == "automatic"
    assert auto["child"]["parent_sized"] is True
    console.ok("g.children[0].align_self = (0, 1)")
    assert console.view("rect3")["single"]["child"]["align_self"] == [0, 1]


def test_animated_group_size_and_alignment_have_states(console):
    console.ok("b = Group(Rect(w=20, h=10), w=200, h=100, x=0, y=0); cue()")
    console.ok("b.key('w', 'align', at=0, segment=2); b.key(w=800, align=(1, 0.5), at=1, segment=2)")
    console.ok("playhead.go(2, 0.5)")
    group = console.view("group1")["single"]["group"]
    assert group["w"]["state"] == "interpolated"
    assert group["align"]["state"] == "interpolated"
    assert group["padding"]["state"] == "static"


# ---- tabs (feature 012, User Story 2) -------------------------------------------------------

TABS = {
    "rect": ["position", "style", "lifetime"],
    "ellipse": ["position", "style", "lifetime"],
    "line": ["position", "style", "lifetime"],
    "text": ["text", "position", "style", "lifetime"],
    "code": ["text", "position", "style", "lifetime"],
    "path": ["position", "style", "lifetime"],
    "arrow": ["position", "style", "lifetime"],
    "group": ["position", "layout", "lifetime"],
}


def test_every_kind_shows_its_tabs_and_every_row_has_one(console):
    for kind, make in MAKE.items():
        console.ok(f"_e = {make}")
        element = console.value("_e.id").strip("'")
        view = console.view(element)["single"]
        assert view["tabs"] == TABS[kind], kind
        for row in view["rows"]:
            assert row["tab"] in view["tabs"], (kind, row["member"], row["tab"])


def test_rows_go_to_their_tabs(console):
    console.ok('c = Code("x = 1", "python", x=10, y=700)')
    rows_of = {r["member"]: r["tab"] for r in console.view("code1")["single"]["rows"]}
    assert rows_of["language"] == "text"
    assert rows_of["font"] == rows_of["size"] == rows_of["theme"] == "style"
    assert rows_of["x"] == rows_of["scale"] == "position"
    console.ok("a = Arrow((900, 100), (1100, 300))")
    arrow = {r["member"]: r["tab"] for r in console.view("path1")["single"]["rows"]}
    assert arrow["end_head"] == arrow["stroke"] == arrow["start_gap"] == "style"
    assert arrow["end"] == "position"


def test_a_text_shows_its_source_for_the_text_tab(console):
    console.ok('t = Text("Hello «who:world»", x=10, y=10)')
    assert console.view("text1")["single"]["source"] == "Hello «who:world»"
    console.ok("r = Rect(x=300, y=10)")
    assert console.view("rect1")["single"]["source"] is None


def test_a_mixed_selection_has_no_text_tab(console):
    console.ok('t = Text("Hi", x=10, y=10); r = Rect(x=300, y=10)')
    view = console.view("text1", "rect1")["multi"]
    assert "text" not in view["tabs"]
    assert view["tabs"]
