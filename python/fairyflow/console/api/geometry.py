"""Points and the box members (`left`, `center`, `top_right`, …) shared by elements."""

from __future__ import annotations

from .. import checks

from ._common import _number


class Point:
    """A point `(x, y)` in slide pixels. It unpacks (`x, y = p`), equals a tuple of the same numbers,
    and adds, subtracts and scales like a vector: `box.top_right + (8, -8)`, `2 * p`.
    """

    __slots__ = {"x": "The horizontal position, in slide pixels.", "y": "The vertical position, in slide pixels; it grows downward."}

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


_LATE: dict[str, tuple[str, ...]] = {}
