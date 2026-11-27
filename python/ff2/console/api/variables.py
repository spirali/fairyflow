"""Variables of a slide or a group."""

from __future__ import annotations

import json
import typing

from .. import checks
from ..expr import Bound, ColorValue, Const, Expr, Keys

from ._common import _labelled, _number
from .geometry import Point

if typing.TYPE_CHECKING:  # what `_LATE` hands over at run time, and names only annotations use
    from .timeline import _EASES, _segment_position


def _variable_json(value) -> tuple[str, str]:
    """The type name and file JSON of a plain Python value for a variable."""
    if isinstance(value, ColorValue):
        return "color", json.dumps(str(value))
    if isinstance(value, bool):
        return "bool", json.dumps(value)
    if isinstance(value, (int, float)):
        return "number", json.dumps(value)
    if isinstance(value, str):
        return "string", json.dumps(value)
    if isinstance(value, Point) or (isinstance(value, (tuple, list)) and len(value) == 2):
        x, y = value
        return "point", json.dumps([x, y])
    raise TypeError(
        f"a variable cannot hold {value!r} ({type(value).__name__}); use a number, bool, string, "
        "point or ff2.color(...)"
    )


def _from_variable_json(text: str):
    value = json.loads(text)
    if isinstance(value, list) and len(value) == 2:
        return Point(*value)
    return value


class Var:
    """One variable of a group or the slide. It reads as its current value and has `key()`."""

    __slots__ = ("_ctx", "_scene", "_owner", "_name")

    def __init__(self, ctx, scene, owner, name):
        self._ctx, self._scene, self._owner, self._name = ctx, scene, owner, name

    def _label(self) -> str:
        return f"{self._owner or 'slide'}.vars.{self._name}"

    @property
    def value(self):
        """The variable's value at the playhead."""
        return _from_variable_json(
            self._ctx.doc.variable_value(self._scene, self._name, self._owner)
        )

    @property
    def keys(self) -> list:
        """The variable's keys as `(segment, seconds, value, ease)`, empty unless it is keyed."""
        data = json.loads(self._ctx.doc.variable(self._scene, self._name, self._owner))
        scene = self._ctx.doc
        return [
            (k["seg"], k["at"] / 1000, _plain(k["v"]), k["ease"]) for k in data.get("keys", [])
        ]

    @_labelled(lambda self: f"{self._label()}.key()")
    def key(self, value, at=None, segment=None, ease=None) -> None:
        """Keys the variable at the playhead (or `at` seconds into `segment`)."""
        member = f"{self._label()}.key()"
        if at is not None:
            checks.non_negative(member, "at", at)
        if ease is not None:
            checks.choice(member, "ease", ease, _EASES)
        _, text = _variable_json(value)
        index = None
        if segment is not None:
            index = _segment_position(self._ctx, self._scene, segment, member, "segment")
        self._ctx.doc.key_variable(
            self._scene, self._name, text, ease or "linear", self._owner, index,
            None if at is None else at * 1000,
        )
        self._ctx.counts["keyed variable"] += 1

    def _key_edit(self, member, action, at, segment, ease=None) -> None:
        checks.non_negative(member, "at", at)
        index = _segment_position(self._ctx, self._scene, segment, member, "segment")
        self._ctx.doc.edit_variable_key(
            self._scene, self._name, action, index, at * 1000, ease, self._owner
        )

    @_labelled(lambda self: f"{self._label()}.remove_key()")
    def remove_key(self, at, segment=1) -> None:
        """Removes the key at `at` seconds into `segment` (from 1, or a cue name)."""
        self._key_edit(f"{self._label()}.remove_key()", "remove", at, segment)
        self._ctx.counts["removed key"] += 1

    @_labelled(lambda self: f"{self._label()}.ease_key()")
    def ease_key(self, ease, at, segment=1) -> None:
        """Sets how the value approaches the key at `at` seconds into `segment`."""
        member = f"{self._label()}.ease_key()"
        checks.choice(member, "ease", ease, _EASES)
        self._key_edit(member, "ease", at, segment, ease)
        self._ctx.counts["changed key"] += 1

    @_labelled(lambda self: f"{self._label()}.rename()")
    def rename(self, new_name) -> None:
        """Renames the variable, rewriting what refers to it."""
        self._ctx.doc.rename_variable(self._scene, self._name, new_name, self._owner)
        self._name = new_name
        self._ctx.counts["renamed variable"] += 1

    def definition(self):
        """How the variable gets its value: `Const`, `Keys` or `Bound`."""
        data = json.loads(self._ctx.doc.variable(self._scene, self._name, self._owner))
        if "expr" in data:
            return Bound(data["expr"]["="])
        if "keys" in data:
            return Keys(len(data["keys"]))
        return Const(self.value)

    # reads like its value
    def __eq__(self, other):
        return self.value == (other.value if isinstance(other, Var) else other)

    __hash__ = None

    def __float__(self):
        return float(self.value)

    def __int__(self):
        return int(self.value)

    def __bool__(self):
        return bool(self.value)

    def __str__(self):
        return str(self.value)

    def __repr__(self):
        return repr(self.value)

    def __format__(self, spec):
        return format(self.value, spec)

    def __iter__(self):
        return iter(self.value)

    def __getitem__(self, i):
        return self.value[i]

    def __add__(self, o):
        return self.value + o

    def __radd__(self, o):
        return o + self.value

    def __sub__(self, o):
        return self.value - o

    def __rsub__(self, o):
        return o - self.value

    def __mul__(self, o):
        return self.value * o

    def __rmul__(self, o):
        return o * self.value

    def __truediv__(self, o):
        return self.value / o

    def __lt__(self, o):
        return self.value < o

    def __gt__(self, o):
        return self.value > o

    def __le__(self, o):
        return self.value <= o

    def __ge__(self, o):
        return self.value >= o


def _plain(value):
    return Point(*value) if isinstance(value, list) and len(value) == 2 else value


class Vars:
    """The variables of a group or the slide: `clock.vars.hours = 3`, `list(clock.vars)`,
    `"hours" in clock.vars`, `del clock.vars.hours`."""

    __slots__ = ("_ctx", "_scene", "_owner")

    def __init__(self, ctx, scene, owner):
        object.__setattr__(self, "_ctx", ctx)
        object.__setattr__(self, "_scene", scene)
        object.__setattr__(self, "_owner", owner)

    def _names(self) -> list[str]:
        return [n for n, _, _ in self._ctx.doc.variables(self._scene, self._owner)]

    def _label(self) -> str:
        return f"{self._owner or 'slide'}.vars"

    def __getattr__(self, name):
        if name.startswith("_"):
            raise AttributeError(name)
        if name not in self._names():
            raise AttributeError(f"{self._label()} has no variable {name}; it has {self._names() or 'none'}")
        return Var(self._ctx, self._scene, self._owner, name)

    __getitem__ = __getattr__

    def __setattr__(self, name, value):
        if name.startswith("_"):
            raise AttributeError(name)
        self._set(name, value)

    __setitem__ = __setattr__

    @_labelled(lambda self: self._label())
    def _set(self, name, value) -> None:
        existed = name in self._names()
        doc = self._ctx.doc
        if isinstance(value, Var):
            value = value.value
        if isinstance(value, Expr):
            doc.set_variable_expression(self._scene, name, _scoped(self._ctx, self._scene, self._owner, value), self._owner)
        else:
            ty, text = _variable_json(value)
            doc.set_variable(self._scene, name, json.dumps({"type": ty, "value": json.loads(text)}), self._owner)
        self._ctx.counts["changed variable" if existed else "added variable"] += 1

    def __delattr__(self, name):
        if name not in self._names():
            raise AttributeError(f"{self._label()} has no variable {name}")
        self._ctx.doc.remove_variable(self._scene, name, self._owner)
        self._ctx.counts["removed variable"] += 1

    __delitem__ = __delattr__

    def __iter__(self):
        return iter(self._names())

    def __len__(self):
        return len(self._names())

    def __contains__(self, name):
        return name in self._names()

    def __repr__(self):
        return f"<{self._label()}: {', '.join(self._names()) or 'none'}>"


def _scoped(ctx, scene, owner, value: Expr) -> str:
    """Expression text for a variable: elements written as names from the scene's top level."""
    return value._named() if value._scene_of is not None else value._text


def _constant(value):
    """A constant as the console reads it, from its typed JSON."""
    if not isinstance(value, dict):
        return value
    if "color" in value:
        return ColorValue(value["color"])
    if "point" in value:
        return Point(*value["point"])
    return [_number(v) for v in value["dash"]]


class Constants:
    """The project's constants from project.toml; read-only."""

    __slots__ = ("_ctx",)

    def __init__(self, ctx):
        object.__setattr__(self, "_ctx", ctx)

    def _all(self) -> dict:
        constants = json.loads(self._ctx.doc.project_json())["constants"]
        return {name: _constant(value) for name, value in constants}

    def __getattr__(self, name):
        if name.startswith("_"):
            raise AttributeError(name)
        values = self._all()
        if name not in values:
            raise AttributeError(f"project.constants has no {name}; it has {list(values) or 'none'}")
        return values[name]

    __getitem__ = __getattr__

    def __setattr__(self, name, value):
        raise AttributeError("project.constants is read-only; edit [constants] in project.toml")

    def __iter__(self):
        return iter(self._all())

    def __contains__(self, name):
        return name in self._all()

    def __len__(self):
        return len(self._all())

    def __repr__(self):
        return f"<project.constants: {', '.join(self._all()) or 'none'}>"


# Names this module uses only while its code runs, from modules that also need it: the
# package gives them to it once every module is loaded (see `__init__.py`).
_LATE = {
    "timeline": ('_EASES', '_segment_position',),
}
