"""Programmable components (feature 023): generators that build a component's children.

`@ff.component` registers a generator here. The editor runs it, through the native
`PyGenerators`, against a scratch document, and stores what it made as the component's children.
Nothing here runs when a project is opened, played or exported: stored output is enough.
"""

from __future__ import annotations

import inspect
import json
import threading
import typing

from . import checks, errors, functions
from .checks import NAME

ORIGINS = ("prologue", "console")
READ_ONLY_MESSAGE = (
    "a generator cannot read the project or other elements; it works from its parameters and "
    "the box it is given"
)
NESTED_MESSAGE = "a component cannot be created inside a generator: components do not nest"
LIST_TYPES = {"number", "bool", "string", "color", "point"}

# One lock for everything that touches the console's names: a generation may start from the
# session thread while the console thread is idle, and the two must not interleave.
RUN_LOCK = threading.RLock()


class Range:
    """`Annotated[float, ff.range(0, 80)]`: the values a number parameter accepts."""

    __slots__ = {"high": "The highest value accepted.", "low": "The lowest value accepted."}

    def __init__(self, low, high):
        self.low = float(low)
        self.high = float(high)
        if self.low > self.high:
            raise ValueError(f"ff.range({low}, {high}): the low end is above the high end")

    def __repr__(self) -> str:
        return f"ff.range({self.low:g}, {self.high:g})"


def _scalar_type(hint, owner: str, name: str) -> str:
    from . import api
    from .expr import ColorValue

    if hint is bool:
        return "bool"
    if hint in (int, float):
        return "number"
    if hint is str:
        return "string"
    if hint is ColorValue:
        return "color"
    if hint is api.Point:
        return "point"
    raise TypeError(
        f"{owner}(): parameter {name!r} has the type {getattr(hint, '__name__', hint)!r}, which a "
        "component cannot take; use float, int, bool, str, ff.Color, ff.Point or list[...] of one"
    )


class Param:
    """One declared parameter: name, type, default and range."""

    __slots__ = ("choices", "default", "name", "range", "type")

    def __init__(self, name, type_, default, range_, choices=()):
        self.name = name
        self.type = type_
        self.default = default
        self.range = range_
        self.choices = tuple(choices)

    def as_tuple(self):
        low, high = self.range if self.range else (None, None)
        return (self.name, self.type, self.default, low, high, self.choices)


def signature_of(fn, name: str) -> list[Param]:
    """The parameters of generator `fn` after its context `c`, from type hints and defaults."""
    try:
        hints = typing.get_type_hints(fn, include_extras=True)
    except Exception as error:
        raise TypeError(f"{name}(): its type hints cannot be read: {error}") from error
    parameters = list(inspect.signature(fn).parameters.values())
    if not parameters:
        raise TypeError(f"{name}() must take the context `c` as its first parameter")
    found = []
    for parameter in parameters[1:]:
        if parameter.kind in (parameter.VAR_POSITIONAL, parameter.VAR_KEYWORD):
            raise TypeError(f"{name}(): *args and **kwargs cannot be component parameters")
        if parameter.name not in hints:
            raise TypeError(f"{name}(): parameter {parameter.name!r} needs a type hint")
        if parameter.default is inspect.Parameter.empty:
            raise TypeError(f"{name}(): parameter {parameter.name!r} needs a default value")
        hint = hints[parameter.name]
        range_ = None
        if typing.get_origin(hint) is typing.Annotated:
            base, *extras = typing.get_args(hint)
            for extra in extras:
                if isinstance(extra, Range):
                    range_ = (extra.low, extra.high)
            hint = base
        choices = ()
        if typing.get_origin(hint) is typing.Literal:
            choices = _literal_choices(name, parameter.name, hint, parameter.default)
            hint = str
        if typing.get_origin(hint) is list:
            (item,) = typing.get_args(hint) or (None,)
            if item is None:
                raise TypeError(f"{name}(): parameter {parameter.name!r} needs list[<type>]")
            type_ = "list:" + _scalar_type(item, name, parameter.name)
            default = list(parameter.default)
            for value in default:
                _check_value(f"{name}.params.{parameter.name}", type_[5:], value)
        else:
            type_ = _scalar_type(hint, name, parameter.name)
            default = parameter.default
            _check_value(f"{name}.params.{parameter.name}", type_, default)
        if range_ is not None and type_ != "number":
            raise TypeError(f"{name}(): ff.range applies to number parameters only")
        found.append(Param(parameter.name, type_, default, range_, choices))
    return found


def choice_text(choices) -> str:
    return ", ".join(choices)


def _literal_choices(owner: str, name: str, hint, default) -> tuple:
    """The values of a `Literal[...]` parameter, refusing a declaration a dropdown cannot show."""
    values = typing.get_args(hint)
    where = f"{owner}(): parameter {name!r}"
    if not values:
        raise TypeError(f"{where} has an empty Literal")
    if not all(isinstance(v, str) for v in values):
        raise TypeError(f"{where}: a Literal must hold strings only")
    if len(set(values)) != len(values):
        raise TypeError(f"{where}: a Literal must not repeat a value")
    if default not in values:
        raise TypeError(
            f"{where} defaults to {default!r}, which is not one of {choice_text(values)}"
        )
    return tuple(values)


def _describe(value) -> str:
    return type(value).__name__


def _check_value(label: str, type_: str, value):
    """Refuses a value of the wrong type with the console's wording; returns it normalized."""
    from . import api

    if type_.startswith("list:"):
        if not isinstance(value, (list, tuple)):
            raise TypeError(f"{label} expects a {type_.replace(':', ' of ')}, got {_describe(value)}")
        return [_check_value(label, type_[5:], item) for item in value]
    ok = {
        "number": checks.is_number,
        "bool": lambda v: isinstance(v, bool),
        "string": lambda v: isinstance(v, str) and type(v).__name__ != "ColorValue",
        "color": lambda v: isinstance(v, str),
        "point": lambda v: isinstance(v, (tuple, list, api.Point)) and len(v) == 2,
    }[type_]
    if not ok(value):
        raise TypeError(f"{label} expects a {type_}, got {_describe(value)}")
    if type_ == "point":
        return (float(value[0]), float(value[1]))
    if type_ == "number":
        return float(value)
    return value


class Generator:
    """A registered generator and what the editor needs to know about it."""

    __slots__ = ("fn", "name", "params", "source")

    def __init__(self, name, fn, params, source=None):
        self.name = name
        self.fn = fn
        self.params = params
        # `{"file", "line"}` of its definition, when it is in the project's code.
        self.source = source


class Registry:
    """The registered generators, their origins and generations."""

    def __init__(self):
        self._generators: dict[str, Generator] = {}
        self._origins: dict[str, str] = {}
        self._generations: dict[str, int] = {}
        self._counter = 0
        # While project code loads, what it registers and the generators it removes.
        self._staged: dict[str, Generator] | None = None
        self._staged_removals: set[str] = set()
        # Called with the name after every change. The native side sets it to refresh.
        self.on_change = None
        # The project folder, to say where in its code a generator is defined.
        self.source_root = None

    def begin_stage(self) -> None:
        """Starts collecting what project code registers, leaving the live generators as they
        are until `commit()` (feature 029, R-04)."""
        self._staged = {}
        self._staged_removals = set()

    def commit(self) -> None:
        """Replaces every generator project code registered before with what was staged, in one
        step, then reports each name added, replaced or removed."""
        staged, removals = self._staged or {}, self._staged_removals
        self.abort()
        gone = [n for n, o in self._origins.items() if o == "prologue" or n in removals]
        for name in gone:
            del self._generators[name]
            del self._origins[name]
        for name, generator in staged.items():
            self._generators[name] = generator
            self._origins[name] = "prologue"
        changed = list(dict.fromkeys([*gone, *staged]))
        for name in changed:
            self._counter += 1
            self._generations[name] = self._counter
        # Reported once the tables are complete, so no one sees half of a load.
        for name in changed:
            self._changed(name)

    def abort(self) -> None:
        """Drops what was staged."""
        self._staged = None
        self._staged_removals = set()

    def register(self, name: str, fn, origin: str | None = None) -> str:
        """Registers `fn`, and returns where it came from: `"prologue"` or `"console"`."""
        if not isinstance(name, str) or not NAME.match(name):
            raise ValueError(f"{name!r} is not a valid generator name")
        if not callable(fn):
            raise TypeError(f"register_component(): {fn!r} is not callable")
        generator = Generator(name, fn, signature_of(fn, name), self._source_of(fn))
        if origin is None:
            origin = "console" if self._staged is None else "prologue"
        if self._staged is not None and origin == "prologue":
            self._staged[name] = generator
            return origin
        self._counter += 1
        self._generators[name] = generator
        self._origins[name] = origin
        self._generations[name] = self._counter
        self._changed(name)
        return origin

    def unregister(self, name: str) -> None:
        if self._staged is not None:
            if self._staged.pop(name, None) is not None:
                return
            if name in self._generators:
                self._staged_removals.add(name)
                return
        if name not in self._generators:
            raise KeyError(f"no component generator named {name!r}")
        del self._generators[name]
        del self._origins[name]
        self._counter += 1
        self._generations[name] = self._counter
        self._changed(name)

    def has(self, name: str) -> bool:
        return name in self._generators

    def get(self, name: str) -> Generator | None:
        return self._generators.get(name)

    def names(self) -> list[str]:
        return list(self._generators)

    def origins(self) -> dict[str, str]:
        return dict(self._origins)

    def origin(self, name: str) -> str | None:
        return self._origins.get(name)

    def generation(self, name: str) -> int:
        """Bumped on every registration and removal of `name`."""
        return self._generations.get(name, 0)

    def _source_of(self, fn) -> dict | None:
        """Where `fn` is defined in the project's code: its file and the line of its `def`."""
        try:
            fn = inspect.unwrap(fn)
            file = inspect.getsourcefile(fn)
            lines, start = inspect.getsourcelines(fn)
        except (OSError, TypeError, ValueError):
            return None
        relative = errors.project_path(self.source_root, file) if file else None
        if relative is None:
            return None
        line = next(
            (
                start + at
                for at, text in enumerate(lines)
                if text.lstrip().startswith(("def ", "async def "))
            ),
            start,
        )
        return {"file": relative, "line": line}

    def signature_json(self, name: str):
        """What the editor copies about generator `name`, as JSON, or None:
        `{"params": [{"name", "type", "default", "range"}], "source": {"file", "line"}}`, without
        `source` for a generator that is not defined in the project's code."""
        generator = self._generators.get(name)
        if generator is None:
            return None
        found = {
            "params": [
                {
                    "name": p.name,
                    "type": p.type,
                    "default": p.default,
                    "range": list(p.range) if p.range else None,
                    "choices": list(p.choices) if p.choices else None,
                }
                for p in generator.params
            ]
        }
        if generator.source is not None:
            found["source"] = generator.source
        return json.dumps(found)

    def signature(self, name: str):
        """`[(name, type, default, low, high)]` of `name`, or None when it is not registered."""
        generator = self._generators.get(name)
        if generator is None:
            return None
        return [p.as_tuple() for p in generator.params]

    def _changed(self, name: str) -> None:
        if self.on_change is not None:
            self.on_change(name)


REGISTRY = Registry()


# ---- the generation context -------------------------------------------------------------


class _State(threading.local):
    generating = False


state = _State()


def generating() -> bool:
    """Whether this thread is running a generator."""
    return state.generating


class Refused:
    """What `project`, `slide` and the like are while a generator runs."""

    def __init__(self, name, message=READ_ONLY_MESSAGE):
        object.__setattr__(self, "_name", name)
        object.__setattr__(self, "_message", message)

    def __getattr__(self, attribute):
        raise RuntimeError(self._message)

    def __setattr__(self, attribute, value):
        raise RuntimeError(self._message)

    def __call__(self, *arguments, **keywords):
        raise RuntimeError(self._message)

    def __repr__(self) -> str:
        return f"<{self._name}: unavailable inside a generator>"


class GenContext:
    """`c`, the first argument of a generator: the box, and where it hands over its output."""

    def __init__(self, ctx, scene: str, w: float, h: float):
        self._ctx = ctx
        self._scene = scene
        self._w = w
        self._h = h
        self._added: list[str] = []
        self._ports: list[dict] = []
        self._outputs: list[dict] = []
        self._open = True

    def _live(self):
        if not self._open:
            raise RuntimeError("the generator context `c` can be used only while the generator runs")

    @property
    def w(self) -> float:
        """The width of the component's box, which the generator fills."""
        self._live()
        return self._w

    @property
    def h(self) -> float:
        """The height of the component's box, which the generator fills."""
        self._live()
        return self._h

    def add(self, element, at=None, center=None):
        """Makes `element` part of the output, and returns it. `at=(x, y)` puts its top left
        there, `center=(x, y)` its center, both in the component's box."""
        from . import api

        self._live()
        if not isinstance(element, api.Element) or element._scene != self._scene:
            raise TypeError("c.add() takes an element made in this generator")
        if element._id in self._added:
            raise ValueError("c.add(): this element was already added")
        if at is not None and center is not None:
            raise TypeError("c.add() takes `at` or `center`, not both")
        if at is not None:
            x, y = at
            element.place(x, y)
        elif center is not None:
            cx, cy = center
            element.place(cx - element.w / 2, cy - element.h / 2)
        self._added.append(element._id)
        return element

    def port(self, name, at=None, child=None, anchor="center"):
        """Declares a port: a named point of the component that arrows and expressions can use.
        Give `at=(x, y)` in the box, or a `child` added with `c.add()` and one of its anchors."""
        self._live()
        if not isinstance(name, str) or not NAME.match(name):
            raise ValueError(f"c.port(): {name!r} is not a valid port name")
        if (at is None) == (child is None):
            raise TypeError("c.port() takes either `at=(x, y)` or `child=<element>`")
        if any(p["name"] == name for p in self._ports):
            raise ValueError(f"c.port(): there is already a port named {name!r}")
        if at is not None:
            x, y = at
            self._ports.append({"name": name, "at": [float(x), float(y)]})
        else:
            if isinstance(child, str):
                # A child added with `c.add()`, by name: `c.port("out", child="cell0")`.
                from . import api

                found = [
                    i for i in self._added
                    if api.Element(self._ctx, self._scene, i)._data().get("name") == child
                ]
                if not found:
                    raise ValueError(f"c.port(): no element named {child!r} was added with c.add()")
                child_id = found[0]
            else:
                child_id = child._id
            self._ports.append({"name": name, "child": child_id, "anchor": anchor})

    def output(self, name, value):
        """Reports a named value with the output: `c.output("theta", 90.0)`. A number, bool,
        string or color, read back as `q.outputs.theta` and in expressions."""
        import math

        from .expr import ColorValue

        self._live()
        if not isinstance(name, str) or not NAME.match(name) or name in ("previous", "at_end"):
            raise ValueError(f"c.output(): {name!r} is not a valid output name")
        if any(o["name"] == name for o in self._outputs):
            raise ValueError(f"c.output(): there is already an output named {name!r}")
        if isinstance(value, ColorValue):
            stored = {"color": str(value)}
        elif isinstance(value, bool):
            stored = {"bool": value}
        elif isinstance(value, str):
            stored = {"string": value}
        elif checks.is_number(value) and math.isfinite(value):
            stored = {"number": float(value)}
        else:
            raise TypeError(f"c.output(): {name!r} must be a number, bool, string or color")
        self._outputs.append({"name": name, **stored})

    _MEASURE_PROPS = ("size", "font", "weight", "italic")

    def measure(self, text, style=None, **props):
        """The `(w, h)` of `text` set with the project's fonts: `c.measure("Hello", size=40)`.
        `style` names a style, and `size`, `font`, `weight` and `italic` are set as on a text."""
        self._live()
        from . import api

        unknown = [name for name in props if name not in self._MEASURE_PROPS]
        if unknown:
            raise TypeError(
                f"c.measure() has no argument {unknown[0]!r}; it takes style, "
                + ", ".join(self._MEASURE_PROPS)
            )
        scene = api.SceneRef(self._ctx, self._scene)
        probe = scene.Text(text, style=style)
        for name, value in props.items():
            setattr(probe, name, value)
        return (probe.w, probe.h)

    def _close(self):
        self._open = False
