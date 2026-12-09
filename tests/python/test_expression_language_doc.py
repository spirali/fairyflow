"""`docs/reference/expressions.md` lists the names and members expressions can use: each one it
lists works, and every member the expression language knows is listed.

The members the language knows are read from `member_type()` in `crates/core/src/expr/scope.rs`,
which types every member an expression can read. Each listed name and member is bound in a
real editor, and the binding must evaluate without an error.
"""

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DOC = ROOT / "docs/reference/expressions.md"
SCOPE = ROOT / "crates/core/src/expr/scope.rs"

# Names in the Names table that are examples, not names of the language.
EXAMPLES = {"title", "card"}
# Members of a component's values, not of an element: `outputs.previous`, `outputs.at_end(n)`.
OUTPUT_MEMBERS = {"previous", "at_end"}
# Members of components only; tests/python/test_programmable_components.py evaluates them.
COMPONENT_MEMBERS = {"params", "ports", "outputs"}

SETUP = (
    "box = Rect(x=10, y=20, w=100, h=50, name='box')",
    "t = Text('a «w:word» b', name='t')",
    "code = Code('a\\nb\\nc', name='code')",
    "p = Line(x=0, y=0, x2=100, y2=0, name='p')",
    "f = Math('x^2', name='f')",
    "g = Group(Rect(w=10, h=10), name='g', padding=5)",
    "g.vars.count = 3",
    "probe = Rect(name='probe')",
)
# How to read each member that is not a plain number, point or color of `box`: the property to
# bind and the expression.
MEMBER_PROBES = {
    "point": ("pos", "box.point(0.5, 1)"),
    "edge_toward": ("pos", "box.edge_toward((0, 0), 5)"),
    "tag": ("x", 't.tag("w").x'),
    "line": ("x", "code.line(2).y"),
    "lines": ("x", "code.lines(1, 2).h"),
    "start": ("pos", "p.start"),
    "end": ("pos", "p.end"),
    "at": ("pos", "p.at(0.5)"),
    "tangent": ("pos", "p.tangent(0.5)"),
    "content": ("x", "g.content.x"),
    "zoom": ("x", "g.zoom"),
    "focus": ("pos", "g.focus"),
    "vars": ("x", "g.vars.count"),
    "baseline": ("y", "f.baseline"),
    "ascent": ("y", "f.ascent"),
}
NAME_PROBES = {
    "self": ("x", "self.w"),
    "parent": ("x", "parent.w"),
    "slide": ("x", "slide.w"),
    "fill": ("w", "fill"),
    "rel": ("w", "rel(0.5)"),
}


def first_cells(section: str) -> list[str]:
    """The first cell of each row of the table under `## section`."""
    text = DOC.read_text()
    body = text.split(f"## {section}\n", 1)[1].split("\n## ", 1)[0]
    rows = [line for line in body.splitlines() if line.startswith("| ") and not line.startswith("|---")]
    return [row.split(" | ")[0].lstrip("| ") for row in rows[1:]]


def code_words(cell: str) -> list[str]:
    """The words in backticks: `x y w h` gives four, `tag("name")` gives `tag("name")`."""
    return [word for code in re.findall(r"`([^`]+)`", cell) for word in re.findall(r"\w+(?:\([^)]*\))?(?:\.\w+(?:\([^)]*\))?)*", code)]


def documented_members() -> set[str]:
    return {word.split("(")[0].split(".")[0] for cell in first_cells("Members of an element")
            for word in code_words(cell)}


def documented_names() -> set[str]:
    """Names, with `scene.step` and the like kept whole."""
    found = set()
    for cell in first_cells("Names"):
        for word in code_words(cell):
            head = word.split("(")[0].split(".")[0]
            found.add(word if head in ("scene", "deck") else head)
    return found - EXAMPLES


def language_members() -> set[str]:
    """The members `member_type()` types, the members an expression can read of an element."""
    source = SCOPE.read_text()
    body = source.split("fn member_type(", 1)[1].split("_ if base == Ty::Element", 1)[0]
    members = set(re.findall(r'"(\w+)"', body))
    assert len(members) > 30, "member_type() changed shape; update this test"
    return members


def works(console, target: str, expression: str) -> str | None:
    """Binds `probe.target` to the expression; returns the error, or None if it evaluates."""
    errors = console.error_texts(console.run(f"probe.{target} = expr({expression!r})"))
    if errors:
        return errors[0]
    view = console.view(console.value("probe.id").strip("'"))
    bindings = [r["binding"] for r in view["single"]["rows"] if r.get("binding")]
    # A pair such as `pos` shows as its `x` and `y` rows, both with the binding `pos`.
    return next(b for b in bindings if b["key"] == target)["error"]


def test_every_member_the_language_knows_is_listed():
    missing = language_members() - documented_members() - OUTPUT_MEMBERS
    assert not missing, f"not in the Members table of {DOC.name}: {sorted(missing)}"


def test_every_listed_member_and_name_works(console):
    for line in SETUP:
        console.ok(line)
    failed = {}
    for member in sorted(documented_members() - COMPONENT_MEMBERS):
        if member in MEMBER_PROBES:
            probes = [MEMBER_PROBES[member]]
        else:
            probes = [(target, f"box.{member}") for target in ("x", "pos", "fill")]
        problems = [works(console, *probe) for probe in probes]
        if all(problems):
            failed[member] = problems[0]
    box_id = console.value("box.id").strip("'")
    names = {**NAME_PROBES, "ids": ("x", f"ids.{box_id}.x")}
    for name in sorted(documented_names()):
        probe = ("x", name) if name.startswith(("scene.", "deck.")) else names.get(name)
        assert probe is not None, f"no probe for the name {name}: add one to NAME_PROBES"
        if problem := works(console, *probe):
            failed[name] = problem
    assert not failed, f"listed in {DOC.name} but refused: {failed}"
