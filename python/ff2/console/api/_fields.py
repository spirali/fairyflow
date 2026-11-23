"""The checks and property factories the element members are built from."""

from __future__ import annotations

import json

from .. import checks
from ..expr import Expr
from ff2 import _native

from ._common import _element_label, _labelled, _number
from .geometry import Point


def _field(key: str, kinds: tuple[str, ...], doc: str | None = None, check=None):
    """A stored field available on some kinds of element. `check` validates a new value."""

    def getter(self):
        data = self._data_of(kinds, key)
        value = data.get(key)
        return _number(value) if checks.is_number(value) else value

    @_labelled(_element_label(key, False))
    def setter(self, value):
        self._data_of(kinds, key)
        if check is not None:
            check(f"{self._id}.{key}", None, value)
        self._write(**{key: value})

    return property(getter, setter, doc=doc)


def _style_field(key: str, kinds: tuple[str, ...], doc: str, check):
    """A text or code style member (feature 015): always set, so `None` is refused. `check`
    validates a new value and returns what is stored."""

    def getter(self):
        value = self._data_of(kinds, key).get(key)
        return _number(value) if checks.is_number(value) else value

    @_labelled(_element_label(key, False))
    def setter(self, value):
        data = self._data_of(kinds, key)
        member = f"{self._id}.{key}"
        if value is None:
            _native.missing_value(key)
        self._write(**{key: check(member, None, value)})

    return property(getter, setter, doc=doc)


def _with_component_box(style: property) -> property:
    """`size` is a text or code element's font size, and a component's box as `(w, h)`."""

    def getter(self):
        if self._data()["kind"] == "component":
            return Point(self.w, self.h)
        return style.fget(self)

    @_labelled(_element_label("size", False))
    def setter(self, value):
        if self._data()["kind"] == "component":
            w, h = checks.point(f"{self._id}.size", None, value)
            self._set_box(w, h)
            return
        style.fset(self, value)

    return property(
        getter, setter, doc=f"{style.__doc__} For a component: its box as `(w, h)`; assigning it regenerates the children."
    )


def _font_name(member: str, argument: str | None, value) -> str:
    checks.text(member, argument, value)
    if not value.strip():
        raise checks.wrong_value(member, argument, "a font name", value)
    return value


def _check_head_style(member: str, value) -> None:
    """A head style name, refused with the core's message naming `start_head` or `end_head`."""
    if not isinstance(value, str):
        raise checks.wrong_type(member, None, "a head style", value)
    _native.parse_head_style(member.rsplit(".", 1)[-1], value)


def _check_head(member: str, value) -> None:
    if isinstance(value, (tuple, list)):
        if len(value) != 2:
            raise checks.wrong_type(member, None, "a style or (style, size)", value)
        _check_head_style(member, value[0])
        checks.positive(member, "size", value[1])
    else:
        _check_head_style(member, value)


# What the core's member table says can be bound or keyed; `scale` and `align` are the console's
# names for the two axes together.
_MEMBERS = {member["name"]: member for member in _native.members()}


_BINDABLE = tuple(name for name, member in _MEMBERS.items() if member["bindable"])


RUNS = ("row", "column")


GROUPS = ("group", *RUNS)


# What holds children a script can read: groups, and components with their stored output.
CONTAINERS = (*GROUPS, "component")


_HALF = 0.5


_ALIGN_NAMES = {"start": 0, "center": 0.5, "end": 1}


def _shown_kind(data: dict) -> str:
    """What the author calls an element: a group with a direction is a row or a column."""
    return _native.shown_name(json.dumps(data))


def _run_align(direction: str, name: str) -> list:
    """A row's or column's alignment pair from a start/center/end name on the cross axis."""
    cross = _ALIGN_NAMES[name]
    return [cross, _HALF] if direction == "column" else [_HALF, cross]


def _length(member: str, argument: str | None, value):
    """A length as stored: positive pixels."""
    if isinstance(value, Expr) or (isinstance(value, str) and value == "fill"):
        return value
    if isinstance(value, str) or not checks.is_number(value):
        raise checks.wrong_type(member, argument, "a positive number", value)
    return checks.positive(member, argument, value)


def _optional_length(member: str, argument: str | None, value):
    return None if value is None else _length(member, argument, value)


def _stored_length(stored):
    """A stored length back as the console shows it."""
    return None if stored is None else _number(stored)


def _is_auto(data: dict) -> bool:
    """Whether an element has no position of its own and is placed by its parent."""
    return "x" not in data


def _position(member: str, x, y):
    """`(x, y)` checked as numbers, or `None` when neither is given (automatic placement)."""
    if x is None and y is None:
        return None
    if x is not None:
        checks.number(member, "x", x)
    if y is not None:
        checks.number(member, "y", y)
    if x is None or y is None:
        missing, given = ("x", "y") if x is None else ("y", "x")
        raise checks.wrong_value(
            member, missing, f"given with {given}, or both left out for automatic placement", None
        )
    return (x, y)


def _align_value(member: str, argument: str | None, value) -> list:
    """An alignment pair `[fx, fy]` from `(fx, fy)`, one fraction for both axes, or a name."""
    if isinstance(value, str):
        checks.choice(member, argument, value, tuple(_ALIGN_NAMES))
        fraction = _ALIGN_NAMES[value]
        return [fraction, fraction]
    if checks.is_number(value):
        return [value, value]
    if (
        isinstance(value, (tuple, list))
        and len(value) == 2
        and all(checks.is_number(v) for v in value)
    ):
        return list(value)
    raise checks.wrong_type(
        member, argument, "fractions (fx, fy), one fraction, or start, center or end", value
    )


def _choice_check(options):
    return lambda member, argument, value: checks.choice(member, argument, value, options)


def _paint_field(doc: str | None = None):
    kinds = ("rect", "ellipse", "path")

    def getter(self):
        data = self._data_of(kinds, "fill")
        if data.get("fill") is None and not self._ctx.doc.is_animated(self._scene, self._id, ["fill"]):
            return None
        return self._value_of("fill")

    @_labelled(_element_label("fill", False))
    def setter(self, value):
        data = self._data_of(kinds, "fill")
        member = f"{self._id}.fill"
        if value is None:
            # Rectangles, ellipses and paths may have no fill (feature 012, FR-022).
            if self._ctx.doc.is_animated(self._scene, self._id, ["fill"]):
                raise ValueError(f"{member}: fill is animated; clear its keys first")
            self._write(fill=None)
            return
        checks.color(member, None, value)
        if self._ctx.doc.is_animated(self._scene, self._id, ["fill"]):
            self._edit(fill=value)
        else:
            self._write(fill=value)

    return property(getter, setter, doc=doc)


def _stroke_field(kinds: tuple[str, ...], doc: str | None = None):
    names = ["stroke_color", "stroke_width"]

    def getter(self):
        stroke = self._data_of(kinds, "stroke").get("stroke")
        if stroke is None and not self._ctx.doc.is_animated(self._scene, self._id, names):
            return None
        return (self._value_of("stroke_color"), _number(self._value_of("stroke_width")))

    @_labelled(_element_label("stroke", False))
    def setter(self, value):
        self._data_of(kinds, "stroke")
        if value is None:
            self._write(stroke=None)
            return
        member = f"{self._id}.stroke"
        if not isinstance(value, (tuple, list)) or len(value) != 2:
            raise checks.wrong_type(member, None, "(color, width) or None", value)
        color, width = value
        checks.color(member, "color", color)
        checks.positive(member, "width", width)
        if self._ctx.doc.is_animated(self._scene, self._id, names):
            self._edit(stroke_color=color, stroke_width=width)
        else:
            self._write(stroke={"color": color, "width": width})

    return property(getter, setter, doc=doc)


_LATE: dict[str, tuple[str, ...]] = {}
