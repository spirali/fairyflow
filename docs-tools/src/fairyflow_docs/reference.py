"""Checks the API reference against the console API.

The reference pages in `docs/reference/` are written by hand, as `::: fairyflow.Element`
directives that mkdocstrings fills from the generated stub `python/fairyflow/__init__.pyi`. A
directive for the whole module, `::: fairyflow`, lists the names it shows under `members:`. A
class may be shown in parts, as `element.md` does: one directive with its heading and
`members: false`, then one per section, each with a `members:` list. This module checks that
the pages show every public name once, every member of a class shown in parts in exactly one
part, and that everything they show has a docstring.
"""

from __future__ import annotations

import re
from collections import Counter
from dataclasses import dataclass
from pathlib import Path

# Public names that a page describes in its own words, as they are not in the stub or not
# objects of their own: the page that must mention each.
HAND_WRITTEN = {"ff": "names.md", "BUILTIN_FUNCTIONS": "ff.md"}

_DIRECTIVE = re.compile(r"^::: fairyflow(?:\.(\w+))?[ \t]*$")
_MEMBER = re.compile(r"^\s+- (\w+)\s*$")


@dataclass
class Directive:
    page: str
    target: str | None  # a top-level name, or None for the whole module
    members: list[str] | None  # None for all of them; empty for `members: false`


def _members_option(options: list[str]) -> list[str] | None:
    members = None
    for option in options:
        stripped = option.strip()
        if stripped == "members: false":
            return []
        if stripped == "members:":
            members = []
        elif members is not None and (member := _MEMBER.match(option)):
            members.append(member.group(1))
        elif members is not None and stripped:
            break
    return members


def directives(pages: dict[str, str]) -> list[Directive]:
    """The `:::` directives of `pages` (file name -> Markdown), with their `members:` option."""
    found = []
    for page, text in sorted(pages.items()):
        lines = text.splitlines()
        for i, line in enumerate(lines):
            if not (match := _DIRECTIVE.match(line)):
                continue
            options = []
            for option in lines[i + 1:]:
                if option.strip() and not option[:1].isspace():
                    break
                options.append(option)
            found.append(Directive(page, match.group(1), _members_option(options)))
    return found


def shown_names(pages: dict[str, str]) -> dict[str, list[str]]:
    """Each top-level name the pages show, with the pages of its directives (a class shown in
    parts is listed once per part)."""
    shown: dict[str, list[str]] = {}
    for directive in directives(pages):
        if directive.target is None:
            for name in directive.members or ():
                shown.setdefault(name, []).append(directive.page)
        else:
            shown.setdefault(directive.target, []).append(directive.page)
    return shown


def _stub_objects(stub_dir: Path) -> dict:
    """The stub's public top-level objects by name, read by griffe as mkdocstrings reads them."""
    import griffe

    module = griffe.load(
        "fairyflow", search_paths=[str(stub_dir)], allow_inspection=False,
        extensions=griffe.load_extensions("fairyflow_docs.griffe_stub"),
    )
    return {name: obj for name, obj in module.members.items()
            if not obj.is_alias and not name.startswith("_")}


def _public_members(obj) -> list[str]:
    return [name for name in obj.members if not name.startswith("_")]


def _missing_docstrings(name: str, obj, members: list[str] | None = None) -> list[str]:
    missing = [] if obj.docstring else [name]
    if obj.is_class:
        for member in _public_members(obj) if members is None else members:
            if member in obj.members and not obj.members[member].docstring:
                missing.append(f"{name}.{member}")
    return missing


def _parts_problems(name: str, obj, parts: list[Directive]) -> list[str]:
    """What is wrong with a class shown in parts: members shown twice, in no part, or not in
    the stub, and members without a docstring."""
    counts = Counter(member for part in parts for member in part.members)
    pages = ", ".join(sorted({part.page for part in parts}))
    found = [f"{name}.{m} (shown more than once in {pages})" for m, n in sorted(counts.items()) if n > 1]
    found += [f"{name}.{m} (shown in {pages} but not in the stub)" for m in sorted(counts)
              if m not in obj.members]
    found += [f"{name}.{m} (not in the reference)" for m in sorted(_public_members(obj))
              if m not in counts]
    return found + _missing_docstrings(name, obj, sorted(counts))


def problems(pages: dict[str, str], objects: dict, public: set[str],
             language_functions: set[str] = frozenset()) -> list[str]:
    """What is wrong with the reference: public names it does not show, names it shows twice
    or that the stub lacks, objects without a docstring, and expression functions that the
    expression language page does not link to."""
    found = []
    by_class: dict[str, list[Directive]] = {}
    for directive in directives(pages):
        if directive.target is not None:
            by_class.setdefault(directive.target, []).append(directive)
    for name, where in sorted(shown_names(pages).items()):
        if name not in objects:
            found.append(f"{name} (shown in {', '.join(sorted(set(where)))} but not in the stub)")
            continue
        own = by_class.get(name, [])
        whole = [d for d in own if d.members is None]
        in_module = len(where) - len(own)  # listed under a `::: fairyflow` directive
        if in_module > 1 or (in_module and own) or len(whole) > 1 or (whole and len(own) > 1):
            found.append(f"{name} (shown more than once: {', '.join(where)})")
        elif own and not whole:
            found.extend(_parts_problems(name, objects[name], own))
        else:
            found.extend(_missing_docstrings(name, objects[name]))
    for name, page in HAND_WRITTEN.items():
        if not re.search(rf"`(ff\.)?{name}\b", pages.get(page, "")):
            found.append(f"{name} (not mentioned in {page})")
    covered = set(shown_names(pages)) | set(HAND_WRITTEN)
    found.extend(f"{name} (not in the reference)" for name in sorted(public - covered))
    language = pages.get("expressions.md", "")
    found.extend(f"{name} (not linked from expressions.md)" for name in sorted(language_functions)
                 if f"][fairyflow.{name}]" not in language)
    return found


def public_names(stub_objects: dict) -> set[str]:
    """Everything a console user or project code can name: the console's names, the members
    of `ff`, and the stub's classes."""
    from fairyflow.console import expr
    from fairyflow.console.api.project import _CONSOLE_NAMES

    names = set(_CONSOLE_NAMES)
    names.update(n for n in vars(type(expr.ff)) if not n.startswith("_"))
    names.update(name for name, obj in stub_objects.items() if obj.is_class)
    return names


def check_console_reference(docs: Path, stub_dir: Path) -> list[str]:
    from fairyflow.console.expr import LANGUAGE_FUNCTIONS

    pages = {path.name: path.read_text() for path in sorted((docs / "reference").glob("*.md"))}
    objects = _stub_objects(stub_dir)
    return problems(pages, objects, public_names(objects), set(LANGUAGE_FUNCTIONS))
