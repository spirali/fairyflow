"""The check of the hand-written API reference against the stub."""

import textwrap
from types import SimpleNamespace

from fairyflow_docs.reference import problems, shown_names


def obj(doc="Text.", **members):
    return SimpleNamespace(docstring=doc, is_class=bool(members) or doc == "class",
                           members={n: SimpleNamespace(docstring=d) for n, d in members.items()})


PAGES = {
    "element.md": "::: fairyflow.Element\n    options:\n      heading_level: 1\n",
    "names.md": textwrap.dedent("""\
        # Top-level names

        `ff` is the module.

        ::: fairyflow
            options:
              show_root_heading: false
              members:
                - scene
                - cue
        """),
    "ff.md": "`BUILTIN_FUNCTIONS` is a set.\n",
}
OBJECTS = {"Element": obj(x="X.", _private=None), "scene": obj(), "cue": obj()}


def test_directives_and_member_lists_are_read():
    assert shown_names(PAGES) == {"Element": ["element.md"], "scene": ["names.md"], "cue": ["names.md"]}


def test_a_complete_reference_has_no_problems():
    public = {"Element", "scene", "cue", "ff", "BUILTIN_FUNCTIONS"}
    assert problems(PAGES, OBJECTS, public) == []


def test_unshown_names_and_missing_docstrings_are_reported():
    objects = {**OBJECTS, "Element": obj(x=None), "cue": obj(doc=None)}
    found = problems(PAGES, objects, {"Element", "scene", "cue", "undo"})
    assert found == ["Element.x", "cue", "undo (not in the reference)"]


def test_names_shown_twice_or_not_in_the_stub_are_reported():
    pages = {**PAGES, "other.md": "::: fairyflow.Element\n::: fairyflow.Missing\n"}
    found = problems(pages, OBJECTS, set())
    assert "Element (shown more than once: element.md, other.md)" in found
    assert "Missing (shown in other.md but not in the stub)" in found


def test_hand_written_names_must_be_mentioned():
    pages = {**PAGES, "ff.md": "Nothing here.\n"}
    assert problems(pages, OBJECTS, set()) == ["BUILTIN_FUNCTIONS (not mentioned in ff.md)"]


def test_expression_functions_must_be_linked():
    pages = {**PAGES, "expressions.md": "[`sin(a)`][fairyflow.sin]\n"}
    found = problems(pages, OBJECTS, set(), {"sin", "cos"})
    assert found == ["cos (not linked from expressions.md)"]


PARTS = {
    "names.md": PAGES["names.md"].split("::: fairyflow")[0],
    "ff.md": PAGES["ff.md"],
    "element.md": textwrap.dedent("""\
        ::: fairyflow.Element
            options:
              heading_level: 1
              members: false

        ## Position

        ::: fairyflow.Element
            options:
              show_root_heading: false
              members:
                - x
                - y

        ## Look

        ::: fairyflow.Element
            options:
              show_root_heading: false
              members:
                - fill
        """),
}


def test_a_class_shown_in_parts_needs_every_member_once():
    objects = {"Element": obj(x="X.", y="Y.", fill="Fill.")}
    assert problems(PARTS, objects, {"Element"}) == []


def test_members_missing_from_parts_or_shown_twice_are_reported():
    objects = {"Element": obj(x="X.", y=None, fill="Fill.", w="W.")}
    pages = {**PARTS, "element.md": PARTS["element.md"].replace("        - fill", "        - fill\n        - x")}
    found = problems(pages, objects, {"Element"})
    assert found == [
        "Element.x (shown more than once in element.md)",
        "Element.w (not in the reference)",
        "Element.y",
    ]


def test_a_whole_class_and_parts_of_it_are_shown_twice():
    pages = {**PARTS, "other.md": "::: fairyflow.Element\n"}
    objects = {"Element": obj(x="X.", y="Y.", fill="Fill.")}
    assert problems(pages, objects, {"Element"})[0].startswith("Element (shown more than once")
