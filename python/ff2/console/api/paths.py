"""The nodes of a path."""

from __future__ import annotations

import json

from .. import checks

from ._common import _number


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


_LATE: dict[str, tuple[str, ...]] = {}
