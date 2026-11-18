"""Argument checks for the console API, so a wrong value fails early and clearly.

Every message has one form, naming the member and the argument:

    TypeError: Rect(): w must be a number, got 'abc' (str)
    ValueError: Rect(): w must be greater than 0, got -5

`member` is a constructor or `Kind.method()` for functions, and `id.property` for setters, in
which case the argument name is left out: `arrow1.end: must be ...`.
"""

from __future__ import annotations



def _where(member: str, argument: str | None) -> str:
    return f"{member}: " if argument is None else f"{member}: {argument} "


def _given(value) -> str:
    return f"{value!r} ({type(value).__name__})"


def wrong_type(member: str, argument: str | None, expected: str, value) -> TypeError:
    return TypeError(f"{_where(member, argument)}must be {expected}, got {_given(value)}")


def wrong_value(member: str, argument: str | None, constraint: str, value) -> ValueError:
    return ValueError(f"{_where(member, argument)}must be {constraint}, got {value!r}")


def is_number(value) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def number(member: str, argument: str | None, value) -> float:
    if not is_number(value):
        raise wrong_type(member, argument, "a number", value)
    if value != value or value in (float("inf"), float("-inf")):
        raise wrong_value(member, argument, "a finite number", value)
    return value


def optional_number(member: str, argument: str | None, value):
    return None if value is None else number(member, argument, value)


def positive(member: str, argument: str | None, value) -> float:
    number(member, argument, value)
    if value <= 0:
        raise wrong_value(member, argument, "greater than 0", value)
    return value


def optional_positive(member: str, argument: str | None, value):
    return None if value is None else positive(member, argument, value)


def non_negative(member: str, argument: str | None, value) -> float:
    number(member, argument, value)
    if value < 0:
        raise wrong_value(member, argument, "0 or more", value)
    return value


def fraction(member: str, argument: str | None, value) -> float:
    number(member, argument, value)
    if not 0 <= value <= 1:
        raise wrong_value(member, argument, "between 0 and 1", value)
    return value


def integer(member: str, argument: str | None, value) -> int:
    if not isinstance(value, int) or isinstance(value, bool):
        raise wrong_type(member, argument, "a whole number", value)
    return value


def index(member: str, argument: str | None, value, length: int, allow_end: bool = False) -> int:
    """An index into `length` items, counting from the end when negative."""
    integer(member, argument, value)
    top = length if allow_end else length - 1
    resolved = value + length if value < 0 else value
    if not 0 <= resolved <= top:
        raise wrong_value(member, argument, f"between 0 and {top}", value)
    return resolved


def drawings(member: str, argument: str | None, value) -> str:
    """The answer to what a copied drawing's `.kra` file does: `"copy"` or `"share"`."""
    if not isinstance(value, str):
        raise wrong_type(member, argument, '"copy" or "share"', value)
    if value not in ("copy", "share"):
        raise ValueError(f'{member}: {argument} must be "copy" or "share", not {value!r}')
    return value


def boolean(member: str, argument: str | None, value) -> bool:
    if not isinstance(value, bool):
        raise wrong_type(member, argument, "True or False", value)
    return value


def weight(member: str, argument: str | None, value) -> int:
    """A font weight as markup accepts it: 1 to 1000, "normal" (400) or "bold" (700)."""
    names = {"normal": 400, "bold": 700}
    if isinstance(value, str) and value in names:
        return names[value]
    if isinstance(value, bool) or not isinstance(value, int):
        raise wrong_type(member, argument, 'a weight from 1 to 1000, "normal" or "bold"', value)
    if not 1 <= value <= 1000:
        raise wrong_value(member, argument, "from 1 to 1000", value)
    return value


def text(member: str, argument: str | None, value) -> str:
    if not isinstance(value, str):
        raise wrong_type(member, argument, "a string", value)
    return value


def optional_text(member: str, argument: str | None, value):
    return None if value is None else text(member, argument, value)


def choice(member: str, argument: str | None, value, options) -> str:
    if not isinstance(value, str):
        raise wrong_type(member, argument, "a string", value)
    if value not in options:
        raise wrong_value(member, argument, f"one of {', '.join(options)}", value)
    return value


_COLOR = 'a CSS color such as "red" or "#968ae0", or a project color name'

#: The names under `[colors]` in project.toml, set when a command begins (feature 015).
project_colors: set[str] = set()


def color(member: str, argument: str | None, value) -> str:
    if not isinstance(value, str):
        raise wrong_type(member, argument, _COLOR, value)
    from ff2._native import is_css_color

    if not is_css_color(value) and value not in project_colors:
        raise wrong_value(member, argument, _COLOR, value)
    return value


def optional_color(member: str, argument: str | None, value):
    return None if value is None else color(member, argument, value)


def point(member: str, argument: str | None, value) -> tuple[float, float]:
    if (
        not isinstance(value, (tuple, list))
        or len(value) != 2
        or not all(is_number(v) for v in value)
    ):
        raise wrong_type(member, argument, "a point (x, y)", value)
    return (value[0], value[1])


def pair(member: str, argument: str | None, value, what: str = "a pair (dx, dy)"):
    if (
        not isinstance(value, (tuple, list))
        or len(value) != 2
        or not all(is_number(v) for v in value)
    ):
        raise wrong_type(member, argument, what, value)
    return (value[0], value[1])


def anchor_or_point(member: str, argument: str | None, value, anchor_type):
    if isinstance(value, anchor_type):
        return value
    if (
        isinstance(value, (tuple, list))
        and len(value) == 2
        and all(is_number(v) for v in value)
    ):
        return (value[0], value[1])
    raise wrong_type(member, argument, "a point (x, y) or an anchor such as box.right", value)


def element_of(member: str, argument: str | None, value, element_type, kinds=None):
    if not isinstance(value, element_type):
        raise wrong_type(member, argument, "an element", value)
    if kinds is not None and value.kind not in kinds:
        raise wrong_value(member, argument, f"a {' or '.join(kinds)}", value)
    return value


def name(member: str, argument: str | None, value):
    """An element or scene name; the document checks the naming rules."""
    return None if value is None else text(member, argument, value)


def times(member: str, argument: str | None, value) -> list[float]:
    """One time or a list of times in seconds, each 0 or more."""
    if isinstance(value, (list, tuple)):
        if not value:
            raise wrong_value(member, argument, "one time or a non-empty list of times in seconds", value)
        return [non_negative(member, argument, item) for item in value]
    return [non_negative(member, argument, value)]
