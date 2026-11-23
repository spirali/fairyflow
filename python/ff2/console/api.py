"""The console's command language: thin objects over the document copy.

Objects hold only IDs and look everything up in the current command's copy, so
references stay valid across commands and fail clearly once their target is gone.
"""

from __future__ import annotations

import functools
import json
import re
from collections import Counter

from . import checks, components, functions
from . import expr as expressions
from .expr import Bound, ColorValue, Const, Expr, Keys, expr, ff2, fill, rel

ANCHORS = (
    "center",
    "left",
    "right",
    "top",
    "bottom",
    "top_left",
    "top_right",
    "bottom_left",
    "bottom_right",
)
SLIDE = "$slide"
_TRANSFORM_DEFAULTS = {"scale_x": 1, "scale_y": 1, "rotation": 0, "opacity": 1}


def _number(value: float) -> float | int:
    """Hides the rounding noise of rotations, and writes whole numbers plainly."""
    rounded = round(float(value), 4)
    return int(rounded) if rounded.is_integer() else rounded


_INSIDE = re.compile(r"the inside of component `([^`]*)` changes only through its parameters")


def _inside_error(error: BaseException) -> RuntimeError | None:
    """The console's error for an edit the document refused because it aimed inside a
    component (FR-013), or None for any other error."""
    found = _INSIDE.search(str(error))
    if found is None:
        return None
    return RuntimeError(f"the inside of component {found[1]} changes only through its parameters")


def _labelled(label):
    """Prefixes errors from deeper layers, such as the document's, with the member's label, so
    every error names what failed (FR-023). `label` is a string, or a function of the object.
    """

    def wrap(function):
        @functools.wraps(function)
        def inner(self, *args, **kwargs):
            try:
                return function(self, *args, **kwargs)
            except (TypeError, ValueError, LookupError, AttributeError) as error:
                inside = _inside_error(error)
                if inside is not None:
                    raise inside from None
                text = label(self) if callable(label) else label
                message = str(error.args[0]) if error.args else str(error)
                if message.startswith(text):
                    raise
                raise type(error)(f"{text}: {message}") from None

        return inner

    return wrap


def _content_sized(function):
    """For constructors of elements whose size comes from their content: refuses a `w` or `h`
    with the reason instead of Python's "unexpected keyword argument" (FR-023).
    """

    @functools.wraps(function)
    def inner(self, *args, **kwargs):
        for argument in ("w", "h"):
            if argument in kwargs:
                raise TypeError(
                    "rel() lengths are for rectangles, ellipses, images and groups"
                    if kwargs[argument] == "fill" or isinstance(kwargs[argument], rel)
                    else f"{argument}: the size comes from the content, so it cannot be set"
                )
        return function(self, *args, **kwargs)

    return inner


def _element_label(name: str, call: bool):
    return lambda self: f"{self._id}.{name}{'()' if call else ''}"


def _fraction(fx, fy) -> dict:
    """A fraction anchor as stored: `(0, 0)` is the top left and `(1, 1)` the bottom right."""
    return {"fraction": [fx, fy]}


def _anchor_point(box, anchor) -> tuple[float, float]:
    x, y, w, h = box
    if isinstance(anchor, dict):
        fx, fy = anchor["fraction"]
        return (x + w * fx, y + h * fy)
    horizontal = {"left": x, "right": x + w}
    vertical = {"top": y, "bottom": y + h}
    parts = anchor.split("_")
    px, py = x + w / 2, y + h / 2
    for part in parts:
        px = horizontal.get(part, px)
        py = vertical.get(part, py)
    return (px, py)


HEAD_STYLES = ("none", "triangle", "chevron", "dot")
_DEFAULT_HEAD_SIZE = 20
_DEFAULT_GAP = 8
_NO_HEAD = {"style": "none", "size": _DEFAULT_HEAD_SIZE}


def _is_point(value) -> bool:
    if isinstance(value, Point):
        return True
    return (
        isinstance(value, (tuple, list))
        and len(value) == 2
        and all(isinstance(v, (int, float)) and not isinstance(v, bool) for v in value)
    )


def _head_json(value, current: dict | None = None) -> dict:
    """A head from a style name or `(style, size)`, keeping the current size for a name alone."""
    size = (current or {}).get("size", _DEFAULT_HEAD_SIZE)
    if isinstance(value, (tuple, list)) and len(value) == 2:
        style, size = value
    else:
        style = value
    return {"style": style, "size": size}


def _curved_body(curve) -> dict:
    """An arrow body in its chord frame (0, 0) to (1000, 0), bent left by `curve` of its length."""
    if not curve:
        return {"closed": False, "nodes": [{"x": 0, "y": 0}, {"x": 1000, "y": 0}]}
    # Both handles pull to one side; a cubic's middle reaches 3/4 of their offset.
    lift = -curve * 1000 / 0.75
    return {
        "closed": False,
        "nodes": [
            {"x": 0, "y": 0, "out": [1000 / 3, lift]},
            {"x": 1000, "y": 0, "in": [-1000 / 3, lift]},
        ],
    }


class Context:
    """State shared by the console's objects for the running command."""

    @property
    def doc(self):
        """The document of the running command. Refused inside an expression function: it
        cannot read or change the document (feature 021, FR-009)."""
        functions.guard()
        return self._doc

    @doc.setter
    def doc(self, value) -> None:
        self._doc = value

    def __init__(self):
        self._doc = None
        self.counts: Counter = Counter()
        self.touched: list[tuple[str, str]] = []
        self.created: set[tuple[str, str]] = set()
        self.request: str | None = None
        self.open_scene: str | None = None
        self.selection: list[tuple[str, str]] | None = None

    def begin(self, doc) -> None:
        self.doc = doc
        # Color arguments are checked against the project colors, so errors name the argument.
        checks.project_colors = set(json.loads(doc.defaults_json()).get("colors", {}))
        self.counts = Counter()
        self.touched = []
        self.created = set()
        self.request = None
        self.open_scene = None
        self.selection = None

    def finished_selection(self) -> list[str] | None:
        """The IDs a successful command selects, or `None` if it did not select."""
        if self.selection is None:
            return None
        scene = self.open_scene or self.doc.current_scene()
        if any(owner != scene for owner, _ in self.selection):
            raise ValueError("only elements of the open scene can be selected; open that scene first")
        return list(dict.fromkeys(element for _, element in self.selection))

    def touch(self, scene: str, element: str, action: str) -> None:
        self.touched.append((scene, element))
        self.counts[action] += 1

    def summary(self) -> str | None:
        parts = []
        for action, count in self.counts.items():
            noun = next(
                (n for n in ("scene", "cue", "setting") if action.endswith(f" {n}")), "element"
            )
            verb = action.removesuffix(f" {noun}")
            parts.append(f"{verb} {count} {noun}{'' if count == 1 else 's'}")
        return ", ".join(parts) or None


class Point:
    """A point `(x, y)` in slide pixels. It unpacks (`x, y = p`), equals a tuple of the same numbers,
    and adds, subtracts and scales like a vector: `box.top_right + (8, -8)`, `2 * p`.
    """

    __slots__ = ("x", "y")

    def __init__(self, x, y):
        self.x = _number(x)
        self.y = _number(y)

    def __iter__(self):
        return iter((self.x, self.y))

    def __len__(self) -> int:
        return 2

    def __getitem__(self, index):
        return (self.x, self.y)[index]

    def __eq__(self, other) -> bool:
        try:
            ox, oy = other
        except (TypeError, ValueError):
            return NotImplemented
        return (self.x, self.y) == (ox, oy)

    def __hash__(self) -> int:
        return hash((self.x, self.y))

    def __add__(self, other) -> "Point":
        ox, oy = checks.pair("Point +", "other", other, "a point (x, y)")
        return Point(self.x + ox, self.y + oy)

    __radd__ = __add__

    def __sub__(self, other) -> "Point":
        ox, oy = checks.pair("Point -", "other", other, "a point (x, y)")
        return Point(self.x - ox, self.y - oy)

    def __rsub__(self, other) -> "Point":
        ox, oy = checks.pair("Point -", "other", other, "a point (x, y)")
        return Point(ox - self.x, oy - self.y)

    def __mul__(self, factor) -> "Point":
        factor = checks.number("Point *", "factor", factor)
        return Point(self.x * factor, self.y * factor)

    __rmul__ = __mul__

    def __truediv__(self, divisor) -> "Point":
        divisor = checks.number("Point /", "divisor", divisor)
        return Point(self.x / divisor, self.y / divisor)

    def __neg__(self) -> "Point":
        return Point(-self.x, -self.y)

    def __repr__(self) -> str:
        return f"Point({self.x}, {self.y})"


_BOX_EDGES = {
    "left": lambda b: b[0],
    "right": lambda b: b[0] + b[2],
    "top": lambda b: b[1],
    "bottom": lambda b: b[1] + b[3],
    "center_x": lambda b: b[0] + b[2] / 2,
    "center_y": lambda b: b[1] + b[3] / 2,
}
_BOX_POINTS = {
    "top_left": (0, 0),
    "top_center": (0.5, 0),
    "top_right": (1, 0),
    "left_center": (0, 0.5),
    "center": (0.5, 0.5),
    "right_center": (1, 0.5),
    "bottom_left": (0, 1),
    "bottom_center": (0.5, 1),
    "bottom_right": (1, 1),
}


class _Boxed:
    """Something with a box on the slide: its edges are numbers and its corners, sides and center
    are points, all in slide pixels."""

    __slots__ = ()

    def point(self, fx, fy) -> Point:
        """The point at fractions of the box: `point(0, 0)` is the top left, `point(0.5, 0.5)` the
        center and `point(1, 1)` the bottom right."""
        fx = checks.number("point()", "fx", fx)
        fy = checks.number("point()", "fy", fy)
        x, y, w, h = self._box()
        return Point(x + w * fx, y + h * fy)


def _edge_property(name: str):
    pick = _BOX_EDGES[name]
    return property(
        lambda self: _number(pick(self._box())),
        doc=f"The {name.replace('_', ' ')} of the box on the slide, as a number.",
    )


def _corner_property(name: str):
    fx, fy = _BOX_POINTS[name]
    return property(
        lambda self: self.point(fx, fy),
        doc=f"The {name.replace('_', ' ')} of the box on the slide, as a `Point`.",
    )


for _name in _BOX_EDGES:
    setattr(_Boxed, _name, _edge_property(_name))
for _name in _BOX_POINTS:
    setattr(_Boxed, _name, _corner_property(_name))


class Part(_Boxed):
    """A tag or some lines of a text or code element."""

    __slots__ = ("_element", "_tag", "_lines")

    def __init__(self, element: "Element", tag=None, lines=None):
        self._element = element
        self._tag = tag
        self._lines = lines
        if self._raw_box() is None:
            what = f"tag {tag}" if tag else f"lines {lines[0]} to {lines[1]}"
            raise LookupError(f"{element.id} has no {what}")

    def _raw_box(self):
        element = self._element
        return element._ctx.doc.part_bounds(element._scene, element._id, self._tag, self._lines)

    def _box(self):
        box = self._raw_box()
        if box is None:
            raise LookupError(f"{self._element.id} no longer has this part")
        return box

    def _label(self) -> str:
        if self._tag is not None:
            return f'{self._element.id}.tag("{self._tag}")'
        return f"{self._element.id}.lines({self._lines[0]}, {self._lines[1]})"

    @property
    def baseline(self):
        """The y position of the tag's baseline on the slide. Only tags have one."""
        if self._tag is None:
            raise AttributeError("only a tag has a baseline")
        element = self._element
        found = element._ctx.doc.tag_baseline(element._scene, element._id, self._tag)
        if found is None:
            raise LookupError(f"{element.id} no longer has the tag {self._tag}")
        return _number(found[1])

    @property
    def x(self):
        """The left edge of the tag or lines on the slide."""
        return _number(self._box()[0])

    @property
    def y(self):
        """The top edge of the tag or lines on the slide."""
        return _number(self._box()[1])

    @property
    def w(self):
        """The width of the tag or lines."""
        return _number(self._box()[2])

    @property
    def h(self):
        """The height of the tag or lines."""
        return _number(self._box()[3])

    def __repr__(self) -> str:
        if self._tag is not None:
            return f"<tag {self._tag} of {self._element.id}>"
        return f"<lines {self._lines[0]}-{self._lines[1]} of {self._element.id}>"


def _field(key: str, kinds: tuple[str, ...], doc: str | None = None, check=None):
    """A stored field available on some kinds of element. `check` validates a new value."""

    def getter(self):
        data = self._data_of(kinds, key)
        value = data.get(key)
        return _number(value) if isinstance(value, (int, float)) and not isinstance(value, bool) else value

    @_labelled(_element_label(key, False))
    def setter(self, value):
        self._data_of(kinds, key)
        if check is not None:
            check(f"{self._id}.{key}", None, value)
        self._write(**{key: value})

    return property(getter, setter, doc=doc)


_STYLE_NEEDS = {
    "font": "a font",
    "size": "a size",
    "weight": "a weight",
    "italic": "italic True or False",
    "color": "a color",
    "theme": "a theme",
}


def _style_field(key: str, kinds: tuple[str, ...], doc: str, check):
    """A text or code style member (feature 015): always set, so `None` is refused. `check`
    validates a new value and returns what is stored."""

    def getter(self):
        value = self._data_of(kinds, key).get(key)
        return _number(value) if isinstance(value, (int, float)) and not isinstance(value, bool) else value

    @_labelled(_element_label(key, False))
    def setter(self, value):
        data = self._data_of(kinds, key)
        member = f"{self._id}.{key}"
        if value is None:
            raise ValueError(f"{member}: a {data['kind']} needs {_STYLE_NEEDS[key]}")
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


def _check_head(member: str, value) -> None:
    if isinstance(value, (tuple, list)):
        if len(value) != 2:
            raise checks.wrong_type(member, None, "a style or (style, size)", value)
        checks.choice(member, "style", value[0], HEAD_STYLES)
        checks.positive(member, "size", value[1])
    else:
        checks.choice(member, None, value, HEAD_STYLES)


_BINDABLE = (
    "x", "y", "pos", "w", "h", "rotation", "opacity", "scale_x", "scale_y", "fill",
    "stroke_color", "stroke_width", "gap", "padding", "pivot", "end", "end_x", "end_y",
    "align_x", "align_y",
)
RUNS = ("row", "column")
GROUPS = ("group", *RUNS)
# What holds children a script can read: groups, and components with their stored output.
CONTAINERS = (*GROUPS, "component")
_HALF = 0.5
_ALIGN_NAMES = {"start": 0, "center": 0.5, "end": 1}


def _shown_kind(data: dict) -> str:
    """What the author calls an element: a group with a direction is a row or a column."""
    if data["kind"] == "group" and data.get("direction"):
        return data["direction"]
    return data["kind"]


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


class Node:
    """A node for `Path()`: a point with optional handles, given as `(dx, dy)` offsets from it.

    `smooth=True` keeps the two handles in line, and with only one handle given it mirrors it to the
    other side. Without handles the node is a sharp corner.
    """

    __slots__ = ("x", "y", "in_", "out", "smooth")

    def __init__(self, x, y, in_=None, out=None, smooth=False):
        member = "Node()"
        checks.number(member, "x", x)
        checks.number(member, "y", y)
        if in_ is not None:
            checks.pair(member, "in_", in_)
        if out is not None:
            checks.pair(member, "out", out)
        checks.boolean(member, "smooth", smooth)
        if smooth and (in_ is None) != (out is None):
            given = in_ if in_ is not None else out
            mirrored = (-given[0], -given[1])
            in_, out = (in_, mirrored) if in_ is not None else (mirrored, out)
        self.x, self.y, self.in_, self.out, self.smooth = x, y, in_, out, smooth

    def _json(self, dx=0, dy=0) -> dict:
        data = {"x": self.x + dx, "y": self.y + dy}
        if self.in_ is not None:
            data["in"] = list(self.in_)
        if self.out is not None:
            data["out"] = list(self.out)
        if self.smooth:
            data["smooth"] = True
        return data

    def __repr__(self) -> str:
        parts = [f"{_number(self.x)}, {_number(self.y)}"]
        if self.in_ is not None:
            parts.append(f"in_={tuple(_number(v) for v in self.in_)}")
        if self.out is not None:
            parts.append(f"out={tuple(_number(v) for v in self.out)}")
        if self.smooth:
            parts.append("smooth=True")
        return f"Node({', '.join(parts)})"


def _node_json(member: str, item, index: int, dx=0, dy=0) -> dict:
    if isinstance(item, Node):
        return item._json(dx, dy)
    x, y = checks.point(member, f"nodes[{index}]", item)
    return {"x": x + dx, "y": y + dy}


def _nodes_json(member: str, nodes, dx=0, dy=0, argument="nodes") -> list:
    if not isinstance(nodes, (list, tuple)):
        raise checks.wrong_type(member, argument, "a list of points or Nodes", nodes)
    if len(nodes) < 2:
        raise checks.wrong_value(member, argument, "at least 2 nodes", nodes)
    return [_node_json(member, item, i, dx, dy) for i, item in enumerate(nodes)]


class NodeRef:
    """One node of a path or arrow, read and changed in slide pixels.

    `x` and `y` are its position on the slide. `in_` and `out` are its handles as `(dx, dy)`
    offsets in slide pixels, or `None`. Each change is one undo step, and with record mode on it
    keyframes the whole shape.
    """

    __slots__ = ("_element", "_index")

    def __init__(self, element: "Element", index: int):
        self._element = element
        self._index = index

    def _shape(self) -> dict:
        element = self._element
        return json.loads(element._ctx.doc.shape_on_slide(element._scene, element._id))

    def _node(self) -> dict:
        nodes = self._shape()["nodes"]
        if self._index >= len(nodes):
            raise LookupError(f"{self._element.id} no longer has node {self._index}")
        return nodes[self._index]

    def _change(self, **fields) -> None:
        element = self._element
        shape = self._shape()
        node = shape["nodes"][self._index]
        for key, value in fields.items():
            if value is None:
                node.pop(key, None)
            else:
                node[key] = value
        element._ctx.doc.set_shape(element._scene, element._id, json.dumps(shape))
        element._ctx.touch(element._scene, element._id, "changed")

    def _member(self, name: str) -> str:
        return f"{self._element.id}.nodes[{self._index}].{name}"

    @property
    def x(self):
        """The node's x position on the slide."""
        return _number(self._node()["x"])

    @x.setter
    def x(self, value):
        self._change(x=checks.number(self._member("x"), None, value))

    @property
    def y(self):
        """The node's y position on the slide."""
        return _number(self._node()["y"])

    @y.setter
    def y(self, value):
        self._change(y=checks.number(self._member("y"), None, value))

    @property
    def in_(self):
        """The incoming handle as a `(dx, dy)` offset in slide pixels, or `None` for none."""
        handle = self._node().get("in")
        return None if handle is None else tuple(_number(v) for v in handle)

    @in_.setter
    def in_(self, value):
        if value is not None:
            value = list(checks.pair(self._member("in_"), None, value))
        self._change(**{"in": value})

    @property
    def out(self):
        """The outgoing handle as a `(dx, dy)` offset in slide pixels, or `None` for none."""
        handle = self._node().get("out")
        return None if handle is None else tuple(_number(v) for v in handle)

    @out.setter
    def out(self, value):
        if value is not None:
            value = list(checks.pair(self._member("out"), None, value))
        self._change(out=value)

    @property
    def smooth(self) -> bool:
        """Whether the node is smooth, keeping its handles in line. Setting `True` lines them up."""
        return bool(self._node().get("smooth", False))

    @smooth.setter
    def smooth(self, value):
        checks.boolean(self._member("smooth"), None, value)
        node = self._node()
        changes = {"smooth": True if value else None}
        if value:
            handle_in, handle_out = node.get("in"), node.get("out")
            if handle_in and handle_out:
                # Keep the outgoing direction and the incoming length.
                length_in = (handle_in[0] ** 2 + handle_in[1] ** 2) ** 0.5
                length_out = (handle_out[0] ** 2 + handle_out[1] ** 2) ** 0.5 or 1
                scale = length_in / length_out
                changes["in"] = [-handle_out[0] * scale, -handle_out[1] * scale]
            elif handle_in or handle_out:
                given = handle_in or handle_out
                changes["in" if handle_out else "out"] = [-given[0], -given[1]]
        self._change(**changes)

    def move(self, dx, dy) -> None:
        """Moves the node and its handles by `dx`, `dy` slide pixels."""
        member = f"{self._element.id}.nodes[{self._index}].move()"
        checks.number(member, "dx", dx)
        checks.number(member, "dy", dy)
        node = self._node()
        self._change(x=node["x"] + dx, y=node["y"] + dy)

    def __repr__(self) -> str:
        return f"<node {self._index} of {self._element.id}: ({self.x}, {self.y})>"


class NodeList:
    """The nodes of a path or arrow: `len(p.nodes)`, `p.nodes[1]`, `p.nodes[-1]`, and iteration."""

    __slots__ = ("_element",)

    def __init__(self, element: "Element"):
        self._element = element

    def _count(self) -> int:
        element = self._element
        return len(json.loads(element._ctx.doc.shape_on_slide(element._scene, element._id))["nodes"])

    def __len__(self) -> int:
        return self._count()

    def __getitem__(self, index) -> NodeRef:
        resolved = checks.index(f"{self._element.id}.nodes[]", "index", index, self._count())
        return NodeRef(self._element, resolved)

    def __iter__(self):
        return (NodeRef(self._element, i) for i in range(self._count()))

    def __repr__(self) -> str:
        return f"<{self._count()} nodes of {self._element.id}>"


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


class Element(_Boxed):
    """An element of a scene: a shape, text, code, image or group (row, column or free group).

    Constructors return one, and every element ID (`rect3`) and name (`title`) of the current
    scene is a global name for one. Members that only some kinds have, such as `markup` on text,
    raise an error on other kinds.
    """
    __slots__ = ("_ctx", "_scene", "_id")

    def __init__(self, ctx: Context, scene: str, element: str):
        self._ctx = ctx
        self._scene = scene
        self._id = element

    def _data(self) -> dict:
        return json.loads(self._ctx.doc.element_json(self._scene, self._id))

    def _data_of(self, kinds: tuple[str, ...], member: str) -> dict:
        data = self._data()
        kind = _shown_kind(data)
        if kind not in kinds and data["kind"] not in kinds:
            raise AttributeError(f"a {kind} has no {member}")
        return data

    def _write(self, action: str = "changed", **changes) -> None:
        self._ctx.doc.set_fields(self._scene, self._id, json.dumps(changes))
        self._ctx.touch(self._scene, self._id, action)

    def _box(self):
        return self._ctx.doc.bounds(self._scene, self._id)

    def _label(self) -> str:
        return self._id

    def _arrow_data(self, member: str) -> dict:
        """An open path's data: lines, arrows and pen paths alike (feature 012)."""
        data = self._data_of(("path",), member)
        if data["shape"].get("closed"):
            raise AttributeError(f"a closed path has no {member}; open it first")
        return data

    def _pinned_data(self, member: str) -> dict:
        """An open path whose end is set, as `Arrow()` makes and attaching an end does."""
        data = self._arrow_data(member)
        if "end" not in data:
            raise AttributeError(
                f"{self._id} has no fixed or attached end, so it has no {member}; set {self._id}.end first"
            )
        return data

    @_labelled(_element_label("arrow_to", True))
    def arrow_to(self, tag) -> "Element":
        """Creates an arrow ending at the left of tag `tag` of this code or text element, starting 200
        pixels to the left of the element and level with the tag, and selects it. The code editor's
        Arrow to token button does the same.
        """
        member = f"{self._id}.arrow_to()"
        self._data_of(("code", "text"), "arrow_to")
        checks.text(member, "tag", tag)
        part = self.tag(tag)
        left, _, _, _ = self._box()
        y = part._box()[1] + part._box()[3] / 2
        arrow = SceneRef(self._ctx, self._scene).Arrow((left - 200, y), part.left)
        arrow.select()
        return arrow

    def _shape_data(self, member: str) -> dict:
        return self._data_of(("path",), member)

    @property
    def nodes(self) -> NodeList:
        """A path's nodes, at the playhead, in slide pixels. Lines and arrows are paths. See
        [Node](node.md).
        """
        self._shape_data("nodes")
        return NodeList(self)

    @_labelled(_element_label("insert_node", True))
    def insert_node(self, segment, t=0.5) -> None:
        """Adds a node on segment `segment` (from 0) at `t` between its ends (0 to 1), keeping the
        curve's shape, in the static shape and every keyframe.
        """
        data = self._shape_data("insert_node")
        member = f"{self._id}.insert_node()"
        shape = data["shape"]
        count = len(shape["nodes"]) - (0 if shape.get("closed") else 1)
        checks.index(member, "segment", segment, count)
        checks.fraction(member, "t", t)
        self._ctx.doc.insert_node(self._scene, self._id, segment, float(t))
        self._ctx.touch(self._scene, self._id, "changed")

    @_labelled(_element_label("delete_node", True))
    def delete_node(self, i) -> None:
        """Removes node `i`, joining its neighbours. A path keeps at least 2 nodes. Removing an end
        node makes its neighbour the new end, and an attached end stays attached.
        """
        data = self._shape_data("delete_node")
        member = f"{self._id}.delete_node()"
        shape = data["shape"]
        index = checks.index(member, "i", i, len(shape["nodes"]))
        if len(shape["nodes"]) <= 2:
            raise checks.wrong_value(member, "i", "a node of a shape with more than 2 nodes", i)
        self._ctx.doc.delete_node(self._scene, self._id, index)
        self._ctx.touch(self._scene, self._id, "changed")

    @property
    def closed(self) -> bool:
        """Whether a path joins its last node to its first. Only a closed path is filled, and only an
        open path draws its heads. A path with a fixed or attached end cannot be closed: set `end` to
        `None` first.
        """
        return bool(self._data_of(("path",), "closed")["shape"].get("closed", False))

    @closed.setter
    @_labelled(_element_label("closed", False))
    def closed(self, value) -> None:
        data = self._data_of(("path",), "closed")
        checks.boolean(f"{self._id}.closed", None, value)
        if value and "end" in data:
            raise ValueError(f"{self._id}.closed: unpin it first: set `end` to `None`")
        self._write(shape={**data["shape"], "closed": value})

    @property
    def start(self):
        """An open path's start, as a point `(x, y)` on the slide. Lines, arrows and pen paths have one.

        Assign a point `(x, y)` to move the start there. On a path with an end, only the start
        moves and the body follows.
        """
        self._arrow_data("start")
        return Point(*self._ctx.doc.arrow_points(self._scene, self._id)[0])

    @start.setter
    @_labelled(_element_label("start", False))
    def start(self, value) -> None:
        data = self._arrow_data("start")
        if isinstance(value, Expr):
            # An open path's start is where its origin is: bind the position.
            self._bind("pos", value)
            return
        if not _is_point(value):
            raise TypeError(f"{self._id}.start: must be a point (x, y), got {value!r}")
        checks.number(f"{self._id}.start", "x", value[0])
        checks.number(f"{self._id}.start", "y", value[1])
        sx, sy = self._ctx.doc.arrow_points(self._scene, self._id)[0]
        if "end" in data:
            # The end stays where it is: only the start moves, and the body follows.
            end = self._ctx.doc.arrow_points(self._scene, self._id)[1]
            self.place(*self._ctx.doc.slide_to_parent(self._scene, self._id, *value))
            nx, ny = self._ctx.doc.arrow_points(self._scene, self._id)[0]
            self._ctx.doc.move_by(self._scene, self._id, value[0] - nx, value[1] - ny)
            self._set_end_point(end)
        else:
            self._ctx.doc.move_by(self._scene, self._id, value[0] - sx, value[1] - sy)
        self._ctx.touch(self._scene, self._id, "moved")

    @property
    def end(self):
        """An open path's end, as a point `(x, y)` on the slide. Lines, arrows and pen paths have one.

        Assign a point `(x, y)` to fix the end there; the path then stretches between its start and
        end, as arrows do. Assign `None` to unpin the end: the path keeps its current shape and
        moves as one piece again.
        """
        self._arrow_data("end")
        return Point(*self._ctx.doc.arrow_points(self._scene, self._id)[1])

    def _pin(self) -> None:
        """Fixes a free path's end where it is now. Nothing moves (research R-02)."""
        self._set_end_point(self._ctx.doc.arrow_points(self._scene, self._id)[1])

    def _set_end_point(self, point) -> None:
        x, y = self._ctx.doc.slide_to_parent(self._scene, self._id, *point)
        self._write("moved", end=[x, y])

    @end.setter
    @_labelled(_element_label("end", False))
    def end(self, value) -> None:
        self._arrow_data("end")
        if value is None:
            self._ctx.doc.unpin(self._scene, self._id)
            self._ctx.touch(self._scene, self._id, "moved")
            return
        if not _is_point(value):
            raise TypeError(f"{self._id}.end: must be a point (x, y) or None, got {value!r}")
        x, y = self._ctx.doc.slide_to_parent(self._scene, self._id, *value)
        self._write("moved", end=[x, y])

    @property
    def start_head(self):
        """A path's head at its start, as `(style, size)`. Styles are `none`, `triangle`, `chevron`
        and `dot`. Assign a style alone to keep the size, or `(style, size)`. Any path may have
        heads; only open paths draw them, and they need a stroke.
        """
        head = self._data_of(("path",), "start_head").get("start_head", _NO_HEAD)
        return (head["style"], _number(head["size"]))

    @start_head.setter
    @_labelled(_element_label("start_head", False))
    def start_head(self, value) -> None:
        self._set_head("start_head", value)

    def _set_head(self, member: str, value) -> None:
        _check_head(f"{self._id}.{member}", value)
        data = self._data_of(("path",), member)
        head = _head_json(value, data.get(member, _NO_HEAD))
        if head["style"] != "none" and data.get("stroke") is None:
            raise ValueError(f"{self._id}.{member}: a path with arrow heads needs a stroke; set its stroke first")
        self._write(**{member: head})

    @property
    def end_head(self):
        """A path's head at its end, as `(style, size)`. `Arrow()` sets a `triangle`; lines and pen
        paths have none until you set one.
        """
        head = self._data_of(("path",), "end_head").get("end_head", _NO_HEAD)
        return (head["style"], _number(head["size"]))

    @end_head.setter
    @_labelled(_element_label("end_head", False))
    def end_head(self, value) -> None:
        self._set_head("end_head", value)

    @property
    def id(self) -> str:
        """The element's automatic ID, such as `rect3`. It never changes."""
        return self._id

    @property
    def kind(self) -> str:
        """What the element is: `rect`, `ellipse`, `path`, `text`, `code`, `image` or `group`. Lines
        and arrows are paths: a line has two nodes and no heads, an arrow has a head. A group with
        a `direction` is a row or a column.
        """
        return self._data()["kind"]

    def edit(self) -> None:
        """Opens this image's file in its program once the command has finished."""
        self._ctx.doc.request_edit(self._scene, self._id)

    @property
    def scene(self) -> "SceneRef":
        """The scene the element belongs to."""
        return SceneRef(self._ctx, self._scene)

    @property
    def parent(self) -> "Element | None":
        """The group, row or column that holds the element, or `None` at the top of the scene."""
        parent, _ = self._ctx.doc.locate(self._scene, self._id)
        return None if parent is None else Element(self._ctx, self._scene, parent)

    @property
    def vars(self) -> Vars:
        """This group's variables: `clock.vars.hours = 3`, keyed with `clock.vars.hours.key(6)`."""
        if self.kind != "group":
            raise AttributeError(f"{self._id}.vars: only groups, rows and columns have variables")
        return Vars(self._ctx, self._scene, self._id)

    @property
    def ref(self) -> Expr:
        """This element as a reference for building expressions: `label.y = title.ref.y + 50` binds
        `label.y` to the expression `title.y + 50`. Read any member of the expression language
        through it (`x`, `w`, `top_right`, `tag("k")`, `at(t)`, `edge_toward(p, 8)`, `vars.hours`, …).
        """
        return Expr(f"⟨{self._id}⟩", 9, (self._ctx, self._scene))

    def _references(self) -> dict:
        """`{property: ID of the element it reads}` for this element's expressions."""
        return dict(self._ctx.doc.references(self._scene, self._id))

    def definition(self, prop: str):
        """How a property gets its value: `Const(value)`, `Keys(n keys)` or `Expr("text")`."""
        member = f"{self._id}.definition()"
        checks.choice(member, "prop", prop, _BINDABLE)
        kind, data = self._ctx.doc.definition(self._scene, self._id, prop)
        if kind == "expr":
            return Bound(data, expressions.called_functions(data))
        if kind == "keys":
            return Keys(int(data))
        return Const(getattr(self, prop))

    @_labelled(_element_label("unbind", True))
    def unbind(self, prop: str) -> None:
        """Replaces the expression of a property by the value it gives now."""
        checks.choice(f"{self._id}.unbind()", "prop", prop, _BINDABLE)
        self._ctx.doc.unbind(self._scene, self._id, prop)
        self._ctx.touch(self._scene, self._id, "changed")

    def _bind(self, key: str, value: Expr) -> None:
        if value._scene_of is not None and value._scene_of[1] != self._scene:
            raise ValueError("an expression can only refer to things in the same scene")
        self._ctx.doc.set_expression(self._scene, self._id, key, value._text)
        self._ctx.touch(self._scene, self._id, "changed")

    def _release(self, key: str) -> None:
        """Before a plain value is stored on a property that an expression drives: drop the
        expression, keeping the other axis of a pair as it was (FR-026)."""
        doc = self._ctx.doc
        pair = {"x": "pos", "y": "pos", "end_x": "end", "end_y": "end"}.get(key)
        if pair and doc.definition(self._scene, self._id, pair)[0] == "expr":
            # The other axis keeps its part of the expression; this one becomes plain below.
            doc.set_expression(self._scene, self._id, key, "0")
            doc.unbind(self._scene, self._id, key)
        if doc.definition(self._scene, self._id, key)[0] == "expr":
            doc.unbind(self._scene, self._id, key)

    @property
    def pos(self) -> "Point":
        """The position of the element's origin as a `Point`. Assign a point or tuple to fix it
        there, or an expression to bind both axes: `badge.pos = box.ref.top_right + (8, -8)`.
        """
        return Point(*self._ctx.doc.position(self._scene, self._id))

    @pos.setter
    @_labelled(_element_label("pos", False))
    def pos(self, value):
        if isinstance(value, Expr):
            self._bind("pos", value)
            return
        x, y = checks.point(f"{self._id}.pos", None, value)
        self._release("x")
        self._release("y")
        if self._ctx.doc.definition(self._scene, self._id, "pos")[0] == "expr":
            self._ctx.doc.unbind(self._scene, self._id, "pos")
        self.place(x, y)

    @property
    def x(self):
        """The element's x position in slide pixels. Setting it fixes the element in place, replacing
        any binding, as `place()` does.
        """
        return _number(self._ctx.doc.position(self._scene, self._id)[0])

    @x.setter
    @_labelled(_element_label("x", False))
    def x(self, value):
        checks.number(f"{self._id}.x", None, value)
        self.place(value, self._ctx.doc.position(self._scene, self._id)[1])

    @property
    def y(self):
        """The element's y position in slide pixels. Setting it fixes the element in place, replacing
        any binding, as `place()` does.
        """
        return _number(self._ctx.doc.position(self._scene, self._id)[1])

    @y.setter
    @_labelled(_element_label("y", False))
    def y(self, value):
        checks.number(f"{self._id}.y", None, value)
        self.place(self._ctx.doc.position(self._scene, self._id)[0], value)

    def _component_data(self) -> dict:
        data = self._data()
        if data["kind"] != "component":
            raise AttributeError(f"a {_shown_kind(data)} has no parameters; only components do")
        return data

    @property
    def params(self) -> Params:
        """The parameters of a component. Read or assign them: `s.params.gap = 24`."""
        self._component_data()
        return Params(self)

    @property
    def ports(self) -> Ports:
        """The ports of a component: `s.ports.input` is a point on the slide, `.ref` an expression."""
        self._component_data()
        return Ports(self)

    @property
    def generator(self) -> str:
        """The name of the generator that builds this component's children."""
        return self._component_data()["generator"]

    def _set_box(self, w, h) -> None:
        self._write(w=_length(f"{self._id}.w", None, w), h=_length(f"{self._id}.h", None, h))

    def _set_params(self, values: dict, force: bool = False) -> None:
        data = self._component_data()
        registered = components.REGISTRY.get(data["generator"])
        specs = {p.name: p for p in registered.params} if registered else {}
        current = {s["name"]: s for s in data["params"]}
        changed = []
        for name, value in values.items():
            if name not in current:
                raise AttributeError(f"{data['generator']} has no parameter {name!r}")
            type_ = _type_text(current[name]["type"])
            range_ = specs[name].range if name in specs else None
            changed.append(_param_json(data["generator"], name, type_, value, range_))
        replaced = {p["name"]: p for p in changed}
        updated = [replaced.get(s["name"], s) for s in data["params"]]
        if updated == data["params"]:
            return
        if force:
            self._ctx.doc.allow_break()
        self._ctx.doc.set_fields(self._scene, self._id, json.dumps({"params": updated}))
        self._ctx.touch(self._scene, self._id, "changed")

    def _set_size(self, key: str, index: int, value) -> None:
        data = self._data()
        if data["kind"] == "component":
            if value is None or isinstance(value, dict):
                raise checks.wrong_type(f"{self._id}.{key}", None, "a positive number", value)
            self._write(**{key: value})
            return
        if data["kind"] == "group":
            # A group's own size: `None` makes it size to its content again.
            keyable = value is not None and not isinstance(value, dict)
            if keyable and self._ctx.doc.is_animated(self._scene, self._id, [key]):
                self._edit(**{key: value})
            else:
                self._write(**{key: value})
            return
        if value is None and data["kind"] == "image":
            # An automatic size follows the other one and the image's proportions.
            self._write(**{key: None})
            return
        if value is None:
            raise checks.wrong_type(f"{self._id}.{key}", None, "a positive number", value)
        if data["kind"] not in ("rect", "ellipse", "image"):
            raise AttributeError(f"a {data['kind']}'s size comes from its content")
        if isinstance(value, dict) or isinstance(data.get(key), dict):
            # Relative lengths are stored as given, as is any length replacing one.
            self._write(**{key: value})
            return
        # The stored size is local, and the element or a group above may scale it. Turning an
        # element does not change its sides, so the scale comes from the transform, not the box.
        scale = self._ctx.doc.size_scale(self._scene, self._id)[index - 2]
        self._write(**{key: value / (scale or 1)})

    @property
    def w(self):
        """The width of the element's box in slide pixels. Rectangles, ellipses and images can be
        resized by setting it, and a group given a fixed width (`None` sizes it to its content
        again; animatable with `key()`). An image's `None` makes it automatic. Other kinds take their size from their content.
        """
        stored = self._data().get("w")
        if isinstance(stored, dict):
            return _stored_length(stored)
        return _number(self._box()[2])

    @w.setter
    @_labelled(_element_label("w", False))
    def w(self, value):
        if value is not None:
            value = _length(f"{self._id}.w", None, value)
        self._set_size("w", 2, value)

    @property
    def h(self):
        """The height of the element's box in slide pixels. Rectangles, ellipses and images can be
        resized by setting it, and a group given a fixed height (`None` sizes it to its content
        again; animatable with `key()`). An image's `None` makes it automatic. Other kinds take their size from their content.
        """
        stored = self._data().get("h")
        if isinstance(stored, dict):
            return _stored_length(stored)
        return _number(self._box()[3])

    @h.setter
    @_labelled(_element_label("h", False))
    def h(self, value):
        if value is not None:
            value = _length(f"{self._id}.h", None, value)
        self._set_size("h", 3, value)

    corner_radius = _field("corner_radius", ("rect",), doc="A rectangle's corner radius in slide pixels.", check=checks.non_negative)
    fill = _paint_field(doc='The fill color of a rectangle, ellipse or path, as a CSS color such as `"red"` or `"#968ae0"`.\n`None` means no fill. Animatable with `key()`.')
    stroke = _stroke_field(("rect", "ellipse", "path"), doc='The outline as `(color, width)`, or `None` for no outline. Rectangles, ellipses and paths (lines and\narrows are paths); a path with heads needs one.\nThe color and width animate separately as `stroke_color` and `stroke_width`.')
    markup = _field("markup", ("text",), doc="A text element's markup: words, `<text color=… size=… font=… weight=… italic=…>` spans and\n`«name:…»` tags. Write `\\<`, `\\«` and `\\»` for the characters themselves.", check=checks.text)
    source = _field("source", ("code",), doc="A code element's source code, with `«name:…»` tags marking parts to point at.", check=checks.text)
    language = _field("language", ("code",), doc="A code element's language for highlighting, such as `python` or `rust`, or `text` for none.", check=checks.text)
    theme = _style_field("theme", ("code",), doc="A code element's highlighting theme, such as `base16-ocean.dark` or `InspiredGitHub`.", check=_font_name)
    font = _style_field("font", ("text", "code"), doc="The font family of a text or code element, such as `\"DejaVu Sans\"`, or a generic family\n(`sans-serif`, `monospace`, …) that `[defaults.fonts]` can map to a font. Spans in a text's\nmarkup override it.", check=_font_name)
    size = _with_component_box(_style_field("size", ("text", "code"), doc="The font size of a text or code element in slide pixels. Spans in a text's markup override it.", check=checks.positive))
    weight = _style_field("weight", ("text", "code"), doc='The font weight of a text or code element, from 1 to 1000: 400 is normal and 700 bold, and\n`"normal"` and `"bold"` may be given by name. Spans in a text\'s markup override it.', check=checks.weight)
    italic = _style_field("italic", ("text", "code"), doc="Whether a text or code element is italic, `True` or `False`. Spans in a text's markup override it.", check=checks.boolean)
    color = _style_field("color", ("text", "code"), doc='The color of a text or code element, as a CSS color such as `"red"` or `"#f5c542"`. Spans in a\ntext\'s markup override it. In code, highlighting colors win: the color applies where the theme\ngives none, such as plain-text code.', check=checks.color)
    path = _field("path", ("image",), doc="An image's file, relative to the project folder or absolute. PNG, SVG and Krita files work.", check=checks.text)

    @property
    def stretch(self):
        """Whether an image fills its `w`×`h` box exactly, distorting it (`True`), or keeps its proportions and is drawn as large as fits, centered (`False`, the default). Only matters when both `w` and `h` are set."""
        return bool(self._data_of(("image",), "stretch").get("stretch", False))

    @stretch.setter
    @_labelled(_element_label("stretch", False))
    def stretch(self, value):
        current = bool(self._data_of(("image",), "stretch").get("stretch", False))
        checks.boolean(f"{self._id}.stretch", None, value)
        if value == current:
            return
        self._write(stretch=True if value else None)

    @property
    def rich(self):
        """Whether `<text …>` spans in a text's markup or a code element's source are read, `True` or
        `False`. On by default for text and off for code. Off, a text is plain words (its `«name:…»`
        tags still work); on, code shows spans such as `<text weight="800">main</text>` over its
        highlighting, and every other `<` stays a character. Turning it on is refused while the
        source has a span that is broken."""
        data = self._data_of(("text", "code"), "rich")
        return bool(data.get("rich", data["kind"] == "text"))

    @rich.setter
    @_labelled(_element_label("rich", False))
    def rich(self, value):
        data = self._data_of(("text", "code"), "rich")
        checks.boolean(f"{self._id}.rich", None, value)
        if value == bool(data.get("rich", data["kind"] == "text")):
            return
        # Only the unusual value is stored: `False` on text, `True` on code.
        if data["kind"] == "text":
            self._write(rich=None if value else False)
        else:
            self._write(rich=True if value else None)

    @property
    def direction(self):
        """A group's direction: `row` (left to right), `column` (top to bottom) or `None` for a group
        that places its children freely.

        Turning it off leaves the children where they are; turning it on lays them out, removing
        their bindings, and is refused while a child has position keys.
        """
        return self._data_of(GROUPS, "direction").get("direction")

    @direction.setter
    @_labelled(_element_label("direction", False))
    def direction(self, value):
        self._data_of(GROUPS, "direction")
        if value is not None:
            checks.choice(f"{self._id}.direction", None, value, RUNS)
        dropped = self._ctx.doc.set_direction(self._scene, self._id, value)
        self._ctx.touch(self._scene, self._id, "changed")
        if dropped:
            self._ctx.counts["removed the binding of"] += dropped

    @property
    def align(self):
        """Where a group puts its content inside its box, as fractions `(fx, fy)`: 0 is the left or
        top edge, 0.5 the center and 1 the right or bottom edge. Centered by default.

        Children without a position of their own are placed by it; in a row or column it places
        the children across the direction. Set a pair, one fraction for both axes, or `start`,
        `center` or `end`.
        """
        data = self._data_of(GROUPS, "align")
        fx, fy = data.get("align", [_HALF, _HALF])
        return (_number(fx), _number(fy))

    @align.setter
    @_labelled(_element_label("align", False))
    def align(self, value):
        self._data_of(GROUPS, "align")
        fx, fy = _align_value(f"{self._id}.align", None, value)
        if self._ctx.doc.is_animated(self._scene, self._id, ["align_x", "align_y"]):
            self._edit(align_x=fx, align_y=fy)
        else:
            self._write(align=[fx, fy])

    padding = _field("padding", GROUPS, doc="The space inside a group's edges, in slide pixels: its content and alignment stay\nthat far inside its box. Not animatable.", check=checks.non_negative)

    gap = _field("gap", RUNS, doc="The space between the children of a row or column, in slide pixels.", check=checks.non_negative)
    reserve = _field("reserve", RUNS, doc='Whether a row or column keeps room for children outside their lifetime, so revealing them\none by one never shifts the others. True by default.', check=checks.boolean)

    @property
    def x2(self):
        """An open path's end point x, in slide pixels: a shortcut for `end.x`."""
        self._arrow_data("x2")
        return _number(self._ctx.doc.arrow_points(self._scene, self._id)[1][0])

    @x2.setter
    @_labelled(_element_label("x2", False))
    def x2(self, value):
        checks.number(f"{self._id}.x2", None, value)
        self._move_end("x2", x=value)

    @property
    def y2(self):
        """An open path's end point y, in slide pixels: a shortcut for `end.y`."""
        self._arrow_data("y2")
        return _number(self._ctx.doc.arrow_points(self._scene, self._id)[1][1])

    @y2.setter
    @_labelled(_element_label("y2", False))
    def y2(self, value):
        checks.number(f"{self._id}.y2", None, value)
        self._move_end("y2", y=value)

    def _move_end(self, member: str, x=None, y=None) -> None:
        """Moves an open path's end: a fixed or attached end becomes this point; on a free path the
        last node moves, so the path stays free.
        """
        data = self._arrow_data(member)
        ex, ey = self._ctx.doc.arrow_points(self._scene, self._id)[1]
        target = (ex if x is None else x, ey if y is None else y)
        if "end" in data:
            self._set_end_point(target)
            return
        nodes = self.nodes
        nodes[len(nodes) - 1].move(target[0] - ex, target[1] - ey)

    def _edit(self, **changes) -> None:
        self._ctx.doc.edit(self._scene, self._id, json.dumps(changes))
        self._ctx.touch(self._scene, self._id, "changed")

    def _value_of(self, name: str):
        return json.loads(self._ctx.doc.value_of(self._scene, self._id, name))

    def _hold_pivot(self, data: dict) -> dict:
        """Nothing to hold: a pivot is a fraction of the box, so a child's move cannot shift it."""
        return {}

    def _write_transform(self, **changes) -> None:
        data = self._data()
        if self._ctx.doc.is_animated(self._scene, self._id, list(changes)):
            pivot = self._hold_pivot(data) if set(changes) - {"opacity"} else {}
            if pivot:
                self._ctx.doc.set_transform(self._scene, self._id, json.dumps(pivot))
            self._edit(**changes)
            return
        merged = {**_TRANSFORM_DEFAULTS, **data, **changes}
        if (merged["scale_x"], merged["scale_y"], merged["rotation"]) == (1, 1, 0):
            changes |= {"pivot_x": None, "pivot_y": None}
        else:
            changes |= self._hold_pivot(data)
        self._ctx.doc.set_transform(self._scene, self._id, json.dumps(changes))
        self._ctx.touch(self._scene, self._id, "changed")

    @property
    def rotation(self):
        """Rotation in degrees, clockwise, around the element's center. Animatable with `key()`."""
        return _number(self._value_of("rotation"))

    @rotation.setter
    @_labelled(_element_label("rotation", False))
    def rotation(self, value):
        checks.number(f"{self._id}.rotation", None, value)
        self._write_transform(rotation=value)

    @property
    def opacity(self):
        """Opacity from 0 (invisible) to 1. Animatable with `key()`. An element that is merely
        transparent still exists; see `born` and `dies` for when it exists at all.
        """
        return _number(self._value_of("opacity"))

    @opacity.setter
    @_labelled(_element_label("opacity", False))
    def opacity(self, value):
        checks.fraction(f"{self._id}.opacity", None, value)
        self._write_transform(opacity=value)

    @property
    def scale(self):
        """Scale factor, 1 by default. Set a number, or `(sx, sy)` for different horizontal and vertical
        scales. Animatable with `key()`.
        """
        sx, sy = self._value_of("scale_x"), self._value_of("scale_y")
        return _number(sx) if sx == sy else (_number(sx), _number(sy))

    @scale.setter
    @_labelled(_element_label("scale", False))
    def scale(self, value):
        member = f"{self._id}.scale"
        if isinstance(value, (tuple, list)):
            if len(value) != 2:
                raise checks.wrong_type(member, None, "a number or (scale_x, scale_y)", value)
            checks.positive(member, "scale_x", value[0])
            checks.positive(member, "scale_y", value[1])
        else:
            checks.positive(member, None, value)
        sx, sy = value if isinstance(value, (tuple, list)) else (value, value)
        self._write_transform(scale_x=sx, scale_y=sy)

    @property
    def pivot(self):
        """The point the element scales and turns about, as `(x, y)` on the slide, or `None` for
        the center of its contents. Not animatable.

        Setting it moves the element's own position so that it stays where it is at the playhead.
        It needs a fixed, unanimated position. With animated scale or rotation the element holds
        still only at the playhead; at other moments it turns or scales about the new point.
        """
        point = self._ctx.doc.pivot_on_slide(self._scene, self._id)
        return None if point is None else Point(point[0], point[1])

    @pivot.setter
    @_labelled(_element_label("pivot", False))
    def pivot(self, value):
        member = f"{self._id}.pivot"
        if value is None:
            self._ctx.doc.set_pivot(self._scene, self._id, None)
        else:
            checks.pair(member, None, value, "(x, y) on the slide or None")
            checks.number(member, "x", value[0])
            checks.number(member, "y", value[1])
            self._ctx.doc.set_pivot(self._scene, self._id, (float(value[0]), float(value[1])))
        self._ctx.touch(self._scene, self._id, "changed")

    def _fade(self, side: str):
        kind, ms = self._ctx.doc.fade(self._scene, self._id, side)
        if kind == "none":
            return None
        if kind == "custom":
            return "custom"
        return _number(ms / 1000)

    def _set_fade(self, side: str, value) -> None:
        member = f"{self._id}.fade_{side}"
        if value is not None:
            checks.non_negative(member, None, value)
        ms = None if value is None else round(value * 1000)
        self._ctx.doc.set_fade(self._scene, self._id, side, ms)
        self._ctx.touch(self._scene, self._id, "changed")

    @property
    def fade_in(self):
        """How long the element fades in when it is born, in seconds, or `None`. `"custom"` when
        its opacity is animated another way at that point.

        Setting it writes ordinary opacity keys at the start of the segment it is born in (0, then
        its opacity at that time); `None` removes them. Other opacity keys are kept.
        """
        return self._fade("in")

    @fade_in.setter
    @_labelled(_element_label("fade_in", False))
    def fade_in(self, value) -> None:
        self._set_fade("in", value)

    @property
    def fade_out(self):
        """How long the element fades out before it dies, in seconds, or `None`. `"custom"` when
        its opacity is animated another way at that point.

        Setting it writes opacity keys that end at the end of the segment it dies in (the last one
        if it never dies): its opacity, then 0. The end is the segment's length without these keys,
        so a fade-out on an empty segment makes it that long. `None` removes them.
        """
        return self._fade("out")

    @fade_out.setter
    @_labelled(_element_label("fade_out", False))
    def fade_out(self, value) -> None:
        self._set_fade("out", value)

    @property
    def children(self) -> Collection:
        """The elements inside a group, row or column, in order."""
        self._data_of(CONTAINERS, "children")
        ids = self._ctx.doc.children(self._scene, self._id)
        return Collection((Element(self._ctx, self._scene, e) for e in ids), self._ctx)

    @property
    def descendants(self) -> Collection:
        """Every element inside a group, row or column, nested ones included, in painting order."""
        self._data_of(CONTAINERS, "descendants")
        found: list[Element] = []

        def walk(parent: str) -> None:
            for child in self._ctx.doc.children(self._scene, parent):
                found.append(Element(self._ctx, self._scene, child))
                walk(child)

        walk(self._id)
        return Collection(found, self._ctx)

    def __delattr__(self, name: str):
        # `del s.cell1`: a child of a component is part of its output and cannot be removed.
        if not name.startswith("_") and self._data()["kind"] == "component":
            inside = next((c for c in self.children if c.name == name), None)
            if inside is not None:
                raise RuntimeError(
                    f"the inside of component {self.name} changes only through its parameters"
                )
        raise AttributeError(f"cannot delete {name!r}")

    def __getattr__(self, name: str):
        # Only reached when `name` is not a member: a child of this group by that name.
        if not name.startswith("_") and name not in ("children",):
            try:
                kind = self._data()["kind"]
                if kind in CONTAINERS:
                    for child in self.children:
                        if child.name == name:
                            return child
            except (LookupError, ValueError, KeyError):
                pass
        raise AttributeError(f"'{type(self).__name__}' object has no attribute '{name}'")

    @property
    def full_name(self) -> str:
        """The element's name with its groups' names, from the top of the scene: `card.title`.
        (`path` is an image's file.)"""
        return self._ctx.doc.path_of(self._scene, self._id)

    @property
    def name(self) -> str | None:
        """The element's own name, such as `title`, or `None`. A named element is also a global name
        in the console. Set `None` to remove the name.
        """
        return self._data().get("name")

    @name.setter
    @_labelled(_element_label("name", False))
    def name(self, value: str | None):
        checks.name(f"{self._id}.name", None, value)
        self._ctx.doc.rename_element(self._scene, self._id, value)
        self._ctx.touch(self._scene, self._id, "renamed")

    @_labelled(_element_label("tag", True))
    def tag(self, name: str) -> Part:
        """A tagged part of a text or code element, marked `«name:…»` in its source.

        Use it in expressions, such as `label.left = code1.ref.tag("ret").right + 10`.
        """
        checks.text(f"{self._id}.tag()", "name", name)
        self._data_of(("text", "code"), "tag")
        return Part(self, tag=name)

    @_labelled(_element_label("line", True))
    def line(self, number: int) -> Part:
        """One line of a code element, numbered from 1, for expressions and highlights."""
        member = f"{self._id}.line()"
        checks.integer(member, "number", number)
        if number < 1:
            raise checks.wrong_value(member, "number", "1 or more", number)
        return self.lines(number, number)

    @_labelled(_element_label("lines", True))
    def lines(self, first: int, last: int) -> Part:
        """Lines `first` to `last` of a code element, numbered from 1 and inclusive."""
        member = f"{self._id}.lines()"
        checks.integer(member, "first", first)
        checks.integer(member, "last", last)
        if first < 1:
            raise checks.wrong_value(member, "first", "1 or more", first)
        if last < first:
            raise checks.wrong_value(member, "last", f"{first} or more", last)
        self._data_of(("code",), "lines")
        return Part(self, lines=(first, last))

    def _segment(self, value) -> int:
        return _segment_position(self._ctx, self._scene, value)

    @property
    def born(self):
        """The segment in which the element appears, as a number from 1, or `None` for the start of
        the scene. Set a number or a cue name.
        """
        first, _ = self._ctx.doc.lifetime(self._scene, self._id)
        return None if first is None else first + 1

    @born.setter
    @_labelled(_element_label("born", False))
    def born(self, value):
        _, last = self._ctx.doc.lifetime(self._scene, self._id)
        first = None if value is None else self._segment(value)
        self._ctx.doc.set_lifetime(self._scene, self._id, first, last)
        self._ctx.touch(self._scene, self._id, "changed")

    @property
    def dies(self):
        """The last segment in which the element exists, as a number from 1, or `None` for the end of
        the scene. Set a number or a cue name.
        """
        _, last = self._ctx.doc.lifetime(self._scene, self._id)
        return None if last is None else last + 1

    @dies.setter
    @_labelled(_element_label("dies", False))
    def dies(self, value):
        first, _ = self._ctx.doc.lifetime(self._scene, self._id)
        last = None if value is None else self._segment(value)
        self._ctx.doc.set_lifetime(self._scene, self._id, first, last)
        self._ctx.touch(self._scene, self._id, "changed")

    @property
    def alive(self) -> bool:
        """Whether the element exists at the playhead, that is, within its lifetime."""
        return self._ctx.doc.alive(self._scene, self._id)

    def always(self) -> None:
        """Makes the element exist for the whole scene again, clearing `born` and `dies`."""
        self._ctx.doc.set_lifetime(self._scene, self._id, None, None)
        self._ctx.touch(self._scene, self._id, "changed")

    @_labelled(_element_label("born_here", True))
    def born_here(self, fade=0.3) -> None:
        """Makes the element appear in the playhead's segment.

        With `fade` in seconds (0.3 by default) it also fades in. Pass `fade=None` to appear at once.
        The B key does the same in the editor, and Shift+B without the fade.
        """
        if fade is not None:
            checks.non_negative(f"{self._id}.born_here()", "fade", fade)
        fade_ms = None if fade is None else round(fade * 1000)
        self._ctx.doc.born_here(self._scene, self._id, fade_ms)
        self._ctx.touch(self._scene, self._id, "changed")

    @_labelled(_element_label("key", True))
    def key(self, *names, at=None, segment=None, ease=None, hold=False, **values) -> None:
        """Sets keyframes for one or more properties, such as `box.key(x=900, at=1.5)`.

        `at` is seconds from the start of the segment, and `segment` a number or cue name. Both default
        to the playhead. `ease` is `linear`, `ease-in`, `ease-out`, `ease-in-out` or `step`. With
        `hold=True`, each named property is keyed with the value of its last keyframe before that
        moment, so it stays still until then (`box.key("x", at=0.6, hold=True)`). The
        animatable properties are `x`, `y`, `scale` (or `scale_x` and `scale_y`), `rotation`, `opacity`,
        `fill`, `stroke_color`, `stroke_width`, a path's or arrow's `shape`, an arrow's `end_x` and
        `end_y`, and a group's `w`, `h` and `align` (or `align_x` and `align_y`). A name given alone, such as `p.key("shape")`, keys the value the property has at that moment, so `box.key("x", at=0.3)` holds where `box` is at 0.3 s. A `shape` is a
        list of points or Nodes on the slide, with as many nodes as the element has.
        """
        member = f"{self._id}.key()"
        if at is not None:
            checks.non_negative(member, "at", at)
        if hold:
            checks.boolean(member, "hold", hold)
            if values:
                raise TypeError(f"{member}: hold takes property names, not values, such as key(\"x\", hold=True)")
            if not names:
                raise TypeError(f"{member}: hold needs a property name, such as key(\"x\", hold=True)")
        if ease is not None:
            checks.choice(member, "ease", ease, ("linear", "ease-in", "ease-out", "ease-in-out", "step", "ease_in", "ease_out", "ease_in_out"))
        for name in names:
            if not isinstance(name, str):
                raise checks.wrong_type(member, "name", "a property name", name)
            if name not in _KEYABLE:
                raise checks.wrong_value(member, "name", "an animatable property such as x or opacity", name)
        for name in (*names, *values):
            for part in ("scale_x", "scale_y") if name == "scale" else (name,):
                if part in _BINDABLE and self._ctx.doc.definition(self._scene, self._id, part)[0] == "expr":
                    text = self._ctx.doc.definition(self._scene, self._id, part)[1]
                    raise ValueError(
                        f'{self._id}.{part} is bound to "{text}"; unbind it first'
                    )
        for name, value in values.items():
            if name in ("fill", "stroke_color"):
                checks.color(member, name, value)
            elif name == "opacity":
                checks.fraction(member, name, value)
            elif name in ("scale_x", "scale_y", "stroke_width"):
                checks.positive(member, name, value)
            elif name == "scale":
                if isinstance(value, (tuple, list)):
                    checks.pair(member, name, value, "a number or (scale_x, scale_y)")
                else:
                    checks.positive(member, name, value)
            elif name == "shape":
                if not isinstance(value, (list, tuple)):
                    raise checks.wrong_type(member, name, "a list of points or Nodes", value)
            elif name in ("w", "h"):
                checks.positive(member, name, value)
            elif name == "align":
                _align_value(member, name, value)
            elif name in _KEYABLE:
                checks.number(member, name, value)
        index = None if segment is None else self._segment(segment)
        ms = None if at is None else at * 1000
        if hold:
            parts = []
            for name in names:
                if not isinstance(name, str):
                    raise checks.wrong_type(member, "name", "a property name", name)
                if name not in _KEYABLE:
                    raise checks.wrong_value(member, "name", "an animatable property such as x or opacity", name)
                parts.extend({"scale": ("scale_x", "scale_y"), "align": ("align_x", "align_y")}.get(name, (name,)))
            for part in parts:
                self._ctx.doc.hold_key(self._scene, self._id, part, index, ms, ease)
            self._ctx.touch(self._scene, self._id, "changed")
            return
        for name in names:
            if not isinstance(name, str):
                raise checks.wrong_type(member, "name", "a property name", name)
            if name in values:
                continue
            # `scale` and `align` are two stored properties each; key both at their values at that
            # moment, so the new key holds what the track already shows there.
            parts = {"scale": ("scale_x", "scale_y"), "align": ("align_x", "align_y")}.get(name, (name,))
            for part in parts:
                values.setdefault(part, json.loads(self._ctx.doc.value_of(self._scene, self._id, part, index, ms)))
        if "shape" in values and isinstance(values["shape"], (list, tuple)):
            nodes = _nodes_json(member, values["shape"], argument="shape")
            count = len(NodeList(self))
            if len(nodes) != count:
                raise checks.wrong_value(member, "shape", f"{count} nodes like {self._id}", len(nodes))
            current = json.loads(self._ctx.doc.shape_on_slide(self._scene, self._id))
            given = {"closed": current["closed"], "nodes": nodes}
            values["shape"] = json.loads(
                self._ctx.doc.shape_from_slide(self._scene, self._id, json.dumps(given))
            )
        unknown = set(values) - _KEYABLE
        if unknown:
            raise TypeError(f"{sorted(unknown)[0]} cannot be animated")
        if not values:
            raise TypeError("key() needs at least one property, such as x=100")
        doc = self._ctx.doc
        changes = dict(values)
        if "scale" in changes:
            scale = changes.pop("scale")
            sx, sy = scale if isinstance(scale, (tuple, list)) else (scale, scale)
            changes |= {"scale_x": sx, "scale_y": sy}
        if "align" in changes:
            fx, fy = _align_value(member, "align", changes.pop("align"))
            changes |= {"align_x": fx, "align_y": fy}
        if changes.keys() & {"x", "y"}:
            now_x, now_y = doc.position(self._scene, self._id)
            target_x = changes.pop("x", now_x)
            target_y = changes.pop("y", now_y)
            slot_x, slot_y, moves_x, moves_y = doc.position_slots(
                self._scene, self._id, target_x - now_x, target_y - now_y
            )
            if "x" in values or moves_x:
                changes["x"] = slot_x
            if "y" in values or moves_y:
                changes["y"] = slot_y
        if changes.keys() & {"scale_x", "scale_y", "rotation"}:
            pivot = self._hold_pivot(self._data())
            if pivot:
                doc.set_transform(self._scene, self._id, json.dumps(pivot))
        for name, value in changes.items():
            doc.set_key(self._scene, self._id, name, json.dumps(value), index, ms, ease)
        self._ctx.touch(self._scene, self._id, "changed")

    @_labelled(_element_label("keys", True))
    def keys(self, name: str) -> list:
        """The keyframes of one property, as `(segment, seconds, value, ease)` tuples."""
        member = f"{self._id}.keys()"
        checks.text(member, "name", name)
        if name not in _KEYABLE:
            raise checks.wrong_value(member, "name", "an animatable property such as x or opacity", name)
        found = []
        for index, ms, value, ease in self._ctx.doc.keys(self._scene, self._id, name):
            parsed = json.loads(value)
            shown = _number(parsed) if isinstance(parsed, (int, float)) else parsed
            found.append((index + 1, ms / 1000, shown, ease.replace("_", "-")))
        return found

    @_labelled(_element_label("clear_key", True))
    def clear_key(self, name: str, at=None, segment=None) -> None:
        """Removes keyframes of one property: the one at `at` seconds in `segment`, or the whole track
        when `at` is not given.
        """
        member = f"{self._id}.clear_key()"
        checks.text(member, "name", name)
        if name not in _KEYABLE:
            raise checks.wrong_value(member, "name", "an animatable property such as x or opacity", name)
        if at is not None:
            checks.non_negative(member, "at", at)
        index = None if segment is None else self._segment(segment)
        ms = None if at is None else at * 1000
        self._ctx.doc.clear_key(self._scene, self._id, name, index, ms)
        self._ctx.touch(self._scene, self._id, "changed")

    def _edit_keys(self, member, kind, names, at, segment, amount=None, about=None, ease=None, strict=True) -> int:
        """Checks the shared arguments of the key-editing members and runs one edit. Returns how many
        keys were chosen."""
        parts = []
        for name in names:
            if not isinstance(name, str):
                raise checks.wrong_type(member, "name", "a property name", name)
            if name not in _KEYABLE:
                raise checks.wrong_value(member, "name", "an animatable property such as x or opacity", name)
            parts.extend({"scale": ("scale_x", "scale_y"), "align": ("align_x", "align_y")}.get(name, (name,)))
        times = None if at is None else [t * 1000 for t in checks.times(member, "at", at)]
        index = None if segment is None else self._segment(segment)
        count = self._ctx.doc.edit_keys(
            self._scene, self._id, parts, times, index, kind, amount,
            None if about is None else about * 1000, ease, strict,
        )
        if count:
            self._ctx.touch(self._scene, self._id, "changed")
        return count

    def _require_keys(self, member: str, count: int) -> None:
        if not count:
            raise LookupError(f"{member}: {self._id} has no matching keyframes in that segment")

    @_labelled(_element_label("shift_keys", True))
    def shift_keys(self, by, *names, at=None, segment=None) -> None:
        """Moves keyframes by `by` seconds, which may be negative, as the timeline's drag does.

        `names` choose the properties (all animated ones if none), `at` one time or a list of times
        in seconds (every keyframe in the segment if not given) and `segment` a number or cue name
        (the playhead's by default). Times land on whole frames, no keyframe goes below 0, and a
        keyframe landing on another of the same property replaces it.
        """
        member = f"{self._id}.shift_keys()"
        by = checks.number(member, "by", by)
        self._require_keys(member, self._edit_keys(member, "shift", names, at, segment, amount=by * 1000))

    @_labelled(_element_label("stretch_keys", True))
    def stretch_keys(self, factor, *names, about=None, at=None, segment=None) -> None:
        """Scales keyframe times by `factor` about `about` seconds (the earliest chosen keyframe by
        default), so `2` makes the animation take twice as long. Takes `names`, `at` and `segment`
        as `shift_keys()` does. Refused if two keyframes of one property would fall on one frame.
        """
        member = f"{self._id}.stretch_keys()"
        factor = checks.positive(member, "factor", factor)
        if about is not None:
            about = checks.non_negative(member, "about", about)
        self._require_keys(
            member, self._edit_keys(member, "stretch", names, at, segment, amount=factor, about=about)
        )

    @_labelled(_element_label("ease_keys", True))
    def ease_keys(self, ease, *names, at=None, segment=None) -> None:
        """Sets how keyframes are approached: `linear`, `ease-in`, `ease-out`, `ease-in-out` or
        `step`. Takes `names`, `at` and `segment` as `shift_keys()` does.
        """
        member = f"{self._id}.ease_keys()"
        checks.choice(member, "ease", ease, _EASES)
        self._require_keys(member, self._edit_keys(member, "ease", names, at, segment, ease=ease))

    @_labelled(_element_label("clear_keys", True))
    def clear_keys(self, *names, at=None, segment=None) -> None:
        """Removes keyframes in one segment. Takes `names`, `at` and `segment` as `shift_keys()`
        does; with none of them it removes every keyframe of the element in the playhead's segment.
        """
        member = f"{self._id}.clear_keys()"
        self._require_keys(member, self._edit_keys(member, "delete", names, at, segment))

    @_labelled(_element_label("place", True))
    def place(self, x, y) -> None:
        """Fixes the element at `(x, y)` in slide pixels, replacing any binding."""
        checks.number(f"{self._id}.place()", "x", x)
        checks.number(f"{self._id}.place()", "y", y)
        self._ctx.doc.place(self._scene, self._id, x, y)
        self._ctx.touch(self._scene, self._id, "moved")

    @_labelled(_element_label("move", True))
    def move(self, dx, dy) -> None:
        """Moves the element by `dx`, `dy` slide pixels. On an element bound to an expression, it changes
        the number at the end of the expression, so the element still follows its target.
        """
        checks.number(f"{self._id}.move()", "dx", dx)
        checks.number(f"{self._id}.move()", "dy", dy)
        data = self._data()
        self._ctx.doc.move_by(self._scene, self._id, dx, dy)
        # A pinned path moves whole: a fixed end goes with its start.
        if data["kind"] == "path" and data.get("end") is not None:
            ex, ey = self._ctx.doc.arrow_points(self._scene, self._id)[1]
            self.end = (ex + dx, ey + dy)
        self._ctx.touch(self._scene, self._id, "moved")

    @_labelled(_element_label("expand", True))
    def expand(self) -> None:
        """Makes the element fill its parent: `w` and `h` become `"fill"` and it is placed at
        `(0, 0)`, the parent's top left corner (the slide's, at the top level). For rectangles,
        ellipses, images and groups; other elements take their size from their content.
        """
        kind = self._data()["kind"]
        if kind not in ("rect", "ellipse", "image", "group"):
            raise AttributeError(f"a {kind}'s size comes from its content, so it cannot expand")
        self.w = "fill"
        self.h = "fill"
        self.place(0, 0)

    def select(self) -> None:
        """Selects this element on the canvas when the command finishes."""
        self._ctx.selection = [(self._scene, self._id)]

    def delete(self) -> None:
        """Deletes the element, and its children if it is a group, row or column."""
        self._ctx.touch(self._scene, self._id, "deleted")
        self._ctx.doc.remove_element(self._scene, self._id)

    @_labelled(_element_label("duplicate", True))
    def duplicate(self, drawings="copy") -> "Element":
        """Copies the element, and everything inside it, right after itself in its parent, exactly
        on top of it, and returns the copy. The copy is selected. Expressions that read elements outside the
        copy are kept; expressions among the copied elements follow the copy. A name is not copied.

        For a drawing, `drawings` says what happens to its `.kra` file: `"copy"` gives the copy its
        own file in `assets/`, `"share"` makes both use the same file.
        """
        member = f"{self._id}.duplicate()"
        checks.drawings(member, "drawings", drawings)
        return _duplicate(self._ctx, [self], drawings)[0]

    @_labelled(_element_label("copy", True))
    def copy(self) -> None:
        """Puts the element on the editor clipboard, to `paste()` later, also in another scene. It
        changes nothing in the document."""
        _copy_to_clipboard(self._ctx, [self])

    @_labelled(_element_label("cut", True))
    def cut(self) -> None:
        """Puts the element on the editor clipboard and deletes it, as `delete()` does."""
        _cut(self._ctx, [self])

    @_labelled(_element_label("copy_to", True))
    def copy_to(self, scene, parent=None, drawings="copy") -> "Element":
        """Copies the element into `scene`, for example `project.scenes["intro"]`, at the end of
        `parent` (a group of that scene) or of its top level, and returns the copy. The clipboard is
        not used. See `duplicate()` for `drawings`.

        The copy keeps its place on the slide and its name where the name is free. In another scene,
        expressions that read elements that were not copied keep the value they had, and keyframes in
        segments the scene does not have are dropped; one line says what changed.
        """
        member = f"{self._id}.copy_to()"
        return _copy_to(self._ctx, [self], scene, parent, drawings, member)[0]

    @_labelled(_element_label("send_forward", True))
    def send_forward(self) -> None:
        """Moves the element one place later among its siblings, so it paints over the next one. In a
        row or column it changes the slot. At the end it does nothing."""
        _reorder(self._ctx, [self], "forward")

    @_labelled(_element_label("send_backward", True))
    def send_backward(self) -> None:
        """Moves the element one place earlier among its siblings. At the start it does nothing."""
        _reorder(self._ctx, [self], "backward")

    @_labelled(_element_label("send_to_front", True))
    def send_to_front(self) -> None:
        """Makes the element the last child of its parent, so it paints over its siblings."""
        _reorder(self._ctx, [self], "front")

    @_labelled(_element_label("send_to_back", True))
    def send_to_back(self) -> None:
        """Makes the element the first child of its parent, so its siblings paint over it."""
        _reorder(self._ctx, [self], "back")

    @property
    def index(self) -> int:
        """The element's position among its siblings, from 0. Later elements paint on top, and in a
        row or column it is the slot. Setting it moves the element, as `move_child()` does."""
        return self._ctx.doc.locate(self._scene, self._id)[1]

    @index.setter
    @_labelled(_element_label("index", False))
    def index(self, value) -> None:
        member = f"{self._id}.index"
        checks.integer(member, None, value)
        parent, current = self._ctx.doc.locate(self._scene, self._id)
        count = len(_siblings(self._ctx, self._scene, parent))
        if not 0 <= value < count:
            raise ValueError(f"{member}: must be 0\u2013{count - 1}, not {value}")
        if value != current:
            self._ctx.doc.reparent(self._scene, self._id, parent, value)
            self._ctx.touch(self._scene, self._id, "moved")

    @_labelled(_element_label("center_on_slide", True))
    def center_on_slide(self, keep=False) -> None:
        """Moves the element to the middle of the slide.

        With `keep=True` the element is bound to the slide's center (its own center on the slide's),
        so it stays centered as its size changes: `el.pos = slide.ref.center` with the origin at
        the element's center.
        """
        checks.boolean(f"{self._id}.center_on_slide()", "keep", keep)
        w, h = self._ctx.doc.resolution()
        if keep:
            self.center = Slide(self._ctx).ref.center
            return
        box = self._box()
        self.move(w / 2 - (box[0] + box[2] / 2), h / 2 - (box[1] + box[3] / 2))

    @_labelled(_element_label("align_to", True))
    def align_to(self, x=None, y=None, to=None) -> None:
        """Aligns the element inside `to` (the slide by default, or any element, tag or line) by
        fractions: `x=0` puts its left edge on the left edge, `x=0.5` centers it and `x=1` puts its
        right edge on the right edge; `y` does the same from top to bottom.

        It places the element once. An axis left out stays where it is.

        Without `to`, inside a group with a fixed size it aligns in the group's box (minus padding)
        and keeps that alignment as the group changes; in a row or column it sets only the
        alignment across the direction. Elsewhere it aligns inside the slide.
        """
        member = f"{self._id}.align_to()"
        if x is not None:
            x = checks.number(member, "x", x)
        if y is not None:
            y = checks.number(member, "y", y)
        if x is None and y is None:
            raise checks.wrong_value(member, None, "at least one of x and y", None)
        if to is None and self._align_in_parent(member, x, y):
            return
        target = Slide(self._ctx) if to is None else to
        if not isinstance(target, (Element, Slide, Part)):
            raise checks.wrong_type(member, "to", "an element, tag, line or slide", to)
        # Following a target needs an expression, which align_to will write once names resolve
        # through the console (feature 017). Until then it places the element once.
        box, target_box = self._box(), target._box()
        goal_x = target_box[0] + (x if x is not None else 0) * (target_box[2] - box[2])
        goal_y = target_box[1] + (y if y is not None else 0) * (target_box[3] - box[3])
        dx = goal_x - box[0] if x is not None else 0
        dy = goal_y - box[1] if y is not None else 0
        self._ctx.doc.move_by(self._scene, self._id, dx, dy)
        self._ctx.touch(self._scene, self._id, "moved")

    @property
    def align_self(self):
        """The element's own alignment in its parent, set by `align_to()` without a target, or
        `None` when the parent's `align` places it. In a column it is `(fx, None)`, in a row
        `(None, fy)`, and in a sized group `(fx, fy)`.

        Set `None` to go back to the parent's alignment; set a pair to align as `align_to(x, y)`
        does. Only children of rows, columns and sized groups have one. Not animatable.
        """
        pair = self._data().get("align_self")
        parent = self.parent
        if pair is None or parent is None:
            return None
        kind = _shown_kind(parent._data())
        if kind == "column":
            return (_number(pair[0]), None)
        if kind == "row":
            return (None, _number(pair[1]))
        return (_number(pair[0]), _number(pair[1]))

    @align_self.setter
    @_labelled(_element_label("align_self", False))
    def align_self(self, value) -> None:
        member = f"{self._id}.align_self"
        parent = self.parent
        data = parent._data() if parent is not None else None
        kind = _shown_kind(data) if data is not None else None
        sized = kind == "group" and "w" in data and "h" in data
        if kind not in RUNS and not sized:
            raise ValueError(f"{member}: align_self is for children of rows, columns and sized groups")
        if value is None:
            if self._data().get("align_self") is not None:
                self._ctx.doc.set_placement(self._scene, self._id, json.dumps({}))
                self._ctx.touch(self._scene, self._id, "moved")
            return
        if (
            not isinstance(value, (tuple, list))
            or len(value) != 2
            or not all(v is None or checks.is_number(v) for v in value)
        ):
            raise checks.wrong_type(member, None, "(fx, fy), with None for an axis left out, or None", value)
        if value[0] is None and value[1] is None:
            raise checks.wrong_value(member, None, "at least one fraction", value)
        if not self._align_in_parent(member, value[0], value[1]):
            raise ValueError(f"{member}: align_self is for children of rows, columns and sized groups")

    def _align_in_parent(self, member: str, x, y) -> bool:
        """`align_to()` without a target inside a sized group or a row or column: the element
        keeps its own alignment in the parent's box. Returns whether it applied.
        """
        parent = self.parent
        if parent is None:
            return False
        data = parent._data()
        kind = _shown_kind(data)
        if kind in RUNS:
            # Across the direction only: the run places its children along it.
            along, across = ("x", "y") if kind == "row" else ("y", "x")
            given = {"x": x, "y": y}
            if given[along] is not None:
                raise checks.wrong_value(
                    member, along, f"left out in a {kind}, which places its children along it", given[along]
                )
            pair = [_HALF, _HALF]
            pair[0 if across == "x" else 1] = given[across]
        elif kind == "group" and "w" in data and "h" in data:
            # An axis left out keeps where the element is now, as a fraction of the box.
            left, top, width, height = parent._box()
            pad = data.get("padding", 0)
            mine = self._box()

            def now(start, room, size, position):
                free = room - 2 * pad - size
                return (position - start - pad) / free if free else 0.5

            pair = [
                x if x is not None else now(left, width, mine[2], mine[0]),
                y if y is not None else now(top, height, mine[3], mine[1]),
            ]
        else:
            return False
        self._ctx.doc.set_placement(self._scene, self._id, json.dumps({"align_self": pair}))
        self._ctx.touch(self._scene, self._id, "moved")
        return True

    @_labelled(_element_label("add", True))
    def add(self, element: "Element", index=None) -> None:
        """Adds `element` to this group, at the end or at position `index` from 0. In a row or
        column it takes that slot; in a free group it keeps its place on the slide. A child of
        this group stays where it is, or moves to `index` as `move_child()` does.
        """
        member = f"{self._id}.add()"
        checks.element_of(member, "element", element, Element)
        if element._scene == self._scene and element.parent == self:
            if index is not None:
                self.move_child(element, index)
            return
        if index is not None:
            checks.index(member, "index", index, len(self._ctx.doc.children(self._scene, self._id)), allow_end=True)
        data = self._data_of(GROUPS, "add")
        if element._scene != self._scene:
            raise ValueError("a group can only hold elements of its own scene")
        position = self._ctx.doc.position(element._scene, element._id)
        self._ctx.doc.reparent(self._scene, element._id, self._id, index)
        if _shown_kind(data) not in RUNS:
            element.place(*position)
        self._ctx.touch(self._scene, element._id, "moved")

    @_labelled(_element_label("add_item", True))
    def add_item(self, text=None) -> "Element":
        """Adds a child at the end like the last child: the same kind and style, with `text` as
        the markup or source of a text or code child. It is born in the segment after the last
        child's birth, adding a cue at the end of the scene if that segment does not exist yet.
        In an empty group the child is a text in the default style. Selects and returns it.
        """
        member = f"{self._id}.add_item()"
        if text is not None:
            checks.text(member, "text", text)
        self._data_of(GROUPS, "add_item")
        ctx, scene, doc = self._ctx, self._scene, self._ctx.doc
        children = doc.children(scene, self._id)
        if not children:
            if not text:
                raise ValueError(f"{member}: text is empty")
            body = json.dumps({"kind": "text", "markup": text})
            child = Element(ctx, scene, doc.insert(scene, body, None))
            ctx.created.add((scene, child._id))
            ctx.counts["created"] += 1
            self.add(child)
            child.select()
            return child
        last = Element(ctx, scene, children[-1])
        kind = last.kind
        if kind in ("text", "code"):
            if not text:
                raise ValueError(f"{member}: text is empty")
        elif text is not None:
            raise ValueError(f"{member}: text only applies to text and code children")
        born = last.born
        child = Element(ctx, scene, doc.duplicate_element(scene, last._id))
        ctx.created.add((scene, child._id))
        ctx.counts["created"] += 1
        if kind == "text":
            child.markup = text
        elif kind == "code":
            child.source = text
        child.name = None
        if born is None:
            doc.set_lifetime(scene, child._id, None, None)
        else:
            if born + 1 > len(doc.segments(scene)):
                doc.append_segment(scene)
            doc.set_lifetime(scene, child._id, born, None)
        child.select()
        return child

    @_labelled(_element_label("remove", True))
    def remove(self, element: "Element") -> None:
        """Takes a child out of this group, row or column. It goes into the group's parent, just
        after the group, and stays where it is on the slide with its current pixel size.
        """
        member = f"{self._id}.remove()"
        checks.element_of(member, "element", element, Element)
        self._data_of(GROUPS, "remove")
        ctx, scene, doc = self._ctx, self._scene, self._ctx.doc
        parent, _ = doc.locate(scene, element._id)
        if parent != self._id:
            raise checks.wrong_value(member, "element", f"a child of {self.id}", element)
        position = doc.position(scene, element._id)
        outer, index = doc.locate(scene, self._id)
        doc.reparent(scene, element._id, outer, index + 1)
        element.place(*position)
        ctx.touch(scene, element._id, "moved")

    @_labelled(_element_label("move_child", True))
    def move_child(self, element: "Element", index: int) -> None:
        """Moves a child of this group to position `index`, counted from 0, which changes its place
        in a row or column and its painting order in any group.
        """
        member = f"{self._id}.move_child()"
        checks.element_of(member, "element", element, Element)
        checks.index(member, "index", index, len(self._ctx.doc.children(self._scene, self._id)))
        self._data_of(GROUPS, "move_child")
        parent, _ = self._ctx.doc.locate(self._scene, element._id)
        if parent != self._id:
            raise ValueError(f"{element.id} is not in this group")
        self._ctx.doc.reparent(self._scene, element._id, self._id, index)
        self._ctx.touch(self._scene, element._id, "moved")

    def ungroup(self) -> Collection:
        """Dissolves a group, row or column, leaving its children in place with their current
        positions and pixel sizes. Returns the children."""
        data = self._data_of(GROUPS, "ungroup")
        return _ungroup(self, data)

    def __eq__(self, other) -> bool:
        return (
            isinstance(other, Element)
            and (self._scene, self._id) == (other._scene, other._id)
        )

    def __hash__(self) -> int:
        return hash((self._scene, self._id))

    def __repr__(self) -> str:
        return f"<{self.kind} {self._id}>"


_EASES = ("linear", "ease-in", "ease-out", "ease-in-out", "step", "ease_in", "ease_out", "ease_in_out")

_KEYABLE = {
    "x",
    "y",
    "scale",
    "scale_x",
    "scale_y",
    "rotation",
    "opacity",
    "fill",
    "stroke_color",
    "stroke_width",
    "shape",
    "end_x",
    "end_y",
    "w",
    "h",
    "align",
    "align_x",
    "align_y",
}


def _segment_position(ctx: Context, scene: str, value, member="segment", argument=None) -> int:
    """The 0-based position of a segment given as a 1-based number or a cue name."""
    segments = ctx.doc.segments(scene)
    if isinstance(value, str):
        for index, (cue, _) in enumerate(segments):
            if cue == value:
                return index
        raise checks.wrong_value(member, argument, "a segment number or the name of a cue", value)
    if not isinstance(value, int) or isinstance(value, bool):
        raise checks.wrong_type(member, argument, "a segment number from 1 or a cue name", value)
    if not 1 <= value <= len(segments):
        raise checks.wrong_value(member, argument, f"between 1 and {len(segments)}", value)
    return value - 1


class Segment:
    """A span of the timeline between two cues, or between a cue and the scene's start or end."""
    __slots__ = ("_ctx", "_scene", "_index")

    def __init__(self, ctx: Context, scene: str, index: int):
        self._ctx = ctx
        self._scene = scene
        self._index = index

    @property
    def number(self) -> int:
        """The segment's position, from 1."""
        return self._index + 1

    @property
    def cue(self) -> str | None:
        """The name of the cue that ends this segment, or `None`. Set it to name or rename the cue."""
        return self._ctx.doc.segments(self._scene)[self._index][0]

    @cue.setter
    @_labelled(lambda self: f"segments[{self._index}].cue")
    def cue(self, name: str | None):
        checks.optional_text(f"segments[{self._index}].cue", None, name)
        self._ctx.doc.rename_cue(self._scene, self._index, name)
        self._ctx.counts["renamed cue"] += 1

    @property
    def duration(self):
        """How long the segment's animation lasts, in seconds. It is 0 on a static segment."""
        return _number(self._ctx.doc.segments(self._scene)[self._index][1] / 1000)

    def delete_cue(self) -> None:
        """Removes the cue that ends this segment, joining it with the next one."""
        self._ctx.doc.delete_cue(self._scene, self._index)
        self._ctx.counts["deleted cue"] += 1

    def __repr__(self) -> str:
        cue = self.cue
        return f"<segment {self.number}{'' if cue is None else ' ' + cue}>"


class Segments:
    """The segments of a scene. Index by number from 0 like a list, or by cue name:
    `scene.segments["reveal"]`.
    """
    __slots__ = ("_ctx", "_scene")

    def __init__(self, ctx: Context, scene: str):
        self._ctx = ctx
        self._scene = scene

    def _count(self) -> int:
        return len(self._ctx.doc.segments(self._scene))

    def __len__(self) -> int:
        return self._count()

    def __iter__(self):
        return (Segment(self._ctx, self._scene, i) for i in range(self._count()))

    def __getitem__(self, key):
        if isinstance(key, str):
            position = _segment_position(self._ctx, self._scene, key, "segments[]", "key")
            return Segment(self._ctx, self._scene, position)
        index = checks.index("segments[]", "key", key, self._count())
        return Segment(self._ctx, self._scene, index)

    def __repr__(self) -> str:
        return repr(list(self))


class Playhead:
    """Where in the current scene's timeline commands act."""

    __slots__ = ("_ctx",)

    def __init__(self, ctx: Context):
        self._ctx = ctx

    @property
    def segment(self) -> int:
        """The playhead's segment, from 1. Setting it keeps the time."""
        return self._ctx.doc.playhead()[0] + 1

    @segment.setter
    def segment(self, value):
        index = _segment_position(self._ctx, self._ctx.doc.current_scene(), value, "playhead.segment")
        self._ctx.doc.set_playhead(index, self.time * 1000)

    @property
    def time(self):
        """The playhead's time within its segment, in seconds."""
        return _number(self._ctx.doc.playhead()[1] / 1000)

    @time.setter
    @_labelled("playhead.time")
    def time(self, value):
        checks.non_negative("playhead.time", None, value)
        self.go(self.segment, value)

    def go(self, segment, time=0) -> None:
        """Moves the playhead to `segment` (a number from 1 or a cue name), `time` seconds in."""
        index = _segment_position(
            self._ctx, self._ctx.doc.current_scene(), segment, "playhead.go()", "segment"
        )
        checks.non_negative("playhead.go()", "time", time)
        try:
            self._ctx.doc.set_playhead(index, time * 1000)
        except ValueError as error:
            raise checks.wrong_value("playhead.go()", "time", "within the segment", time) from error

    def __repr__(self) -> str:
        return f"<playhead at segment {self.segment}, {self.time} s>"


def _flatten_checked(member: str, elements) -> list[Element]:
    """Elements and collections mixed together, refusing anything else."""
    for item in elements:
        if not isinstance(item, (Element, Collection)):
            raise checks.wrong_type(member, "elements", "elements or collections", item)
    return _flatten(elements)


def _flatten(elements) -> list[Element]:
    """Accepts elements and collections mixed together."""
    flat: list[Element] = []
    for item in elements:
        if isinstance(item, Collection):
            flat.extend(item)
        else:
            flat.append(item)
    return flat


def _group(ctx: Context, scene: str, elements: list[Element], name) -> Element:
    if not elements:
        raise ValueError("a group needs at least one element")
    if any(e._scene != scene for e in elements):
        raise ValueError("a group can only hold elements of its own scene")
    doc = ctx.doc
    places = [doc.locate(scene, e._id) for e in elements]
    parents = {parent for parent, _ in places}
    if len(parents) != 1:
        raise ValueError("elements with different parents cannot be grouped")
    parent = parents.pop()
    if parent is not None and _shown_kind(json.loads(doc.element_json(scene, parent))) in RUNS:
        raise ValueError("the children of a row or column cannot be grouped")
    # In painting order, and the group takes the place of the topmost element.
    ordered = [e for _, e in sorted(zip(places, elements), key=lambda pair: pair[0][1])]
    index = max(i for _, i in places) + 1
    body = json.dumps(
        {"kind": "group", "x": 0, "y": 0, "scale_x": 1, "scale_y": 1, "rotation": 0, "opacity": 1}
    )
    group = doc.insert(scene, body, name, parent, index)
    ctx.created.add((scene, group))
    ctx.counts["created"] += 1
    for element in ordered:
        doc.reparent(scene, element._id, group, None)
    return Element(ctx, scene, group)


def _bake_opacity(group: Element, opacity: float) -> None:
    """Every kind has an opacity of its own, so children can take the group's on."""
    for child in group.children:
        own = child._data().get("opacity", 1)
        child._ctx.doc.set_transform(
            child._scene, child._id, json.dumps({"opacity": own * opacity})
        )


def _ungroup(element: Element, data: dict) -> Collection:
    ctx, scene, doc = element._ctx, element._scene, element._ctx.doc
    is_group = data["kind"] == "group"
    scale_x, scale_y = data.get("scale_x", 1), data.get("scale_y", 1)
    rotation, opacity = data.get("rotation", 0), data.get("opacity", 1)
    if is_group and (scale_x != 1 or scale_y != 1 or rotation != 0):
        raise ValueError(
            "a scaled or rotated group cannot be ungrouped, because its children cannot "
            "carry those transforms; reset them first"
        )
    moving = {"x", "y", "scale_x", "scale_y", "rotation", "opacity"} & set(data.get("tracks", {}))
    if is_group and moving:
        raise ValueError(
            "an animated group cannot be ungrouped, because its children cannot "
            f"carry its {sorted(moving)[0]} track"
        )
    if is_group and opacity != 1:
        _bake_opacity(element, opacity)
    parent, index = doc.locate(scene, element._id)
    origin = doc.local_position(scene, element._id)
    children = doc.children(scene, element._id)
    # Read first: a row or column lays out again as each child leaves it.
    locals_before = {child: doc.local_position(scene, child) for child in children}
    freed = []
    for offset, child in enumerate(children):
        local = locals_before[child]
        doc.reparent(scene, child, parent, index + offset)
        placement = {"x": origin[0] + local[0], "y": origin[1] + local[1]}
        doc.set_placement(scene, child, json.dumps(placement))
        ctx.touch(scene, child, "moved")
        freed.append(Element(ctx, scene, child))
    doc.remove_element(scene, element._id)
    return Collection(freed, ctx)


def _cell_origin(index: int, cols: int, rows: int, order: str) -> tuple[int, int]:
    """The (column, row) of the `index`-th cell, filling rows or columns first."""
    if order == "columns":
        return index // rows, index % rows
    return index % cols, index // cols


def _grid(ctx: Context, template: Element, cols: int, rows: int, gap, at, cell=None, order="rows") -> Collection:
    if cols < 1 or rows < 1:
        raise ValueError("a grid needs at least one row and one column")
    gx, gy = gap if isinstance(gap, tuple) else (gap, gap)
    _, _, w, h = template._box()
    w, h = cell if cell is not None else (w, h)
    cells = []
    for index in range(cols * rows):
        if index == 0:
            element = template
        else:
            copy = ctx.doc.duplicate_element(template._scene, template._id)
            ctx.created.add((template._scene, copy))
            ctx.counts["created"] += 1
            element = Element(ctx, template._scene, copy)
        col, row = _cell_origin(index, cols, rows, order)
        _place_box(element, at[0] + col * (w + gx), at[1] + row * (h + gy))
        cells.append(element)
    return Collection(cells, ctx)


def _id_key(element: "Element"):
    prefix = element._id.rstrip("0123456789")
    return (prefix, int(element._id[len(prefix):] or 0))


def _arrange(elements, cols: int, rows: int, gap, at, cell, order: str, by: str, member: str) -> Collection:
    """Arranges existing elements in a grid, writing ordinary positions (feature 010, R-08)."""
    if not elements:
        return Collection([], None)
    ctx = elements[0]._ctx
    for element in elements:
        parent = element.parent
        if parent is not None and _shown_kind(parent._data()) in RUNS:
            raise ValueError(
                f"{member}: {parent.id} places its children; take {element.id} out first"
            )
    boxes = {element: element._box() for element in elements}
    if by == "id":
        ordered = sorted(elements, key=_id_key)
    else:
        ordered = sorted(elements, key=lambda e: (boxes[e][1], boxes[e][0]))
    rows = max(rows, -(-len(ordered) // cols))
    if at is None:
        at = (min(b[0] for b in boxes.values()), min(b[1] for b in boxes.values()))
    w, h = cell if cell is not None else (
        max(b[2] for b in boxes.values()), max(b[3] for b in boxes.values())
    )
    gx, gy = gap
    for index, element in enumerate(ordered):
        col, row = _cell_origin(index, cols, rows, order)
        _place_box(element, at[0] + col * (w + gx), at[1] + row * (h + gy))
    return Collection(ordered, ctx)


def _free_name(ctx: Context, scene: str, stem: str) -> str:
    """`stem1`, `stem2`, …: the first name no element of the scene has."""
    taken = {name for name, _ in ctx.doc.element_names(scene)}
    n = 1
    while f"{stem}{n}" in taken:
        n += 1
    return f"{stem}{n}"


def _place_box(element: Element, left, top) -> None:
    """Puts the top left of an element's box at a point on the slide."""
    x, y, _, _ = element._box()
    px, py = element._ctx.doc.position(element._scene, element._id)
    element.place(px + left - x, py + top - y)


def _is_settable(name: str) -> bool:
    member = getattr(Element, name, None)
    return isinstance(member, property) and member.fset is not None


class Collection:
    """Several elements at once: `sel`, the result of `scene.find()`, and what generators return.

    Setting a member applies it to every element, such as `sel.fill = "red"`. Index it for one
    element (`sel[0]`), and iterate or take `len()` like a list. Build one yourself from elements
    and collections with `Collection(...)`, such as
    `Collection(e for e in scene.all_elements if e.kind == "text")`.
    """
    __slots__ = ("_elements", "_ctx")

    def __init__(self, elements=(), ctx: Context | None = None):
        if ctx is None:
            # Built by hand in the console, such as `Collection([a, b])`: check what was given.
            elements = _flatten_checked("Collection()", list(elements))
            ctx = elements[0]._ctx if elements else None
        self._elements = list(elements)
        self._ctx = ctx

    def __setattr__(self, name: str, value) -> None:
        if name.startswith("_"):
            object.__setattr__(self, name, value)
            return
        if not _is_settable(name):
            raise AttributeError(f"{name} cannot be set on a collection")
        for element in self._elements:
            setattr(element, name, value)

    def __getattr__(self, name: str):
        if not name.startswith("_") and _is_settable(name):
            raise AttributeError(
                f"a collection has no single {name}; read it from one element, such as sel[0].{name}"
            )
        raise AttributeError(f"a collection has no {name}")

    def find(self, predicate) -> "Collection":
        """The elements for which `predicate(element)` is true, such as
        `scene.find(lambda e: e.x > 960)`.
        """
        if not callable(predicate):
            raise checks.wrong_type(
                "Collection.find()", "predicate", "a function such as lambda e: e.x > 960", predicate
            )
        return Collection((e for e in self._elements if predicate(e)), self._ctx)

    def select(self) -> None:
        """Selects these elements on the canvas when the command finishes."""
        if self._ctx is None:
            return
        self._ctx.selection = [(e._scene, e._id) for e in self._elements]

    def move(self, dx, dy) -> None:
        """Moves every element by `dx`, `dy` slide pixels."""
        checks.number("Collection.move()", "dx", dx)
        checks.number("Collection.move()", "dy", dy)
        for element in self._elements:
            element.move(dx, dy)

    def delete(self) -> None:
        """Deletes every element."""
        for element in self._elements:
            element.delete()

    def duplicate(self, drawings="copy") -> "Collection":
        """Copies every element right after itself, as `Element.duplicate()` does, and returns the
        copies. Expressions among the elements follow their copies, and the copies are selected."""
        checks.drawings("Collection.duplicate()", "drawings", drawings)
        return Collection(_duplicate(self._ctx, self._elements, drawings), self._ctx)

    @_labelled("Collection.copy()")
    def copy(self) -> None:
        """Puts the elements on the editor clipboard, as `Element.copy()` does."""
        _copy_to_clipboard(self._ctx, self._elements)

    @_labelled("Collection.cut()")
    def cut(self) -> None:
        """Puts the elements on the editor clipboard and deletes them."""
        _cut(self._ctx, self._elements)

    @_labelled("Collection.copy_to()")
    def copy_to(self, scene, parent=None, drawings="copy") -> "Collection":
        """Copies the elements into `scene`, as `Element.copy_to()` does, and returns the copies."""
        copies = _copy_to(self._ctx, self._elements, scene, parent, drawings, "Collection.copy_to()")
        return Collection(copies, self._ctx)

    @_labelled("Collection.send_forward()")
    def send_forward(self) -> None:
        """Moves each element one place later among its siblings. Elements already last stay put
        without blocking the others, and the elements keep their order."""
        _reorder(self._ctx, self._elements, "forward")

    @_labelled("Collection.send_backward()")
    def send_backward(self) -> None:
        """Moves each element one place earlier among its siblings."""
        _reorder(self._ctx, self._elements, "backward")

    @_labelled("Collection.send_to_front()")
    def send_to_front(self) -> None:
        """Moves each element to the end of its parent, keeping their order."""
        _reorder(self._ctx, self._elements, "front")

    @_labelled("Collection.expand()")
    def expand(self) -> None:
        """Expands every element to fill its parent, as `Element.expand()` does."""
        for element in self._elements:
            element.expand()

    @_labelled("Collection.send_to_back()")
    def send_to_back(self) -> None:
        """Moves each element to the start of its parent, keeping their order."""
        _reorder(self._ctx, self._elements, "back")

    @_labelled("Collection.key()")
    def key(self, *names, **options) -> None:
        """Sets the same keyframes on every element. Takes the arguments of `Element.key()`, so
        `sel.key("x", at=0.3)` keys each element's own x at 0.3 s."""
        for element in self._elements:
            element.key(*names, **options)

    def _edit_keys(self, member: str, run) -> None:
        if not self._elements:
            raise LookupError(f"{member}: the collection is empty")
        if not sum(run(element) for element in self._elements):
            raise LookupError(f"{member}: no element has matching keyframes in that segment")

    @_labelled("Collection.shift_keys()")
    def shift_keys(self, by, *names, at=None, segment=None) -> None:
        """Moves keyframes of every element by `by` seconds. Takes the arguments of
        `Element.shift_keys()`; elements without matching keyframes are skipped."""
        member = "Collection.shift_keys()"
        by = checks.number(member, "by", by)
        self._edit_keys(
            member, lambda e: e._edit_keys(member, "shift", names, at, segment, amount=by * 1000, strict=False)
        )

    @_labelled("Collection.stretch_keys()")
    def stretch_keys(self, factor, *names, about=None, at=None, segment=None) -> None:
        """Scales keyframe times of every element. Takes the arguments of `Element.stretch_keys()`;
        elements without matching keyframes are skipped."""
        member = "Collection.stretch_keys()"
        factor = checks.positive(member, "factor", factor)
        if about is not None:
            about = checks.non_negative(member, "about", about)
        self._edit_keys(
            member,
            lambda e: e._edit_keys(member, "stretch", names, at, segment, amount=factor, about=about, strict=False),
        )

    @_labelled("Collection.ease_keys()")
    def ease_keys(self, ease, *names, at=None, segment=None) -> None:
        """Sets the easing of keyframes of every element. Takes the arguments of
        `Element.ease_keys()`; elements without matching keyframes are skipped."""
        member = "Collection.ease_keys()"
        checks.choice(member, "ease", ease, _EASES)
        self._edit_keys(member, lambda e: e._edit_keys(member, "ease", names, at, segment, ease=ease, strict=False))

    @_labelled("Collection.clear_key()")
    def clear_key(self, name: str, at=None, segment=None) -> None:
        """Removes keyframes of one property of every element. Takes the arguments of
        `Element.clear_key()`."""
        for element in self._elements:
            element.clear_key(name, at=at, segment=segment)

    @_labelled("Collection.clear_keys()")
    def clear_keys(self, *names, at=None, segment=None) -> None:
        """Removes keyframes of every element. Takes the arguments of `Element.clear_keys()`;
        elements without matching keyframes are skipped."""
        member = "Collection.clear_keys()"
        self._edit_keys(member, lambda e: e._edit_keys(member, "delete", names, at, segment, strict=False))

    def always(self) -> None:
        """Makes every element exist for the whole scene."""
        for element in self._elements:
            element.always()

    def born_here(self, fade=0.3) -> None:
        """Makes every element appear in the playhead's segment, fading in over `fade` seconds
        (`None` for no fade).
        """
        if fade is not None:
            checks.non_negative("Collection.born_here()", "fade", fade)
        for element in self._elements:
            element.born_here(fade)

    def stagger_births(self, start=None, order="top", cues=False, fade=None) -> None:
        """Makes the elements appear one per segment, from `start` (a segment number or cue name,
        the playhead's segment by default).

        `order` is `top` (top to bottom, the default), `left` or `id`. If the scene has too few
        segments, pass `cues=True` to add them. With `fade` in seconds, each element also fades in
        when it appears, as `fade_in` writes it.
        """
        member = "Collection.stagger_births()"
        checks.choice(member, "order", order, ("top", "left", "id"))
        checks.boolean(member, "cues", cues)
        if fade is not None:
            checks.non_negative(member, "fade", fade)
        if not self._elements:
            return
        boxes = {e: e._box() for e in self._elements}
        keys = {
            "top": lambda e: (boxes[e][1], boxes[e][0]),
            "left": lambda e: (boxes[e][0], boxes[e][1]),
            "id": lambda e: (e._id.rstrip("0123456789"), int(e._id[len(e._id.rstrip("0123456789")):])),
        }
        if order not in keys:
            raise ValueError(f"unknown order {order!r}")
        ordered = sorted(self._elements, key=keys[order])
        first = ordered[0]
        ctx, scene = first._ctx, first._scene
        begin = (
            ctx.doc.playhead()[0]
            if start is None
            else _segment_position(ctx, scene, start, member, "start")
        )
        needed = begin + len(ordered) - len(ctx.doc.segments(scene))
        if needed > 0 and not cues:
            raise ValueError(f"{member}: {needed} more segments are needed; pass cues=True to add them")
        for _ in range(needed):
            ctx.doc.append_segment(scene)
        for offset, element in enumerate(ordered):
            element.born = begin + offset + 1
            if fade:
                element.fade_in = fade

    @_labelled("Collection.group()")
    def group(self, name=None) -> Element:
        """Puts the elements into a new group and returns it."""
        checks.name("Collection.group()", "name", name)
        if not self._elements:
            raise ValueError("a group needs at least one element")
        first = self._elements[0]
        return _group(first._ctx, first._scene, self._elements, name)

    def align_to(self, x=None, y=None, to=None) -> None:
        """Aligns every element as `Element.align_to()` does, with the same arguments: inside `to`,
        the slide or each element's sized group or row. An element that is `to` itself stays.
        It is one undo step, and if one element cannot be aligned, nothing changes.
        """
        member = "Collection.align_to()"
        if x is not None:
            checks.number(member, "x", x)
        if y is not None:
            checks.number(member, "y", y)
        if x is None and y is None:
            raise checks.wrong_value(member, None, "at least one of x and y", None)
        if to is not None and not isinstance(to, (Element, Slide, Part)):
            raise checks.wrong_type(member, "to", "an element, tag, line or slide", to)
        for element in self._elements:
            if isinstance(to, Element) and to._id == element._id and to._scene == element._scene:
                continue
            element.align_to(x=x, y=y, to=to)

    def align(self, edge: str) -> None:
        """Lines the elements up by `edge`: `left`, `center` or `right` horizontally, or `top`,
        `middle` or `bottom` vertically. Writes ordinary positions.
        """
        checks.choice("Collection.align()", "edge", edge, ("left", "center", "right", "top", "middle", "bottom"))
        boxes = [e._box() for e in self._elements]
        if not boxes:
            return
        left = min(b[0] for b in boxes)
        top = min(b[1] for b in boxes)
        right = max(b[0] + b[2] for b in boxes)
        bottom = max(b[1] + b[3] for b in boxes)
        for element, box in zip(self._elements, boxes):
            match edge:
                case "left":
                    offset = (left - box[0], 0)
                case "right":
                    offset = (right - box[0] - box[2], 0)
                case "center":
                    offset = ((left + right) / 2 - box[0] - box[2] / 2, 0)
                case "top":
                    offset = (0, top - box[1])
                case "bottom":
                    offset = (0, bottom - box[1] - box[3])
                case "middle":
                    offset = (0, (top + bottom) / 2 - box[1] - box[3] / 2)
                case _:
                    raise ValueError(f"unknown edge {edge!r}")
            if offset != (0, 0):
                _place_box(element, box[0] + offset[0], box[1] + offset[1])

    def center_on_slide(self, keep=False) -> None:
        """Moves the elements together to the middle of the slide, keeping their arrangement.

        `keep=True` is not available yet.
        """
        member = "Collection.center_on_slide()"
        checks.boolean(member, "keep", keep)
        if keep:
            raise ValueError(f"{member}: keep is not available yet")
        for element in self._elements:
            parent = element.parent
            if parent is not None and parent.direction is not None:
                raise ValueError(f"{member}: {element.id} is placed by {parent.id}")
        boxes = [e._box() for e in self._elements]
        if not boxes:
            return
        left = min(b[0] for b in boxes)
        top = min(b[1] for b in boxes)
        right = max(b[0] + b[2] for b in boxes)
        bottom = max(b[1] + b[3] for b in boxes)
        w, h = self._elements[0]._ctx.doc.resolution()
        dx, dy = w / 2 - (left + right) / 2, h / 2 - (top + bottom) / 2
        for element, box in zip(self._elements, boxes):
            _place_box(element, box[0] + dx, box[1] + dy)

    def _distribute(self, axis: int, gap) -> None:
        items = sorted(((e._box(), e) for e in self._elements), key=lambda pair: pair[0][axis])
        if len(items) < 2:
            return
        size = axis + 2
        if gap is None:
            first, last = items[0][0], items[-1][0]
            span = last[axis] + last[size] - first[axis]
            gap = (span - sum(box[size] for box, _ in items)) / (len(items) - 1)
        cursor = items[0][0][axis]
        for box, element in items:
            target = (cursor, box[1]) if axis == 0 else (box[0], cursor)
            _place_box(element, *target)
            cursor += box[size] + gap

    def distribute_h(self, gap=None) -> None:
        """Spaces the elements evenly from left to right, keeping the outer two in place, or with a
        fixed `gap` in slide pixels.
        """
        checks.optional_number("Collection.distribute_h()", "gap", gap)
        self._distribute(0, gap)

    def distribute_v(self, gap=None) -> None:
        """Spaces the elements evenly from top to bottom, keeping the outer two in place, or with a
        fixed `gap` in slide pixels.
        """
        checks.optional_number("Collection.distribute_v()", "gap", gap)
        self._distribute(1, gap)

    def arrange_grid(self, cols: int, gap=0, at=None) -> None:
        """Arranges the elements in a grid of `cols` columns, in reading order, with `gap` pixels
        between cells, starting at `at` (the current top left by default). Writes ordinary positions.
        """
        member = "Collection.arrange_grid()"
        checks.integer(member, "cols", cols)
        if cols < 1:
            raise checks.wrong_value(member, "cols", "1 or more", cols)
        checks.number(member, "gap", gap)
        if at is not None:
            checks.point(member, "at", at)
        _arrange(self._elements, cols, 1, (gap, gap), at, None, "rows", "position", member)

    def __len__(self) -> int:
        functions.guard()
        return len(self._elements)

    def __iter__(self):
        functions.guard()
        return iter(self._elements)

    def __getitem__(self, index):
        functions.guard()
        if isinstance(index, slice):
            return Collection(self._elements[index], self._ctx)
        return self._elements[checks.index("elements[]", "index", index, len(self._elements))]

    def __repr__(self) -> str:
        count = len(self._elements)
        shown = ", ".join(e.id for e in self._elements[:8])
        more = ", …" if count > 8 else ""
        return f"<{count} element{'' if count == 1 else 's'}: {shown}{more}>"


def _siblings(ctx: Context, scene: str, parent: str | None) -> list[str]:
    """The IDs of the children of `parent`, or of the scene's top level, in order."""
    return ctx.doc.element_ids(scene) if parent is None else ctx.doc.children(scene, parent)


def _one_scene(member: str, elements: list) -> str:
    scenes = {e._scene for e in elements}
    if len(scenes) != 1:
        raise ValueError(f"{member}: the elements must all be in one scene")
    return scenes.pop()


def _made(ctx: Context, scene: str, ids: list[str], report: str) -> list[Element]:
    """Records, selects and reports the copies just inserted into `scene`."""
    copies = [Element(ctx, scene, copy_id) for copy_id in ids]
    for copy in copies:
        ctx.created.add((scene, copy._id))
        ctx.counts["created"] += 1
    if scene == ctx.doc.current_scene():
        ctx.selection = [(scene, copy._id) for copy in copies]
    if report:
        print(report)
    return copies


def _duplicate(ctx: Context, elements: list[Element], drawings: str) -> list[Element]:
    """Copies elements in place. One snapshot of the whole set, so expressions among the elements
    follow their copies."""
    if not elements:
        return []
    scene = _one_scene("duplicate()", elements)
    clip = ctx.doc.copy_snapshot(scene, [e._id for e in elements])
    ids, report = ctx.doc.instantiate_into(scene, clip, None, None, drawings, False, True)
    return _made(ctx, scene, ids, report)


def _copy_to_clipboard(ctx: Context, elements: list[Element]) -> None:
    scene = _one_scene("copy()", elements) if elements else ctx.doc.current_scene()
    ctx.doc.set_clipboard(ctx.doc.copy_snapshot(scene, [e._id for e in elements]))


def _cut(ctx: Context, elements: list[Element]) -> None:
    scene = _one_scene("cut()", elements) if elements else ctx.doc.current_scene()
    clip = ctx.doc.copy_snapshot(scene, [e._id for e in elements])
    for root in json.loads(clip)["roots"]:
        Element(ctx, scene, root["element"]["id"]).delete()
    ctx.doc.set_clipboard(clip)


def _copy_to(ctx: Context, elements: list[Element], scene, parent, drawings, member: str):
    if not isinstance(scene, SceneRef):
        raise checks.wrong_type(member, "scene", "a scene, such as project.scenes[\"intro\"]", scene)
    checks.drawings(member, "drawings", drawings)
    if parent is not None:
        checks.element_of(member, "parent", parent, Element)
        if parent._scene != scene._id or parent.kind != "group":
            raise ValueError(f'{member}: parent must be a group in scene "{scene.name}"')
    if not elements:
        return []
    source = _one_scene(member, elements)
    clip = ctx.doc.copy_snapshot(source, [e._id for e in elements])
    parent_id = None if parent is None else parent._id
    ids, report = ctx.doc.instantiate_into(scene._id, clip, parent_id, None, drawings, True)
    return _made(ctx, scene._id, ids, report)


def _reordered(order: list[str], chosen: set[str], step: str) -> list[str]:
    """`order` after moving `chosen` as a block: one place, or to an end. Those already at the
    edge stay, without blocking the rest."""
    result = list(order)
    if step == "forward":
        for i in range(len(result) - 2, -1, -1):
            if result[i] in chosen and result[i + 1] not in chosen:
                result[i], result[i + 1] = result[i + 1], result[i]
    elif step == "backward":
        for i in range(1, len(result)):
            if result[i] in chosen and result[i - 1] not in chosen:
                result[i], result[i - 1] = result[i - 1], result[i]
    elif step == "front":
        result = [x for x in order if x not in chosen] + [x for x in order if x in chosen]
    else:
        result = [x for x in order if x in chosen] + [x for x in order if x not in chosen]
    return result


def _reorder(ctx: Context, elements: list[Element], step: str) -> None:
    """Moves elements within their own parents; nothing moves if nothing would change."""
    groups: dict[tuple[str, str | None], set[str]] = {}
    for element in elements:
        parent, _ = ctx.doc.locate(element._scene, element._id)
        groups.setdefault((element._scene, parent), set()).add(element._id)
    for (scene, parent), chosen in groups.items():
        current = _siblings(ctx, scene, parent)
        wanted = _reordered(current, chosen, step)
        for position, wanted_id in enumerate(wanted):
            if current[position] == wanted_id:
                continue
            ctx.doc.reparent(scene, wanted_id, parent, position)
            current.remove(wanted_id)
            current.insert(position, wanted_id)
            if wanted_id in chosen:
                ctx.touch(scene, wanted_id, "moved")


def _paste_function(ctx: Context):
    def paste(drawings="copy") -> Collection:
        """Pastes the editor clipboard (from `copy()`, `cut()` or Ctrl+C) into the current scene
        and returns the copies, which are selected. They go at the end of the selected group, or
        after the last selected element, or at the end of the scene when nothing is selected, at the
        same positions as the originals. See `Element.duplicate()` for `drawings`.
        """
        checks.drawings("paste()", "drawings", drawings)
        clip = ctx.doc.clipboard()
        if clip is None:
            raise ValueError("paste(): the clipboard is empty")
        scene = ctx.doc.current_scene()
        chosen = ctx.selection if ctx.selection is not None else [(scene, i) for i in ctx.doc.selection()]
        selected = [element for owner, element in chosen if owner == scene]
        parent = index = None
        if len(selected) == 1 and Element(ctx, scene, selected[0]).kind == "group":
            parent = selected[0]
        elif selected:
            order = ctx.doc.all_element_ids(scene)
            last = max(selected, key=order.index)
            parent, at = ctx.doc.locate(scene, last)
            index = at + 1
        ids, report = ctx.doc.instantiate_into(scene, clip, parent, index, drawings, True)
        return Collection(_made(ctx, scene, ids, report), ctx)

    return paste


class SceneRef:
    """A scene: `scene` is the current one, and `project.scenes` lists them all.

    The element constructors (`Rect`, `Text`, …) are also members, so `project.scenes["intro"].Rect()`
    creates an element in another scene.
    """
    __slots__ = ("_ctx", "_id")

    def __init__(self, ctx: Context, scene: str):
        self._ctx = ctx
        self._id = scene

    @property
    def id(self) -> str:
        """The scene's stable ID, which survives renaming."""
        return self._id

    @property
    def name(self) -> str:
        """The scene's name, which is also its file name in `scenes/`. Set it to rename the scene."""
        return self._ctx.doc.scene_name(self._id)

    @name.setter
    @_labelled('scene.name')
    def name(self, value: str):
        checks.text("scene.name", None, value)
        self._ctx.doc.rename_scene(self._id, value)
        self._ctx.counts["renamed scene"] += 1

    @property
    def background(self) -> str | None:
        """The scene's own background color, such as `"#ffffffff"`, or `None` when it uses the
        project's (`project.background`). Set a CSS color such as `"green"`, or `None` to go back to
        the project's.
        """
        return self._ctx.doc.scene_background(self._id)

    @background.setter
    @_labelled('scene.background')
    def background(self, value) -> None:
        checks.optional_color("scene.background", None, value)
        before = self._ctx.doc.scene_background(self._id)
        self._ctx.doc.set_scene_background(self._id, value)
        if self._ctx.doc.scene_background(self._id) != before:
            self._ctx.counts["changed scene"] += 1

    @property
    def segments(self) -> Segments:
        """The scene's segments, by number from 1 or by cue name."""
        return Segments(self._ctx, self._id)

    def _change_time(self, member, insert, seconds, at, segment) -> None:
        seconds = checks.positive(member, "seconds", seconds)
        if at is not None:
            at = checks.non_negative(member, "at", at)
        index = None if segment is None else _segment_position(self._ctx, self._id, segment, member, "segment")
        changed = self._ctx.doc.change_time(
            self._id, insert, seconds * 1000, index, None if at is None else at * 1000
        )
        if changed:
            self._ctx.counts["inserted time" if insert else "removed time"] += 1

    @_labelled("insert_time()")
    def insert_time(self, seconds, at=None, segment=None) -> None:
        """Inserts `seconds` of time at `at` seconds into `segment` (both default to the playhead):
        every keyframe after that moment moves later, a motion passing through it pauses there, and
        at the segment's end the segment simply gets longer, as the timeline's Wait button does.
        """
        self._change_time("insert_time()", True, seconds, at, segment)

    @_labelled("remove_time()")
    def remove_time(self, seconds, at=None, segment=None) -> None:
        """Removes up to `seconds` of time from `at` seconds into `segment` (both default to the
        playhead), but not past the segment's end: keyframes inside are deleted and later ones move
        earlier, as the timeline's Remove time button does.
        """
        self._change_time("remove_time()", False, seconds, at, segment)

    def __getitem__(self, path) -> "Element":
        """An element by its name or dotted path, such as `scene["card.title"]`."""
        if not isinstance(path, str):
            raise checks.wrong_type("scene[]", None, "a name or dotted path such as 'card.title'", path)
        found = None
        level = list(self.elements)
        for part in path.split("."):
            found = next((e for e in level if e.name == part), None)
            if found is None:
                raise LookupError(f"scene[]: no element called {part!r} in {path!r}")
            level = list(found.children) if found.kind in GROUPS else []
        return found

    @property
    def elements(self) -> Collection:
        """Every element at the top of the scene, in painting order."""
        ids = self._ctx.doc.element_ids(self._id)
        return Collection((Element(self._ctx, self._id, e) for e in ids), self._ctx)

    @_labelled("scene.add()")
    def add(self, element, index=None) -> None:
        """Moves `element` of this scene to the top level, at the end or at position `index` from 0.
        It keeps its place on the slide and its current pixel size, as when it leaves a group with
        `remove()`. An element already at the top level just moves to `index`.
        """
        member = "scene.add()"
        checks.element_of(member, "element", element, Element)
        if element._scene != self._id:
            raise ValueError(f"{member}: element must be in this scene")
        doc = self._ctx.doc
        parent, _ = doc.locate(self._id, element._id)
        if index is not None:
            checks.index(member, "index", index, len(doc.element_ids(self._id)), allow_end=parent is not None)
        if parent is None:
            if index is not None:
                element.index = index
            return
        position = doc.position(self._id, element._id)
        doc.reparent(self._id, element._id, None, index)
        element.place(*position)
        self._ctx.touch(self._id, element._id, "moved")

    @property
    def all_elements(self) -> Collection:
        """Every element of the scene, including those inside groups, rows and columns, in painting
        order."""
        ids = self._ctx.doc.all_element_ids(self._id)
        return Collection((Element(self._ctx, self._id, e) for e in ids), self._ctx)

    @_labelled('find()')
    def find(self, predicate, deep=False) -> Collection:
        """The scene's elements for which `predicate(element)` is true, such as
        `scene.find(lambda e: e.kind == "text")`.

        Only top-level elements are searched unless `deep=True`, which also searches inside groups,
        rows and columns.
        """
        if not callable(predicate):
            raise checks.wrong_type("find()", "predicate", "a function such as lambda e: e.x > 960", predicate)
        checks.boolean("find()", "deep", deep)
        return (self.all_elements if deep else self.elements).find(predicate)

    @_labelled('pick()')
    def pick(self, *names: str) -> Collection:
        """The elements with these IDs or names, as a collection: `scene.pick("title", "rect3")`."""
        for name in names:
            checks.text("pick()", "names", name)
        by_name = dict(self._ctx.doc.element_names(self._id))
        known = set(self._ctx.doc.all_element_ids(self._id))
        picked = []
        for name in names:
            element = by_name.get(name, name)
            if element not in known:
                raise LookupError(f"no element called {name}")
            picked.append(Element(self._ctx, self._id, element))
        return Collection(picked, self._ctx)

    def _create(self, kind: str, x, y, name, **fields) -> Element:
        fields = {key: value for key, value in fields.items() if value is not None}
        # `fill`, `rel(f)` and formulas are bindings: made after the element, by its setters.
        bound = {k: fields.pop(k) for k in ("w", "h") if isinstance(fields.get(k), (str, Expr))}
        for key in bound:
            fields[key] = 100
        position = {} if x is None and y is None else {"x": x, "y": y}
        body = json.dumps({"kind": kind, **position, **fields})
        element = self._ctx.doc.insert(self._id, body, name)
        self._ctx.created.add((self._id, element))
        self._ctx.counts["created"] += 1
        made = Element(self._ctx, self._id, element)
        for key, value in bound.items():
            setattr(made, key, value)
        return made

    def _defaults(self) -> dict:
        return json.loads(self._ctx.doc.defaults_json())

    def _stroke(self, stroke, stroke_width, defaults) -> dict | None:
        color = stroke if stroke is not None else defaults["stroke"]
        width = stroke_width if stroke_width is not None else defaults["stroke_width"]
        return {"color": color, "width": width} if color is not None and width > 0 else None

    @_labelled('Rect()')
    def Rect(
        self,
        x=None,
        y=None,
        w=200,
        h=100,
        fill=None,
        stroke=None,
        stroke_width=None,
        corner_radius=None,
        name=None,
    ) -> Element:
        """Creates a rectangle `w` by `h` slide pixels with its top left at `(x, y)`, or, with no
        position, placed by its parent (centered on the slide at the top level). `w` and `h` may be
        relative to the parent: `rel(0.5)`, or `"fill"` for all of it.

        `fill` and `stroke` are CSS colors, `stroke_width` and `corner_radius` slide pixels. Unset
        values come from the project defaults. `name` gives the element a name.
        """
        _position("Rect()", x, y)
        w = _length("Rect()", "w", w)
        h = _length("Rect()", "h", h)
        checks.optional_color("Rect()", "fill", fill)
        checks.optional_color("Rect()", "stroke", stroke)
        if stroke_width is not None:
            checks.non_negative("Rect()", "stroke_width", stroke_width)
        if corner_radius is not None:
            checks.non_negative("Rect()", "corner_radius", corner_radius)
        checks.name("Rect()", "name", name)
        defaults = self._defaults()
        return self._create(
            "rect",
            x,
            y,
            name,
            w=w,
            h=h,
            fill=fill if fill is not None else defaults["fill"],
            stroke=self._stroke(stroke, stroke_width, defaults),
            corner_radius=corner_radius if corner_radius is not None else defaults["corner_radius"],
        )

    @_labelled('Ellipse()')
    def Ellipse(
        self, x=None, y=None, w=200, h=100, fill=None, stroke=None, stroke_width=None, name=None
    ) -> Element:
        """Creates an ellipse in a box `w` by `h` slide pixels with top left `(x, y)`, or placed by
        its parent when no position is given.

        `fill` and `stroke` are CSS colors and `stroke_width` is in slide pixels.
        """
        _position("Ellipse()", x, y)
        w = _length("Ellipse()", "w", w)
        h = _length("Ellipse()", "h", h)
        checks.optional_color("Ellipse()", "fill", fill)
        checks.optional_color("Ellipse()", "stroke", stroke)
        if stroke_width is not None:
            checks.non_negative("Ellipse()", "stroke_width", stroke_width)
        checks.name("Ellipse()", "name", name)
        defaults = self._defaults()
        return self._create(
            "ellipse",
            x,
            y,
            name,
            w=w,
            h=h,
            fill=fill if fill is not None else defaults["fill"],
            stroke=self._stroke(stroke, stroke_width, defaults),
        )

    @_labelled('Line()')
    @_content_sized
    def Line(self, x=None, y=None, x2=200, y2=0, stroke=None, stroke_width=None, name=None) -> Element:
        """Creates a line from `(x, y)` to `(x2, y2)`, with a `stroke` color and `stroke_width`: a path
        with two corner nodes and no heads. Set `end_head` to turn it into an arrow.

        With no `(x, y)`, the line runs from its own origin to `(x2, y2)` and is placed by its parent.
        """
        _position("Line()", x, y)
        checks.number("Line()", "x2", x2)
        checks.number("Line()", "y2", y2)
        checks.optional_color("Line()", "stroke", stroke)
        checks.optional_positive("Line()", "stroke_width", stroke_width)
        checks.name("Line()", "name", name)
        defaults = self._defaults()
        color = stroke or defaults["stroke"] or defaults["fill"]
        width = stroke_width if stroke_width is not None else (defaults["stroke_width"] or 2)
        ox, oy = (0, 0) if x is None else (x, y)
        shape = {"closed": False, "nodes": [{"x": 0, "y": 0}, {"x": x2 - ox, "y": y2 - oy}]}
        return self._create("path", x, y, name, shape=shape, stroke={"color": color, "width": width})

    @_labelled("Path()")
    @_content_sized
    def Path(
        self, nodes, closed=False, x=None, y=None, fill=None, stroke=None, stroke_width=None, name=None
    ) -> Element:
        """Creates a Bézier path through `nodes`, each a point `(x, y)` for a corner or a `Node`.

        Positions are relative to `(x, y)`, the path's origin on the slide; with no `(x, y)` the path
        is placed by its parent. A `closed` path joins its
        last node to its first, and only a closed path shows its `fill`. Unset style values come from
        the project defaults.
        """
        member = "Path()"
        shape = {"closed": checks.boolean(member, "closed", closed), "nodes": _nodes_json(member, nodes)}
        _position(member, x, y)
        checks.optional_color(member, "fill", fill)
        checks.optional_color(member, "stroke", stroke)
        checks.optional_positive(member, "stroke_width", stroke_width)
        checks.name(member, "name", name)
        defaults = self._defaults()
        stroke_value = self._stroke(stroke, stroke_width, defaults)
        if stroke_value is None and fill is None and not closed:
            # An open path with no outline would be invisible.
            stroke_value = {"color": defaults["fill"], "width": defaults["stroke_width"] or 2}
        return self._create(
            "path",
            x,
            y,
            name,
            shape=shape,
            fill=fill if fill is not None else (defaults["fill"] if closed else None),
            stroke=stroke_value,
        )

    @_labelled("Arrow()")
    @_content_sized
    def Arrow(
        self,
        start,
        end,
        start_head="none",
        end_head="triangle",
        head_size=_DEFAULT_HEAD_SIZE,
        stroke=None,
        stroke_width=None,
        curve=None,
        name=None,
    ) -> Element:
        """Creates an arrow from `start` to `end`: a path with heads whose body stretches between its
        two ends.

        Each end is a point `(x, y)`. Heads are `none`, `triangle`, `chevron`
        or `dot`, `head_size` slide pixels long. `curve` bends the arrow to the left of its direction
        by that fraction of its length (negative bends right).
        """
        member = "Arrow()"
        start = checks.point(member, "start", start)
        end = checks.point(member, "end", end)
        checks.choice(member, "start_head", start_head, HEAD_STYLES)
        checks.choice(member, "end_head", end_head, HEAD_STYLES)
        checks.positive(member, "head_size", head_size)
        checks.optional_color(member, "stroke", stroke)
        checks.optional_positive(member, "stroke_width", stroke_width)
        checks.optional_number(member, "curve", curve)
        checks.name(member, "name", name)
        defaults = self._defaults()
        color = stroke or defaults["stroke"] or defaults["fill"]
        width = stroke_width if stroke_width is not None else (defaults["stroke_width"] or 2)
        start_point = start if _is_point(start) else (0, 0)
        end_point = end if _is_point(end) else start_point
        element = self._create(
            "path",
            start_point[0],
            start_point[1],
            name,
            end=[end_point[0], end_point[1]],
            shape=_curved_body(curve),
            stroke={"color": color, "width": width},
            start_head=_head_json((start_head, head_size)),
            end_head=_head_json((end_head, head_size)),
        )
        return element

    @_labelled('Text()')
    @_content_sized
    def Text(self, markup, x=None, y=None, name=None) -> Element:
        """Creates a text element from `markup` with its top left at `(x, y)`, or, with no position,
        placed by its parent (centered on the slide at the top level).

        Markup is plain words plus `<text color='red' size='60' font='…' weight='bold' italic='true'>…</text>`
        spans and `«name:…»` tags. Break lines with newlines.
        """
        checks.text("Text()", "markup", markup)
        _position("Text()", x, y)
        checks.name("Text()", "name", name)
        return self._create("text", x, y, name, markup=markup)

    @_labelled('Code()')
    @_content_sized
    def Code(
        self, source, language="text", x=None, y=None, theme=None, font=None, size=None, name=None
    ) -> Element:
        """Creates a highlighted code element at `(x, y)`, or placed by its parent when no position
        is given.

        `language` picks the highlighting (`text` for none). `theme`, `font` and `size` override the
        project defaults. Mark parts with `«name:…»` tags to point at them later.
        """
        checks.text("Code()", "source", source)
        checks.text("Code()", "language", language)
        _position("Code()", x, y)
        checks.optional_text("Code()", "theme", theme)
        checks.optional_text("Code()", "font", font)
        checks.optional_positive("Code()", "size", size)
        checks.name("Code()", "name", name)
        return self._create(
            "code", x, y, name, source=source, language=language, theme=theme, font=font, size=size
        )

    @_labelled('Image()')
    def Image(self, path, x=None, y=None, w=None, h=None, name=None) -> Element:
        """Places an image file at `(x, y)`, or where its parent places it when no position is given:
        PNG, SVG or Krita (`.kra`).

        `path` is relative to the project folder or absolute. With neither `w` nor `h` the image keeps
        its own size. With one of them it keeps its aspect ratio. The image reloads when the file changes.
        """
        if not isinstance(path, (str, __import__("os").PathLike)):
            raise checks.wrong_type("Image()", "path", "a file path", path)
        _position("Image()", x, y)
        w = _optional_length("Image()", "w", w)
        h = _optional_length("Image()", "h", h)
        checks.name("Image()", "name", name)
        return self._create("image", x, y, name, path=str(path), w=w, h=h)

    @_labelled('Drawing()')
    def Drawing(self, name=None, w=400, h=300, x=None, y=None, open=True) -> Element:
        """Creates an empty drawing named `name`, saved as assets/<name>.kra,
        `w` by `h` slide units and centered unless `x` and `y` are given, and
        opens it in Krita unless `open` is false."""
        checks.name("Drawing()", "name", name)
        checks.positive("Drawing()", "w", w)
        checks.positive("Drawing()", "h", h)
        checks.optional_number("Drawing()", "x", x)
        checks.optional_number("Drawing()", "y", y)
        checks.boolean("Drawing()", "open", open)
        path, width, height, cx, cy = self._ctx.doc.create_drawing(self._id, name, float(w), float(h))
        element = self.Image(
            path, cx if x is None else x, cy if y is None else y, width, height, name
        )
        if open:
            element.edit()
        return element

    def _make_group(
        self, member, elements, direction, align, gap, reserve, w, h, padding, x, y, name
    ) -> Element:
        elements = _flatten_checked(member, elements)
        if direction is not None:
            checks.choice(member, "direction", direction, RUNS)
        pair = None if align is None else _align_value(member, "align", align)
        checks.non_negative(member, "gap", gap)
        checks.boolean(member, "reserve", reserve)
        w = _optional_length(member, "w", w)
        h = _optional_length(member, "h", h)
        checks.non_negative(member, "padding", padding)
        position = _position(member, x, y)
        checks.name(member, "name", name)
        fields = {"direction": direction, "align": pair, "w": w, "h": h}
        if gap:
            fields["gap"] = gap
        if not reserve:
            fields["reserve"] = False
        if padding:
            fields["padding"] = padding
        fields = {key: value for key, value in fields.items() if value is not None}
        automatic = all(_is_auto(e._data()) for e in elements)
        if direction is None and elements and position is None and not automatic:
            # Grouping elements that already have places: the group sits at the origin, so
            # nothing moves (R-10).
            group = _group(self._ctx, self._id, elements, name)
            if fields:
                group._write(**fields)
            return group
        nested = any(e.parent is not None for e in elements)
        if direction is not None and elements and position is None and (nested or not automatic):
            return self._wrap(member, elements, fields, name)
        if position is None and not automatic:
            # A row or column of placed elements starts where they do.
            boxes = [e._box() for e in elements]
            position = (min(b[0] for b in boxes), min(b[1] for b in boxes))
        group = self._create(
            "group", *(position or (None, None)), name,
            **({} if direction is not None else {"scale_x": 1, "scale_y": 1, "rotation": 0, "opacity": 1}),
            **fields,
        )
        for element in elements:
            if direction is not None:
                group.add(element)
            else:
                self._ctx.doc.reparent(self._id, element._id, group._id, None)
                self._ctx.touch(self._id, element._id, "moved")
        return group

    def _wrap(self, member, elements, fields, name) -> Element:
        """A row or column of elements that already have places or parents. In a common parent it
        is made there: in a row or column at the first element's slot, elsewhere above the topmost
        one, starting where the elements do. Elements with different parents are taken out of
        them into a row or column at the scene's top level, starting where they were.
        """
        doc, scene = self._ctx.doc, self._id
        places = [doc.locate(scene, e._id) for e in elements]
        parents = {parent for parent, _ in places}
        parent, index, in_run = None, None, False
        if len(parents) == 1:
            parent = parents.pop()
            in_run = (
                parent is not None
                and _shown_kind(json.loads(doc.element_json(scene, parent))) in RUNS
            )
            # A row or column keeps the slot order; a free parent keeps the painting order.
            index = min(i for _, i in places) if in_run else max(i for _, i in places) + 1
        boxes = [e._box() for e in elements]
        left, top = min(b[0] for b in boxes), min(b[1] for b in boxes)
        body = json.dumps({"kind": "group", "x": 0, "y": 0, **fields})
        group = Element(self._ctx, scene, doc.insert(scene, body, name, parent, index))
        self._ctx.created.add((scene, group._id))
        self._ctx.counts["created"] += 1
        for element in elements:
            group.add(element)
        if not in_run:
            # Starts where the elements did, whatever the parent's own place on the slide.
            x, y, _, _ = group._box()
            if (x, y) != (left, top):
                group.move(left - x, top - y)
        return group

    @_labelled('Component()')
    def Component(self, generator, x=None, y=None, w=300, h=200, name=None, **params) -> Element:
        """Places a programmable component: an element whose children the generator `generator`
        (a function registered with `@ff2.component`, or its name) builds from `params` and a
        box `w` by `h` slide pixels. Parameters you leave out take their defaults.

        The children are stored with the component, so it renders without Python. They change
        only when the parameters or the size do: `s.params.gap = 24`, `s.size = (400, 300)`.
        """
        if components.generating():
            raise RuntimeError(components.NESTED_MESSAGE)
        _position("Component()", x, y)
        w = _length("Component()", "w", w)
        h = _length("Component()", "h", h)
        checks.name("Component()", "name", name)
        found = generator if isinstance(generator, str) else getattr(generator, "__ff2_component__", None)
        registered = components.REGISTRY.get(found) if found else None
        if registered is None:
            raise LookupError(
                f"no component generator named {found or generator!r}; "
                "register one with @ff2.component"
            )
        unknown = sorted(set(params) - {p.name for p in registered.params})
        if unknown:
            raise TypeError(f"{found} has no parameter {unknown[0]!r}")
        stored = [
            _param_json(found, p.name, p.type, params.get(p.name, p.default), p.range)
            for p in registered.params
        ]
        return self._create("component", x, y, name, generator=found, w=w, h=h, params=stored)

    @_labelled('Group()')
    def Group(
        self, *elements, direction=None, align=None, gap=0, reserve=True, w=None, h=None,
        padding=0, x=None, y=None, name=None,
    ) -> Element:
        """Puts elements (or collections) into a new group, which moves, scales and fades them
        together. With `direction` (`row` or `column`) it lays them out; `Row()` and `Column()` say
        that shorter.

        `align` places the content inside the group, as fractions `(fx, fy)`, centered by default:
        children without a position of their own go there. `gap` is the space between the children
        of a row or column, and `reserve` keeps room for children outside their lifetime.

        With no `(x, y)`, a group of new elements is placed by its parent (centered on the slide at
        the top level), while grouping elements that already have places moves none of them.
        """
        return self._make_group(
            "Group()", elements, direction, align, gap, reserve, w, h, padding, x, y, name
        )

    @_labelled('Row()')
    def Row(
        self, *elements, align=None, gap=0, reserve=True, w=None, h=None, padding=0, x=None,
        y=None, name=None,
    ) -> Element:
        """Lays elements out in a row, left to right: `Group(..., direction="row")`. With no
        `(x, y)` it is centered in its parent, or on the slide.
        """
        return self._make_group(
            "Row()", elements, "row", align, gap, reserve, w, h, padding, x, y, name
        )

    @_labelled('Column()')
    def Column(
        self, *elements, align=None, gap=0, reserve=True, w=None, h=None, padding=0, x=None,
        y=None, name=None,
    ) -> Element:
        """Lays elements out in a column, top to bottom: `Group(..., direction="column")`. With no
        `(x, y)` it is centered in its parent, or on the slide. `Col()` is the same.
        """
        return self._make_group(
            "Column()", elements, "column", align, gap, reserve, w, h, padding, x, y, name
        )

    Col = Column

    @_labelled('grid()')
    def grid(
        self, source, cols, rows=1, gap=0, at=None, cell=None, order="rows", by="position",
        group=None,
    ) -> Collection:
        """Arranges elements in a grid of `cols` columns and `rows` rows, with `gap` pixels between
        cells (a number, or `(gx, gy)`), the first cell's top left at `at`.

        With one element as `source`, it is copied into every cell (the template first; `at` is
        `(0, 0)` unless given). With a collection, its elements are arranged in place, in reading
        order (`by="position"`) or by ID (`by="id"`), from their current top left; rows grow when
        there are more elements than cells. `cell=(w, h)` sets the cell size, the largest
        element's by default. `order="columns"` fills down the columns first. `group=True`, or a
        name, puts the result in a new group named `gridN`. Positions are ordinary values, so to
        change the grid, undo and run it again. Returns the cells in order.
        """
        member = "grid()"
        if not isinstance(source, (Element, Collection)):
            raise checks.wrong_type(member, "source", "an element or a collection", source)
        checks.integer(member, "cols", cols)
        checks.integer(member, "rows", rows)
        if cols < 1:
            raise checks.wrong_value(member, "cols", "1 or more", cols)
        if rows < 1:
            raise checks.wrong_value(member, "rows", "1 or more", rows)
        if isinstance(gap, (tuple, list)):
            gap = checks.point(member, "gap", gap)
            if gap[0] < 0 or gap[1] < 0:
                raise checks.wrong_value(member, "gap", "0 or more", gap)
        else:
            gap = checks.non_negative(member, "gap", gap)
            gap = (gap, gap)
        if at is not None:
            checks.point(member, "at", at)
        if cell is not None:
            cell = checks.point(member, "cell", cell)
            if cell[0] <= 0 or cell[1] <= 0:
                raise checks.wrong_value(member, "cell", "positive sizes", cell)
        checks.choice(member, "order", order, ("rows", "columns"))
        checks.choice(member, "by", by, ("position", "id"))
        if group is not None and group is not True and not (
            isinstance(group, str) and group.isidentifier()
        ):
            raise checks.wrong_value(member, "group", "True or a name", group)
        if isinstance(source, Element):
            cells = _grid(self._ctx, source, cols, rows, gap, at or (0, 0), cell, order)
        else:
            cells = _arrange(source._elements, cols, rows, gap, at, cell, order, by, member)
        if group is not None and cells:
            name = group if isinstance(group, str) else _free_name(self._ctx, self._id, "grid")
            _group(self._ctx, self._id, list(cells), name)
        return cells

    def open(self) -> None:
        """Shows this scene in the editor when the command finishes."""
        self._ctx.doc.scene_name(self._id)
        self._ctx.open_scene = self._id

    @_labelled('duplicate()')
    def duplicate(self, name=None, history=False) -> "SceneRef":
        """Copies the scene after itself, under `name` or a generated one. With `history=True` the copy
        also gets this scene's console history. Returns the copy.
        """
        checks.optional_text("duplicate()", "name", name)
        checks.boolean("duplicate()", "history", history)
        scene = self._ctx.doc.duplicate_scene(self._id, name, history)
        self._ctx.counts["duplicated scene"] += 1
        return SceneRef(self._ctx, scene)

    @_labelled('move_to()')
    def move_to(self, index: int) -> None:
        """Moves the scene to position `index` in the scene list, counted from 0."""
        checks.index("move_to()", "index", index, len(self._ctx.doc.scene_ids()))
        self._ctx.doc.move_scene(self._id, index)
        self._ctx.counts["moved scene"] += 1

    def delete(self) -> None:
        """Deletes the scene."""
        self._ctx.doc.delete_scene(self._id)
        self._ctx.counts["deleted scene"] += 1

    def __eq__(self, other) -> bool:
        return isinstance(other, SceneRef) and self._id == other._id

    def __hash__(self) -> int:
        return hash(self._id)

    def __repr__(self) -> str:
        return f"<scene {self.name}>"


class Scenes:
    """The project's scenes, by position or by name."""

    __slots__ = ("_ctx",)

    def __init__(self, ctx: Context):
        self._ctx = ctx

    def _refs(self) -> list[SceneRef]:
        return [SceneRef(self._ctx, s) for s in self._ctx.doc.scene_ids()]

    def __len__(self) -> int:
        return len(self._refs())

    def __iter__(self):
        return iter(self._refs())

    def __getitem__(self, key):
        refs = self._refs()
        if isinstance(key, str):
            for scene in refs:
                if scene.name == key:
                    return scene
            raise checks.wrong_value("scenes[]", "key", "a scene position or name", key)
        return refs[checks.index("scenes[]", "key", key, len(refs))]

    def __repr__(self) -> str:
        return repr(self._refs())


# ---- variables (feature 017) -------------------------------------------------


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


class Constants:
    """The project's constants from project.toml; read-only."""

    __slots__ = ("_ctx",)

    def __init__(self, ctx):
        self._ctx = ctx

    def _all(self) -> dict:
        return {n: _from_variable_json(v) for n, v in self._ctx.doc.constants()}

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


class Project:
    """The open project, as `project`."""
    __slots__ = ("_ctx",)

    def __init__(self, ctx: Context):
        self._ctx = ctx

    @property
    def constants(self) -> Constants:
        """The project's `[constants]` from project.toml, read-only."""
        return Constants(self._ctx)

    @property
    def scenes(self) -> Scenes:
        """The project's scenes, in order, by position or name."""
        return Scenes(self._ctx)

    @property
    def resolution(self) -> tuple[int, int]:
        """The slide size in pixels, such as `(1920, 1080)`. Every scene shares it."""
        return tuple(self._ctx.doc.resolution())

    @property
    def background(self) -> str:
        """The default background color of every scene, such as `"#14151fff"`, kept in project.toml.
        Set a CSS color such as `"white"`. A scene can override it with `scene.background`.
        """
        return json.loads(self._ctx.doc.defaults_json())["background"]

    @background.setter
    @_labelled('project.background')
    def background(self, value) -> None:
        checks.color("project.background", None, value)
        before = self.background
        self._ctx.doc.set_project_background(value)
        if self.background != before:
            self._ctx.counts["changed setting"] += 1

    @property
    def editors(self) -> dict:
        """The program for each file extension the project sets. Others use the defaults."""
        return {
            extension: program[0] if len(program) == 1 else program
            for extension, program in json.loads(self._ctx.doc.editors()).items()
        }

    @editors.setter
    @_labelled("project.editors")
    def editors(self, value: dict) -> None:
        if not isinstance(value, dict):
            raise checks.wrong_type(
                "project.editors", None, "a dict of extension to program, such as {'svg': 'inkscape'}", value
            )
        before = self._ctx.doc.editors()
        self._ctx.doc.set_editors(json.dumps(value))
        if self._ctx.doc.editors() != before:
            self._ctx.counts["changed setting"] += 1

    def edit(self) -> None:
        """Opens project.toml in the editor's settings editor once the command has finished. Saved
        changes apply at once and undo in one step; settings that are not valid are not saved.
        """
        self._ctx.request = "edit_settings"

    def edit_prologue(self) -> None:
        """Opens prologue.py in the editor once the command has finished. "Save and run" writes it
        and runs it again in the console, without asking to trust it: you wrote it there.
        """
        self._ctx.request = "edit_prologue"

    @_labelled("project.add_scene()")
    def add_scene(self, name=None) -> SceneRef:
        """Adds an empty scene after the current one, under `name` or a generated one, and returns it."""
        checks.optional_text("project.add_scene()", "name", name)
        scene = self._ctx.doc.add_scene(self._ctx.doc.current_scene(), name)
        self._ctx.counts["added scene"] += 1
        return SceneRef(self._ctx, scene)

    def __repr__(self) -> str:
        return f"<project with {len(self.scenes)} scenes>"


class Slide(_Boxed):
    """The slide itself, usable as a reference."""

    __slots__ = ("_ctx",)

    def __init__(self, ctx: Context):
        self._ctx = ctx

    @property
    def vars(self) -> Vars:
        """The slide's variables, such as `slide.vars.title = "Intro"`."""
        return Vars(self._ctx, self._ctx.doc.current_scene(), None)

    @property
    def ref(self) -> Expr:
        """The slide as a reference for expressions, such as `slide.ref.w`."""
        return Expr("slide", 9, (self._ctx, self._ctx.doc.current_scene()))

    def _box(self):
        w, h = self._ctx.doc.resolution()
        return (0, 0, w, h)

    def _label(self) -> str:
        return "slide"

    def __repr__(self) -> str:
        return "<slide>"


def _cue_function(ctx: Context):
    def cue(name=None) -> None:
        """Adds a cue at the playhead, optionally named.

        On a static segment it adds a new empty segment after the playhead. Inside an animated
        segment it splits that segment at the playhead.
        """
        checks.optional_text("cue()", "name", name)
        try:
            ctx.doc.add_cue(name)
        except ValueError as error:
            raise ValueError(f"cue(): name {error}") from None
        ctx.counts["added cue"] += 1

    return cue


def bindings(ctx: Context) -> dict:
    """The names every command starts with, for the current scene."""
    current = ctx.doc.current_scene()
    scene = SceneRef(ctx, current)
    names = {
        "scene": scene,
        "sel": Collection((Element(ctx, current, e) for e in ctx.doc.selection()), ctx),
        "project": Project(ctx),
        "slide": Slide(ctx),
        "playhead": Playhead(ctx),
        "cue": _cue_function(ctx),
        "paste": _paste_function(ctx),
        "grid": scene.grid,
        "Node": Node,
        "Collection": Collection,
        "expr": expr,
        "ff2": ff2,
        "fill": fill,
        "rel": rel,
    }
    for constructor in (
        "Rect", "Ellipse", "Line", "Arrow", "Path", "Text", "Code", "Image", "Drawing", "Group",
        "Row", "Column", "Col", "Component",
    ):
        names[constructor] = getattr(scene, constructor)
    return names


def element_names(ctx: Context) -> dict:
    """The elements of the current scene by name, for the names that belong to one element. Used
    where a plain mapping is needed, as in the preview; the console looks names up as it runs
    (`runtime.ConsoleGlobals`)."""
    current = ctx.doc.current_scene()
    seen: dict[str, list[str]] = {}
    for element, name in ((e, n) for n, e in ctx.doc.element_names(current)):
        seen.setdefault(name, []).append(element)
    return {
        name: Element(ctx, current, ids[0]) for name, ids in seen.items() if len(ids) == 1
    }


def _bindable(name: str, *keys: str) -> None:
    """Lets a setter of `Element` take an expression, and releases an expression that a plain
    value replaces."""
    original = Element.__dict__[name]
    keys = keys or (name,)
    label = _element_label(name, False)

    @_labelled(label)
    def setter(self, value):
        if isinstance(value, str) and value == "fill" and name in ("w", "h"):
            value = fill
        if isinstance(value, Expr):
            for key in keys:
                self._bind(key, value)
            return
        for key in keys:
            self._release(key)
        original.fset(self, value)

    setattr(Element, name, property(original.fget, setter, doc=original.__doc__))


for _name, _keys in (
    ("end", ()), ("x", ()), ("y", ()), ("w", ()), ("h", ()), ("rotation", ()), ("opacity", ()),
    ("fill", ()), ("gap", ()), ("padding", ()), ("scale", ("scale_x", "scale_y")),
    ("pivot", ()),
):
    _bindable(_name, *_keys)


_ORIGIN_NAMES = {
    "center": (0.5, 0.5),
    "top_left": (0, 0),
    "top_center": (0.5, 0),
    "top_right": (1, 0),
    "left_center": (0, 0.5),
    "right_center": (1, 0.5),
    "bottom_left": (0, 1),
    "bottom_center": (0.5, 1),
    "bottom_right": (1, 1),
}


def _origin_get(self):
    """The point of the element's box that `x`, `y` and `pos` place, as fractions `(fx, fy)`: `(0, 0)`
    is the top left, `(0.5, 0.5)` the center and `(1, 1)` the bottom right. An open path may also
    have `"start"`, its first node. Assign fractions or a name (`"center"`, `"top_right"`, …).
    """
    origin = self._data().get("origin")
    if origin is None:
        return (0, 0)
    return origin if isinstance(origin, str) else (_number(origin[0]), _number(origin[1]))


@_labelled(_element_label("origin", False))
def _origin_set(self, value):
    member = f"{self._id}.origin"
    if isinstance(value, str):
        if value == "start":
            fractions = "start"
        elif value in _ORIGIN_NAMES:
            fractions = list(_ORIGIN_NAMES[value])
        else:
            raise checks.wrong_value(member, None, 'a pair of fractions or a name such as "center"', value)
    else:
        fx, fy = checks.pair(member, None, value, 'a pair of fractions or a name such as "center"')
        fractions = [fx, fy]
    self._ctx.doc.set_transform(self._scene, self._id, json.dumps({"origin": fractions}))
    self._ctx.touch(self._scene, self._id, "changed")


Element.origin = property(_origin_get, _origin_set, doc=_origin_get.__doc__)


def _anchor_setter(name: str):
    """`label.top = box.ref.bottom + 10` makes `top` the origin's edge and binds `y`; a corner or
    the center binds `pos`. A plain number or point places that part of the box there."""
    edges = {
        "left": ("x", 0), "center_x": ("x", 0.5), "right": ("x", 1),
        "top": ("y", 0), "center_y": ("y", 0.5), "bottom": ("y", 1),
    }
    getter = _BOX_EDGES.get(name)

    def setter(self, value):
        if name in edges:
            axis, fraction = edges[name]
            fx, fy = _origin_get(self)
            if isinstance(fx, str):
                raise ValueError(f"{self._id}.{name}: the origin is the start of a path")
            self.origin = (fraction, fy) if axis == "x" else (fx, fraction)
            setattr(self, axis, value)
        else:
            self.origin = _ORIGIN_NAMES[name]
            self.pos = value

    setter.__name__ = name
    if getter is not None:
        reader = property(lambda self: getattr(_Boxed, name).fget(self)).fget
    else:
        reader = getattr(_Boxed, name).fget
    return property(reader, _labelled(_element_label(name, False))(setter),
                    doc=getattr(_Boxed, name).__doc__)


for _name in (*_BOX_EDGES, *_ORIGIN_NAMES):
    setattr(Element, _name, _anchor_setter(_name))
