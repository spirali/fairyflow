"""The console audit (feature 008, User Story 5): every public member rejects wrong arguments
clearly, before changing anything, and no member is left out."""

import inspect

import pytest
from audit_cases import CASES, FINGERPRINT, NO_ARGUMENTS, SETUP

from fairyflow.console import api

# The classes whose members the console exposes, by the names the cases use.
CLASSES = {
    "SceneRef": api.SceneRef,
    "Element": api.Element,
    "Collection": api.Collection,
    "Part": api.Part,
    "Segment": api.Segment,
    "Segments": api.Segments,
    "Playhead": api.Playhead,
    "Project": api.Project,
    "Styles": api.Styles,
    "Style": api.Style,
    "Scenes": api.Scenes,
    "Slide": api.Slide,
    "NodeRef": api.NodeRef,
    "NodeList": api.NodeList,
}
DUNDERS = {"__getitem__", "__add__", "__len__", "__iter__"}
TOP_LEVEL = {
    "Node()", "cue()", "paste()", "undo()", "redo()", "reload_prologue()", "expr()", "rel()",
    "export_package()", "export_pdf()",
}
# Their errors name the command as the export's contract writes it, without parentheses.
EXPORTS = {"export_package()", "export_pdf()"}


def public_members() -> set[str]:
    found = set(TOP_LEVEL)
    for label, cls in CLASSES.items():
        for name, value in inspect.getmembers(cls):
            if name.startswith("_") and name not in DUNDERS:
                continue
            if isinstance(value, property):
                found.add(f"{label}.{name}{'=' if value.fset else ''}")
            elif callable(value):
                found.add(f"{label}.{name}()")
    # A settable property is covered by its setter's cases; reading needs none.
    return found


def test_every_public_member_is_audited():
    covered = set(CASES) | NO_ARGUMENTS
    missing = sorted(public_members() - covered)
    assert not missing, f"members with no audit cases: {missing}"
    stale = sorted(covered - public_members())
    assert not stale, f"audit cases for members that do not exist: {stale}"


def mention(member: str) -> str:
    """The text a member's error must contain: `name(` for functions, `name:` for setters (the
    core's refusals say `weight: …`, the console's own `words.weight: …`)."""
    name = member.split(".")[-1]
    if member in EXPORTS:
        return name.removesuffix("()") + ":"
    if name.endswith("="):
        return name[:-1] + ":"
    if name in ("__getitem__()", "__add__()"):
        return ""
    return name[: name.index("(")] + "("


def all_cases():
    for member, calls in CASES.items():
        for template, argument, values in calls:
            for bad in values:
                yield pytest.param(member, template.format(bad=bad), argument, id=template.format(bad=bad))


@pytest.fixture(scope="module")
def audited(tmp_path_factory):
    from conftest import ConsoleClient, start_editor, stop_editor

    root = tmp_path_factory.mktemp("audit")
    editor = start_editor(root / "talk", root / "data")
    client = ConsoleClient(editor)
    client.ok(SETUP)
    yield client
    client.close()
    stop_editor(editor)


@pytest.mark.parametrize(("member", "call", "argument"), list(all_cases()))
def test_a_wrong_argument_is_refused_clearly(audited, member, call, argument):
    before = audited.value(FINGERPRINT[len("print(repr(") : -2])
    lines = audited.run(call)
    errors = [line["text"] for line in lines if line["kind"] == "error"]
    assert errors, f"{call} was accepted"
    message = errors[-1].strip().splitlines()[-1]
    kind = message.split(":")[0]
    assert kind in ("TypeError", "ValueError", "AttributeError", "LookupError", "IndexError"), message
    assert "Traceback" not in errors[-1], f"{call} showed a traceback: {errors[-1]}"
    expected = mention(member)
    assert expected in message, f"{call}: {message!r} does not name {expected!r}"
    if argument is not None and kind in ("TypeError", "ValueError"):
        assert argument in message, f"{call}: {message!r} does not name {argument!r}"
    after = audited.value(FINGERPRINT[len("print(repr(") : -2])
    assert after == before, f"{call} changed the document"
