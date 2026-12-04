"""SC-001: every property the console can set for a kind can be seen and changed in the panel.

For each kind, every settable public member of `Element` that applies to it (reading it does not
raise) must be a row of the panel, or shown elsewhere in it (header, group section, placement in
parent, lifetime, relation popover, markup editor), or be listed as out of scope with the reason.
"""

import json

import fairyflow.console.api as api

KINDS = {
    # With an outline, which brings the rows for its dashes (feature 027).
    "rect": "Rect(x=10, y=10, stroke='white', stroke_width=2)",
    "ellipse": "Ellipse(x=300, y=10, stroke='white', stroke_width=2)",
    "line": "Line(0, 300, 200, 300)",
    "text": 'Text("Hi", x=10, y=500)',
    "code": 'Code("x = 1", "python", x=10, y=700)',
    "path": "Path([(0, 0), (100, 0), (100, 100)], x=600, y=600)",
    "arrow": "Arrow((900, 100), (1100, 300))",
    "group": "Group(Rect(x=1200, y=10), Rect(x=1500, y=10), w=600, h=200)",
    "column": "Column(Rect(w=50, h=50), x=0, y=900)",
}

# Shown outside the property grid.
ELSEWHERE = {
    "name": "header (rename)",
    "born": "lifetime section",
    "dies": "lifetime section",
    "fade_in": "lifetime section",
    "fade_out": "lifetime section",
    "wipe_in": "lifetime section",
    "wipe_out": "lifetime section",
    "offset": "relation popover",
    "start_offset": "relation popover",
    "end_offset": "relation popover",
    "align_self": "placement in parent",
    "markup": "markup editor",
    "source": "markup editor",
    "direction": "group section",
    "padding": "group section",
    "align": "group section",
    "gap": "group section",
    "reserve": "group section",
    "start": "position rows (an arrow's start is its x, y)",
    "pos": "position rows (x and y; a bound pair is one row)",
}

# Anchors set the origin and bind a position: the console does that (feature 017).
ANCHORS = {
    "left", "right", "top", "bottom", "center", "top_left", "top_right", "bottom_left",
    "bottom_right", "center_x", "center_y", "top_center", "left_center", "right_center",
    "bottom_center",
}

OUT_OF_SCOPE = {
    # Nodes and an arrow's bend are edited on the canvas (feature 008; clarification 1).
    "shape",
    # The order among siblings is changed by dragging in the element tree and by Ctrl+] / Ctrl+[
    # (feature 016), not by a number in the panel.
    "index",
}


def settable():
    return [n for n in dir(api.Element) if not n.startswith("_") and api._is_settable(n)]


READS = """
import json

def _reads(element, name):
    try:
        getattr(element, name)
    except Exception:
        return False
    return True
"""


def test_every_settable_member_of_every_kind_is_in_the_panel(console):
    console.ok(READS)
    missing = []
    for kind, make in KINDS.items():
        console.ok(f"_e = {make}")
        element = console.value("_e.id").strip("'")
        view = console.view(element)["single"]
        rows = {r["member"] for r in view["rows"]}
        # A combined row, such as the stroke's, shows each of its parts.
        rows |= {part["member"] for r in view["rows"] for part in r["parts"]}
        if view["group"]:
            rows |= {"w", "h"}
        # One cell per kind lists the members that apply (reading them does not raise).
        candidates = [n for n in settable() if n not in ANCHORS and n not in OUT_OF_SCOPE]
        lines = console.ok(f"print(json.dumps([n for n in {candidates!r} if _reads(_e, n)]))")
        applying = set(json.loads([line["text"] for line in lines if line["kind"] == "output"][-1]))
        assert {"x", "opacity"} <= applying, applying
        for name in candidates:
            if name not in applying:
                continue
            if name in rows or name in ELSEWHERE:
                continue
            # Shortcuts for the end point, which the canvas end handles edit (feature 012).
            if name in ("x2", "y2"):
                continue
            # Their size comes from their content: w and h can be read but not set (011, FR-023).
            if name in ("w", "h") and kind in ("line", "text", "code", "path", "arrow"):
                continue
            missing.append(f"{kind}.{name}")
    assert not missing, f"not in the panel: {missing}"
