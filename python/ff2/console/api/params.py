"""A component's parameters and ports."""

from __future__ import annotations

from .. import components
from ..expr import ColorValue, Expr

from .geometry import Point


def _type_json(type_: str):
    """A parameter type as the file stores it."""
    return {"list": type_[5:]} if type_.startswith("list:") else type_


def _type_text(stored) -> str:
    return f"list:{stored['list']}" if isinstance(stored, dict) else stored


def _param_json(generator: str, name: str, type_: str, value, range_=None) -> dict:
    """A parameter as the file stores it, after the type and range checks of the console."""
    label = f"{generator}.params.{name}"
    value = components._check_value(label, type_, value)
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
    return {"name": name, "type": _type_json(type_), "value": value}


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


class Params:
    """The parameters of a component: `s.params.gap`, `s.params.gap = 24`, `list(s.params)`.

    Each assignment regenerates the children as one undo step. A value of the wrong type or
    outside the declared range is refused and changes nothing."""

    __slots__ = ("_element",)

    def __init__(self, element):
        object.__setattr__(self, "_element", element)

    def _stored(self):
        return self._element._component_data()["params"]

    def __getattr__(self, name):
        for stored in self._stored():
            if stored["name"] == name:
                return _param_value(stored)
        raise AttributeError(f"{self._element._data()['generator']} has no parameter {name!r}")

    def __setattr__(self, name, value):
        self.update(**{name: value})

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
            f"{s['name']}={_param_value(s)!r}" for s in self._stored() if "value" in s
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


_LATE: dict[str, tuple[str, ...]] = {}
