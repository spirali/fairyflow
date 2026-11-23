"""Feature 024, FR-011/SC-005: a refused edit gives the same message from the properties panel and
from the console, and the message starts with the member's name."""

import pytest

# (setup, element, member, panel value, console assignment)
CASES = {
    "weight above 1000": ("t = Text('hi')", "text1", "weight", 2000, "text1.weight = 2000"),
    "weight below 1": ("t = Text('hi')", "text1", "weight", 0, "text1.weight = 0"),
    "no text style": ("t = Text('hi')", "text1", "font", None, "text1.font = None"),
    "automatic rect size": ("r = Rect(w=10, h=10)", "rect1", "w", None, "rect1.w = None"),
    "automatic ellipse size": ("e = Ellipse(w=10, h=10)", "ellipse1", "w", None, "ellipse1.w = None"),
    "unknown head style": (
        "a = Arrow((0, 0), (100, 0))",
        "path1",
        "start_head",
        "wobbly",
        "path1.start_head = 'wobbly'",
    ),
    "heads without a stroke": (
        "a = Arrow((0, 0), (100, 0), end_head='none'); a.stroke = None",
        "path1",
        "end_head",
        "triangle",
        "path1.end_head = 'triangle'",
    ),
}


def plain(message: str) -> str:
    """The message without the exception type the console puts in front."""
    head, _, rest = message.partition(": ")
    return rest if head.endswith("Error") else message


def refusal_of_panel(console, element, member, value) -> str:
    outcome = console.panel_edit([element], {"type": "set", "member": member, "value": value})
    assert outcome["type"] != "property_applied", outcome
    return outcome["text"]


@pytest.mark.parametrize("case", CASES)
def test_panel_and_console_refuse_with_the_same_message(console, case):
    setup, element, member, value, assignment = CASES[case]
    console.ok(setup)
    by_panel = plain(refusal_of_panel(console, element, member, value))
    by_console = console.errors(assignment)
    assert by_console, f"the console accepted {assignment}"
    message = plain(by_console[-1].strip().splitlines()[-1])
    assert message == by_panel
    # The member is named first: bare (`weight: …`) or after the element (`text1.weight: …`).
    named = message.split(":", 1)[0].rsplit(".", 1)[-1]
    assert named in (member, "heads"), message
