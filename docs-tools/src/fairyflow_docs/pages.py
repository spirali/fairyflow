"""Finds the executable examples in documentation pages."""

from __future__ import annotations

import re
from dataclasses import dataclass
from pathlib import Path

from pymdownx.superfences import RE_OPTIONS

KINDS = {"fairyflow": "slide", "fairyflow-shot": "shot"}
_OPEN = re.compile(r"^(?P<indent>[ \t>]*)(?P<fence>`{3,}|~{3,})[ \t]*(?P<lang>[\w#.+-]*)(?P<rest>.*)$")


@dataclass(frozen=True)
class Example:
    page: str  # relative to docs/, with forward slashes
    index: int  # 1-based among the page's executable examples
    line: int  # 1-based line of the opening fence
    kind: str  # "slide" | "shot"
    source: str
    raw_options: dict

    @property
    def location(self) -> str:
        return f"docs/{self.page}:{self.line}: example {self.index}"


def normalize_source(source: str) -> str:
    """The form of a block's code used for keys, the same however Markdown indented it."""
    return "\n".join(line.rstrip() for line in source.strip("\n").splitlines())


def parse_option_text(text: str) -> dict[str, str]:
    """Parses `key="value"` and bare `key` options as pymdownx superfences does."""
    values = {}
    for match in RE_OPTIONS.finditer(text):
        value = match.group("value")
        values[match.group("key")] = match.group("key") if value is None else value
    return values


def examples_in_text(text: str, page: str) -> list[Example]:
    examples: list[Example] = []
    lines = text.splitlines()
    i = 0
    while i < len(lines):
        match = _OPEN.match(lines[i])
        if not match:
            i += 1
            continue
        indent, fence, lang = match.group("indent"), match.group("fence"), match.group("lang")
        close = re.compile(rf"^[ \t>]*{re.escape(fence[0])}{{{len(fence)},}}[ \t]*$")
        body = []
        j = i + 1
        while j < len(lines) and not close.match(lines[j]):
            line = lines[j]
            body.append(line[len(indent):] if line.startswith(indent) else line.lstrip())
            j += 1
        if lang in KINDS:
            examples.append(
                Example(
                    page=page,
                    index=len(examples) + 1,
                    line=i + 1,
                    kind=KINDS[lang],
                    source=normalize_source("\n".join(body)),
                    raw_options=parse_option_text(match.group("rest")),
                )
            )
        i = j + 1
    return examples


def find_examples(docs: Path, only: list[Path] | None = None) -> list[Example]:
    """Every executable example under `docs`, skipping the generated reference."""
    pages = sorted(docs.rglob("*.md"))
    if only:
        wanted = {p.resolve() for p in only}
        pages = [p for p in pages if p.resolve() in wanted]
    found = []
    for path in pages:
        relative = path.relative_to(docs).as_posix()
        if relative.startswith("reference/"):
            continue
        found.extend(examples_in_text(path.read_text(), relative))
    return found
