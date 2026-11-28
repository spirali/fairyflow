import sys
from pathlib import Path

from fairyflow_docs.reference import Page, generate, missing_docstrings, render_page

sys.path.insert(0, str(Path(__file__).parent / "fixtures"))
import fake_api


def pages():
    return [
        Page("names", "Top-level names", "Names.", names={
            "Rect": ("constructor", fake_api.Scene.Rect, None),
            "cue": ("function", fake_api._cue_function(None), None),
            "scene": ("read-only property", None, "The current scene."),
        }),
        Page("element", "Element", "An element.", cls=fake_api.Element),
        Page("scene", "Scene", "A scene.", cls=fake_api.Scene),
    ]


def test_members_have_signatures_without_self():
    text = render_page(pages()[1])
    assert "### `move(dx, dy)`" in text
    assert "self" not in text
    assert "_private" not in text


def test_properties_are_marked_settable_or_read_only():
    text = render_page(pages()[1])
    assert "### `x` {#element-x}\n\n*property*" in text
    assert "### `id` {#element-id}\n\n*read-only property*" in text


def test_top_level_names_are_listed_as_typed():
    text = render_page(pages()[0])
    assert "### `Rect(x=0, y=0, w=200, h=100, name=None)`" in text
    assert "Scene.Rect" not in text
    assert "### `cue(name=None)`" in text


def test_missing_docstrings_are_reported_exactly():
    assert missing_docstrings(pages()) == ["Element.undocumented", "Scene"]


def test_generate_writes_index_and_pages(tmp_path):
    missing = generate(pages(), tmp_path)
    assert sorted(p.name for p in tmp_path.iterdir()) == ["element.md", "index.md", "names.md", "scene.md"]
    assert "[Element](element.md)" in (tmp_path / "index.md").read_text()
    assert missing == ["Element.undocumented", "Scene"]
