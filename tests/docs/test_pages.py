from pathlib import Path

from fairyflow_docs.pages import examples_in_text, find_examples

FIXTURE = Path(__file__).parent / "fixtures" / "page.md"


def test_finds_fairyflow_and_shot_blocks_with_positions():
    found = examples_in_text(FIXTURE.read_text(), "page.md")
    assert [(e.index, e.line, e.kind) for e in found] == [(1, 3, "slide"), (2, 14, "shot"), (3, 24, "slide")]


def test_sources_are_dedented_and_trimmed():
    found = examples_in_text(FIXTURE.read_text(), "page.md")
    assert found[0].source == "Rect(x=1)"
    assert found[1].source == "rect1.select()"
    assert found[2].source == "Rect(x=4)\ncue()"


def test_options_are_parsed_like_superfences():
    found = examples_in_text(FIXTURE.read_text(), "page.md")
    assert found[1].raw_options == {"typed": "sel.x = 10", "crop": "console"}
    assert found[2].raw_options == {"show": "cues", "hl_lines": "1"}


def test_nested_and_plain_fences_are_not_examples():
    sources = [e.source for e in examples_in_text(FIXTURE.read_text(), "page.md")]
    assert "Rect(x=2)" not in sources and "Rect(x=3)" not in sources


def test_location_names_page_line_and_index():
    found = examples_in_text(FIXTURE.read_text(), "guides/x.md")
    assert found[1].location == "docs/guides/x.md:14: example 2"


def test_examples_are_found_in_subfolders(tmp_path):
    (tmp_path / "reference").mkdir()
    (tmp_path / "reference" / "a.md").write_text("```fairyflow\nRect()\n```\n")
    (tmp_path / "b.md").write_text("```fairyflow\nRect()\n```\n")
    assert [e.page for e in find_examples(tmp_path)] == ["b.md", "reference/a.md"]


def test_a_failing_formatter_shows_an_error_instead_of_plain_text(monkeypatch):
    import markdown
    from fairyflow_docs import fence

    def broken(*args, **kwargs):
        raise KeyError("shot")

    monkeypatch.setattr(fence, "_format", broken)
    md = markdown.Markdown(
        extensions=["pymdownx.superfences"],
        extension_configs={"pymdownx.superfences": {"custom_fences": [
            {"name": "fairyflow", "class": "fairyflow", "format": fence.fairyflow_fence,
             "validator": fence.fairyflow_validator},
        ]}},
    )
    html = md.convert("```fairyflow\nRect()\n```\n")
    assert "fairyflow-error" in html and "KeyError" in html
