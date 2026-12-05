"""The checks and property factories the element members are built from."""

from __future__ import annotations

import json

from .. import checks
from ..expr import Expr
from ..gradient import Gradient
from fairyflow import _native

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


# The kinds with a fill and a stroke, from the member table.
_SHAPES = tuple(_MEMBERS["fill"]["kinds"])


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
    kinds = _SHAPES

    def getter(self):
        data = self._data_of(kinds, "fill")
        if data.get("fill") is None and not self._ctx.doc.is_animated(self._scene, self._id, ["fill"]):
            return None
        value = self._value_of("fill")
        return Gradient.from_json(value) if isinstance(value, dict) else value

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
        value = checks.fill(member, None, value)
        if self._ctx.doc.is_animated(self._scene, self._id, ["fill"]):
            self._edit(fill=value)
        else:
            self._write(fill=value)

    return property(getter, setter, doc=doc)


def _stroke_part(name: str, doc: str, check, read):
    """The outline's color or width on its own, so the other one stays inherited."""
    kinds = _SHAPES

    def getter(self):
        stroke = self._data_of(kinds, name).get("stroke")
        if stroke is None and not self._ctx.doc.is_animated(self._scene, self._id, [name]):
            return None
        return read(self._value_of(name))

    @_labelled(_element_label(name, False))
    def setter(self, value):
        self._data_of(kinds, name)
        if isinstance(value, Expr):
            self._bind(name, value)
            return
        check(f"{self._id}.{name}", None, value)
        if self._ctx.doc.is_animated(self._scene, self._id, [name]):
            self._edit(**{name: value})
        else:
            self._write(**{name: value})

    return property(getter, setter, doc=doc)


_LINE_CAPS = ("flat", "round", "square")


def _dash_lengths(member: str, argument: str | None, value) -> list:
    """A dash pattern as stored: a list of lengths of 0 or more; `None` or `[]` for solid."""
    if value is None:
        return []
    prefix = f"{member}: " if argument is None else f"{member}: {argument}: "
    listed = isinstance(value, (tuple, list))
    for item in value if listed else (value,):
        if not listed or not checks.is_number(item) or item != item or abs(item) == float("inf"):
            raise TypeError(f"{prefix}expected a list of numbers, got {item!r}")
        if item < 0:
            raise ValueError(f"{prefix}lengths must be 0 or more, got {item!r}")
    return list(value)


def _line_cap(member: str, argument: str | None, value) -> str:
    if value not in _LINE_CAPS:
        prefix = f"{member}: " if argument is None else f"{member}: {argument}: "
        kind = ValueError if isinstance(value, str) else TypeError
        raise kind(f"{prefix}expected 'flat', 'round' or 'square', got {value!r}")
    return value


def _stroke_of(element, member: str) -> dict:
    """An element's stroke, which `dash`, `dash_offset` and `line_cap` are members of."""
    stroke = element._data_of(_SHAPES, member).get("stroke")
    if stroke is None:
        raise ValueError(
            f"{element._id}.{member}: {element._id} has no stroke; set {element._id}.stroke first"
        )
    return stroke


def _stroke_member(name: str, doc: str, read, check):
    """A member of the stroke beside its color and width: `dash`, `dash_offset` or `line_cap`.
    `read` gives the shown value and `check` the stored one."""

    def getter(self):
        stroke = self._data_of(_SHAPES, name).get("stroke")
        names = ["stroke_color", "stroke_width"]
        if stroke is None and not self._ctx.doc.is_animated(self._scene, self._id, names):
            return None
        return read(self, stroke or {})

    @_labelled(_element_label(name, False))
    def setter(self, value):
        if isinstance(value, Expr):
            # Only reached by members without an expression key.
            advice = "; key it instead" if name == "dash" else ""
            raise ValueError(f"{self._id}.{name} takes no expression{advice}")
        _stroke_of(self, name)
        value = check(f"{self._id}.{name}", None, value)
        animatable = name != "line_cap"
        if animatable and self._ctx.doc.is_animated(self._scene, self._id, [name]):
            self._edit(**{name: value})
        else:
            self._write(**{name: value})

    return property(getter, setter, doc=doc)


def _offset_value(member: str, argument: str | None, value):
    if not checks.is_number(value) or value != value or abs(value) == float("inf"):
        prefix = f"{member}: " if argument is None else f"{member}: {argument}: "
        raise TypeError(f"{prefix}expected a number, got {value!r}")
    return value


def _dash_field():
    return _stroke_member(
        "dash",
        "The outline's dash pattern: lengths of dashes and gaps in turn, in slide pixels, such as\n"
        "`[12, 6]`. `[]` or `None` is solid, and an odd number of lengths repeats twice. `None` is\n"
        "read when there is no stroke. Animatable with `key()`.",
        lambda self, stroke: [_number(v) for v in self._value_of("dash")],
        _dash_lengths,
    )


def _dash_offset_field():
    return _stroke_member(
        "dash_offset",
        "How far along its dash pattern the outline starts, in slide pixels; changing it moves the\n"
        "dashes. Animatable with `key()`, and takes an expression.",
        lambda self, stroke: _number(self._value_of("dash_offset")),
        _offset_value,
    )


def _line_cap_field():
    return _stroke_member(
        "line_cap",
        'How the ends of an open path and of every dash are drawn: `"flat"` (the default), `"round"`\n'
        'or `"square"`. Not animatable.',
        lambda self, stroke: stroke.get("line_cap", "flat"),
        _line_cap,
    )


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
            if self._ctx.doc.is_animated(self._scene, self._id, names):
                raise ValueError(f"{self._id}.stroke: the stroke is animated; clear its keys first")
            self._write(stroke_width=0)
            # The dashes and line ends set on the element go with the stroke.
            own = self.overrides
            keyed = {
                name for name in ("dash", "dash_offset")
                if self._ctx.doc.is_animated(self._scene, self._id, [name])
            }
            dropped = [
                name for name in ("dash", "dash_offset", "line_cap")
                if name in own and name not in keyed
            ]
            if dropped:
                self.inherit(*dropped)
            return
        member = f"{self._id}.stroke"
        if not isinstance(value, (tuple, list)) or len(value) != 2:
            raise checks.wrong_type(member, None, "(color, width) or None", value)
        color, width = value
        checks._not_a_gradient(f"{self._id}.stroke_color", None, color)
        checks.color(member, "color", color)
        checks.positive(member, "width", width)
        if self._ctx.doc.is_animated(self._scene, self._id, names):
            self._edit(stroke_color=color, stroke_width=width)
            return
        self._write(stroke_color=color, stroke_width=width)

    return property(getter, setter, doc=doc)


_LATE: dict[str, tuple[str, ...]] = {}
