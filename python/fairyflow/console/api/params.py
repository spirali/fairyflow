"""A component's parameters and ports."""

from __future__ import annotations

import json

from .. import checks, components
from ..expr import Bound, ColorValue, Const, Expr, Keys

from .geometry import Point


def _type_json(type_: str):
    """A parameter type as the file stores it."""
    return {"list": type_[5:]} if type_.startswith("list:") else type_


def _type_text(stored) -> str:
    return f"list:{stored['list']}" if isinstance(stored, dict) else stored


def _param_json(generator: str, name: str, type_: str, value, range_=None, choices=()) -> dict:
    """A parameter as the file stores it, after the type and range checks of the console."""
    label = f"{generator}.params.{name}"
    value = components._check_value(label, type_, value)
    if choices and value not in choices:
        raise ValueError(f"parameter {name}: '{value}' is not one of {components.choice_text(choices)}")
    if range_ is not None and type_ == "number" and not range_[0] <= value <= range_[1]:
        raise ValueError(
            f"{label} must be between {range_[0]:g} and {range_[1]:g}, got {value:g}"
        )
    if type_ == "color":
        value = str(value)
    elif type_ == "point":
        value = list(value)
    elif type_.startswith("list:"):
        inner = type_[5:]
        value = [list(v) if inner == "point" else (str(v) if inner == "color" else v) for v in value]
    found = {"name": name, "type": _type_json(type_), "value": value}
    if choices:
        found["choices"] = list(choices)
    return found


def _param_value(stored: dict):
    """A stored parameter as Python sees it."""
    type_ = _type_text(stored["type"])
    value = stored.get("value")
    if "value" not in stored:
        raise AttributeError(f"{stored['name']} is keyed or bound; read it from an expression")

    def one(kind, item):
        if kind == "color":
            return ColorValue(item)
        if kind == "point":
            return Point(*item)
        return item

    if type_.startswith("list:"):
        return [one(type_[5:], item) for item in value]
    return one(type_, value)


class Param:
    """One parameter of a component. It reads as its value at the playhead, and keys and binds
    like a variable: `s.params.gap.key(40)`, `s.params.gap = expr("slider.x / 10")`."""

    __slots__ = ("_element", "_name")

    def __init__(self, element, name):
        self._element, self._name = element, name

    def _label(self) -> str:
        return f"{self._element._data()['generator']}.params.{self._name}"

    def _stored(self) -> dict:
        for stored in self._element._component_data()["params"]:
            if stored["name"] == self._name:
                return stored
        raise AttributeError(f"no parameter {self._name}")

    @property
    def choices(self) -> tuple:
        """The values a choice parameter accepts, in declaration order; empty for a plain one."""
        return tuple(self._stored().get("choices", ()))

    @property
    def value(self):
        """The parameter's value at the playhead."""
        stored = self._stored()
        if "value" in stored:
            return _param_value(stored)
        element = self._element
        raw = json.loads(element._ctx.doc.param_value(element._scene, element._id, self._name))
        return _param_value({**stored, "value": raw})

    def key(self, value, at=None, segment=None, ease=None) -> None:
        """Keys the parameter at the playhead (or `at` seconds into `segment`), as variables key.
        The component is generated again over time when the command finishes."""
        from .timeline import _EASES, _segment_position

        member = f"{self._label()}.key()"
        stored = self._stored()
        type_ = _type_text(stored["type"])
        if type_.startswith("list:"):
            raise TypeError("list parameters are set as a whole, not keyed or bound")
        if at is not None:
            checks.non_negative(member, "at", at)
        if ease is not None:
            checks.choice(member, "ease", ease, _EASES)
        checked = _param_json(
            self._element._data()["generator"], self._name, type_, value, None, stored.get("choices", ())
        )["value"]
        element = self._element
        index = None
        if segment is not None:
            index = _segment_position(element._ctx, element._scene, segment, member, "segment")
        element._ctx.doc.key_param(
            element._scene, element._id, self._name, json.dumps(checked), ease or "linear",
            index, None if at is None else at * 1000,
        )
        element._ctx.touch(element._scene, element._id, "keyed")

    def _key_edit(self, member, action, at, segment, ease=None) -> None:
        from .timeline import _segment_position

        checks.non_negative(member, "at", at)
        element = self._element
        index = _segment_position(element._ctx, element._scene, segment, member, "segment")
        element._ctx.doc.edit_param_key(
            element._scene, element._id, self._name, action, index, at * 1000, ease
        )
        element._ctx.touch(element._scene, element._id, "changed")

    def remove_key(self, at, segment=1) -> None:
        """Removes the key at `at` seconds into `segment` (from 1, or a cue name)."""
        self._key_edit(f"{self._label()}.remove_key()", "remove", at, segment)

    def ease_key(self, ease, at, segment=1) -> None:
        """Sets how the value approaches the key at `at` seconds into `segment`."""
        from .timeline import _EASES

        member = f"{self._label()}.ease_key()"
        checks.choice(member, "ease", ease, _EASES)
        self._key_edit(member, "ease", at, segment, ease)

    @property
    def carry(self):
        """The expression that carries the parameter from an earlier segment's outputs, or None.
        Where it has something to read it wins; elsewhere the parameter's own value and keys
        stand: `q.params.theta.carry = expr("self.outputs.previous.theta")`."""
        carry = self._stored().get("carry")
        if carry is None:
            return None
        element = self._element
        return Expr(carry["="], 9, (element._ctx, element._scene))

    @carry.setter
    def carry(self, value) -> None:
        element = self._element
        stored = self._stored()
        if _type_text(stored["type"]).startswith("list:"):
            raise TypeError("list parameters are set as a whole, not keyed or bound")
        if value is None:
            text = None
        elif isinstance(value, Expr):
            text = value._named() if value._scene_of is not None else value._text
        else:
            raise TypeError("a carry is an expression: expr(\"self.outputs.previous.x\"), or None")
        element._ctx.doc.set_param_carry(element._scene, element._id, self._name, text)
        element._ctx.touch(element._scene, element._id, "changed")

    def definition(self):
        """How the parameter gets its value: `Const`, `Keys` or `Bound`."""
        element = self._element
        kind, detail = element._ctx.doc.param_definition(element._scene, element._id, self._name)
        if kind == "expr":
            return Bound(detail)
        if kind == "keys":
            return Keys(int(detail))
        return Const(self.value)

    # reads like its value
    def __eq__(self, other):
        return self.value == (other.value if isinstance(other, Param) else other)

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

    def __len__(self):
        return len(self.value)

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


class Params:
    """The parameters of a component: `s.params.gap`, `s.params.gap = 24`, `list(s.params)`.

    Each assignment regenerates the children as one undo step. Like a position, a parameter
    that has keys, or any scalar one while recording, is keyed at the playhead instead. A value
    of the wrong type or outside the declared range is refused and changes nothing."""

    __slots__ = ("_element",)

    def __init__(self, element):
        object.__setattr__(self, "_element", element)

    def _stored(self):
        return self._element._component_data()["params"]

    def __getattr__(self, name):
        if name.startswith("_"):
            raise AttributeError(name)
        for stored in self._stored():
            if stored["name"] == name:
                return Param(self._element, name)
        raise AttributeError(f"{self._element._data()['generator']} has no parameter {name!r}")

    def __setattr__(self, name, value):
        if isinstance(value, Param):
            value = value.value
        if isinstance(value, Expr):
            self._bind(name, value)
            return
        self.update(**{name: value})

    def _bind(self, name, value: Expr) -> None:
        element = self._element
        data = element._component_data()
        stored = next((s for s in data["params"] if s["name"] == name), None)
        if stored is None:
            raise AttributeError(f"{data['generator']} has no parameter {name!r}")
        if _type_text(stored["type"]).startswith("list:"):
            raise TypeError("list parameters are set as a whole, not keyed or bound")
        text = value._named() if value._scene_of is not None else value._text
        element._ctx.doc.bind_param(element._scene, element._id, name, text)
        element._ctx.touch(element._scene, element._id, "bound")

    def __iter__(self):
        return iter([stored["name"] for stored in self._stored()])

    def __len__(self):
        return len(self._stored())

    def __dir__(self):
        return list(self)

    def update(self, force=False, **values):
        """Sets several parameters in one step. With `force=True` it goes ahead even when it
        removes children that arrows or expressions refer to."""
        self._element._set_params(values, force)

    def __repr__(self) -> str:
        return "<params " + ", ".join(
            f"{s['name']}={Param(self._element, s['name']).value!r}" for s in self._stored()
        ) + ">"


class PortPoint(Point):
    """Where a port is on the slide. Use `.ref` for an expression that follows it."""

    __slots__ = ("_ref",)

    def __init__(self, x, y, ref):
        super().__init__(x, y)
        self._ref = ref

    @property
    def ref(self) -> Expr:
        """The port as a reference for expressions: `arrow.end = s.ports.output.ref`."""
        return self._ref


class Ports:
    """The ports of a component, by name: `s.ports.input`, `s.ports["input"]`, `list(s.ports)`.
    Each is a point on the slide that also has a `.ref` for expressions."""

    __slots__ = ("_element",)

    def __init__(self, element):
        object.__setattr__(self, "_element", element)

    def _names(self) -> list[str]:
        return [p["name"] for p in self._element._component_data().get("ports", [])]

    def __getitem__(self, name):
        if name not in self._names():
            raise KeyError(f"{self._element._data()['name']} has no port {name!r}")
        element = self._element
        x, y = element._ctx.doc.port_point(element._scene, element._id, name)
        ref = Expr(f"⟨{element._id}⟩.ports.{name}", 9, (element._ctx, element._scene))
        return PortPoint(x, y, ref)

    def __getattr__(self, name):
        try:
            return self[name]
        except KeyError as error:
            raise AttributeError(str(error.args[0])) from None

    def __setattr__(self, name, value):
        raise AttributeError("ports are made by the generator; they cannot be assigned")

    def __iter__(self):
        return iter(self._names())

    def __len__(self):
        return len(self._names())

    def __dir__(self):
        return self._names()


class Outputs:
    """The values a component's generator reported, at the playhead: `s.outputs.theta`,
    `list(s.outputs)`. They are read-only; the generator sets them."""

    __slots__ = ("_element",)

    def __init__(self, element):
        object.__setattr__(self, "_element", element)

    def _values(self) -> dict:
        element = self._element
        raw = json.loads(element._ctx.doc.outputs_at(element._scene, element._id))
        return {name: self._convert(value) for name, value in raw.items()}

    @staticmethod
    def _convert(value):
        if isinstance(value, dict) and "color" in value:
            return ColorValue(value["color"])
        return float(value) if isinstance(value, (int, float)) and not isinstance(value, bool) else value

    def __getitem__(self, name):
        values = self._values()
        if name not in values:
            label = self._element._data().get("name") or self._element._id
            have = ", ".join(values) or "none"
            raise KeyError(f"{label} has no output {name!r}; it has {have}")
        return values[name]

    def __getattr__(self, name):
        if name.startswith("_"):
            raise AttributeError(name)
        try:
            return self[name]
        except KeyError as error:
            raise AttributeError(str(error.args[0])) from None

    def __setattr__(self, name, value):
        raise AttributeError("outputs are read-only; the generator reports them")

    def __iter__(self):
        return iter(self._values())

    def __len__(self):
        return len(self._values())

    def __dir__(self):
        return list(self._values())

    def __repr__(self):
        return "Outputs(" + ", ".join(f"{k}={v!r}" for k, v in self._values().items()) + ")"


_LATE: dict[str, tuple[str, ...]] = {}
