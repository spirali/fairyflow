"""The documentation has every page of the final skeleton (FR-004, FR-008)."""

import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
EXPECTED = [
    "index.md",
    "philosophy.md",
    "getstarted.md",
    "tutorial/index.md",
    "tutorial/1-title-slide.md",
    "tutorial/2-reveal-list.md",
    "tutorial/3-code-slide.md",
    "tutorial/4-drawing.md",
    "tutorial-sieve/index.md",
    "tutorial-sieve/1-grid.md",
    "tutorial-sieve/2-sieve.md",
    "tutorial-sieve/3-finish.md",
    "tutorial-sieve/4-line-up.md",
    "concepts.md",
    "api-tour.md",
    "guides/editor.md",
    "guides/console.md",
    "shortcuts.md",
    "guides/shapes.md",
    "guides/styles.md",
    "guides/text.md",
    "guides/code.md",
    "guides/math.md",
    "guides/images.md",
    "guides/paths-arrows.md",
    "guides/groups.md",
    "guides/layout.md",
    "guides/components.md",
    "guides/expressions.md",
    "guides/variables.md",
    "guides/animation.md",
    "guides/zoom.md",
    "guides/present.md",
    "guides/export.md",
    "guides/project-files.md",
    "guides/prologue.md",
    "reference/index.md",
]
# Pages about features that are not built yet, with the milestone that brings them.
PLANNED: dict[str, str] = {}


def flatten(nav):
    for item in nav:
        if isinstance(item, str):
            yield item
        else:
            for children in item.values():
                yield from flatten(children)


def nav_pages():
    config = tomllib.loads((ROOT / "zensical.toml").read_text())
    return list(flatten(config["project"]["nav"]))


def test_nav_lists_the_skeleton_in_order():
    pages = [p for p in nav_pages() if not p.startswith("reference/") or p == "reference/index.md"]
    assert pages == EXPECTED


def test_every_written_page_exists():
    for page in EXPECTED:
        if not page.startswith("reference/"):
            assert (ROOT / "docs" / page).is_file(), page


def test_planned_pages_say_so():
    for page, milestone in PLANNED.items():
        assert f'!!! todo "Planned for {milestone}' in (ROOT / "docs" / page).read_text(), page
