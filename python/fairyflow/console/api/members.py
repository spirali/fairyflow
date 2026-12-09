"""The members of an element, by what they concern (mixed into `Element`)."""

from __future__ import annotations

import json
import re
import typing

from .. import checks, components
from ..expr import Expr
from fairyflow import _native

from ._common import _CLIP_PARTS, _NO_HEAD, _TRANSFORM_DEFAULTS, _element_label, _is_point, _labelled, _number
from ._fields import _BINDABLE, _MEMBERS, _align_value, _check_head, _dash_lengths, _length, _shown_kind, _stored_length
from .geometry import Point
from .params import Outputs, Param, Params, Ports, _param_json, _type_text
from .paths import NodeList, _nodes_json

if typing.TYPE_CHECKING:  # what `_LATE` hands over at run time, and names only annotations use
    from .scene import SceneRef
    from .timeline import _EASES, _KEYABLE, _segment_position


# The stored properties behind a name that sets several at once.
_PARTS = {
    "scale": ("scale_x", "scale_y"),
    "align": ("align_x", "align_y"),
    "clip": _CLIP_PARTS,
}


WIPE_DIRECTIONS = ("right", "left", "down", "up", "center-x", "center-y", "center")
_EASINGS = ("linear", "ease-in", "ease-out", "ease-in-out", "step", "ease_in", "ease_out", "ease_in_out")


def _wipe_form(member: str, value, argument=None):
    """`None`, or `(direction, milliseconds)` from a direction or `(direction, seconds)`."""
    if value is None:
        return None
    direction, seconds = value if isinstance(value, (tuple, list)) else (value, 0.3)
    if isinstance(value, (tuple, list)) and len(value) != 2:
        raise checks.wrong_type(member, argument, "a direction or (direction, seconds)", value)
    checks.choice(member, argument, direction, WIPE_DIRECTIONS)
    checks.non_negative(member, argument, seconds)
    return direction, round(seconds * 1000)


class _PathMembers:
    __slots__ = ()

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
        x, y, _, h = self.tag(tag)._box()
        middle = y + h / 2
        start = (self._box()[0] - 200, middle)
        arrow = SceneRef(self._ctx, self._scene).Arrow(start, (x, middle))
        # The end follows the tag.
        arrow.end = self.ref.tag(tag).left_center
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
        # A plain point replaces whatever the start was attached to.
        self._release_position()
        sx, sy = self._ctx.doc.arrow_points(self._scene, self._id)[0]
        if "end" in data:
            # The end stays where it is: only the start moves, and the body follows.
            end = self._ctx.doc.arrow_points(self._scene, self._id)[1]
            self.place(*self._ctx.doc.slide_to_parent(self._scene, self._id, *value))
            nx, ny = self._ctx.doc.arrow_points(self._scene, self._id)[0]
            self._ctx.doc.move_by(self._scene, [self._id], value[0] - nx, value[1] - ny)
            self._set_end_point(end)
        else:
            self._ctx.doc.move_by(self._scene, [self._id], value[0] - sx, value[1] - sy)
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
        self._data_of(("path",), member)
        if isinstance(value, (tuple, list)):
            style, size = value
            self._write(**{member: style, f"{member}_size": size})
        else:
            # A style alone keeps the size.
            self._write(**{member: value})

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
            # A plain number replaces whatever the end was attached to.
            for key in ("end", "end_x", "end_y"):
                self._release(key)
            self._set_end_point(target)
            return
        nodes = self.nodes
        nodes[len(nodes) - 1].move(target[0] - ex, target[1] - ey)


class _ComponentMembers:
    __slots__ = ()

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
    def outputs(self) -> Outputs:
        """The values the generator reported, at the playhead: `s.outputs.theta`. Read-only."""
        self._component_data()
        return Outputs(self)

    @property
    def generator(self) -> str:
        """The name of the generator that builds this component's children."""
        return self._component_data()["generator"]

    @property
    def stale(self) -> str | None:
        """Why the editor marks this component stale: `"code changed"` when its generator's
        current code makes other children than the stored ones, `"not pure"` when two runs with
        the same inputs differed, `"failed"` when the generator failed; else `None`."""
        self._component_data()
        return self._ctx.doc.stale_reason(self._scene, self._id)

    def regenerate(self, force: bool = False) -> None:
        """Runs the generator again with the current code and stores what it makes, as one undo
        step. With `force=True` it goes ahead even when that removes children that arrows or
        expressions refer to."""
        data = self._component_data()
        if not components.REGISTRY.has(data["generator"]):
            label = data.get("name") or self._id
            raise RuntimeError(
                f"generator '{data['generator']}' is not registered; the parameters and size of "
                f"{label} are locked"
            )
        if force:
            self._ctx.doc.allow_break()
        self._ctx.doc.regenerate(self._scene, self._id)
        self._ctx.touch(self._scene, self._id, "regenerated")

    def _set_params(self, values: dict, force: bool = False) -> None:
        data = self._component_data()
        registered = components.REGISTRY.get(data["generator"])
        specs = {p.name: p for p in registered.params} if registered else {}
        current = {s["name"]: s for s in data["params"]}
        doc = self._ctx.doc
        if force:
            doc.allow_break()
        changed, keyed = [], False
        for name, value in values.items():
            if name not in current:
                raise AttributeError(f"{data['generator']} has no parameter {name!r}")
            if isinstance(value, Param):
                value = value.value
            type_ = _type_text(current[name]["type"])
            range_ = specs[name].range if name in specs else None
            checked = _param_json(
                data["generator"], name, type_, value, range_, current[name].get("choices", ())
            )
            # Like a property: recording, or a parameter with keys, keys it at the playhead. A
            # list parameter is set as a whole, and a bound one is replaced by the value.
            if not type_.startswith("list:") and doc.edit_param(
                self._scene, self._id, name, json.dumps(checked["value"])
            ):
                keyed = True
                continue
            if "carry" in current[name]:
                checked["carry"] = current[name]["carry"]
            changed.append(checked)
        if keyed:
            self._ctx.touch(self._scene, self._id, "keyed")
            data = self._component_data()
        replaced = {p["name"]: p for p in changed}
        updated = [replaced.get(s["name"], s) for s in data["params"]]
        if updated == data["params"]:
            return
        self._ctx.doc.set_fields(self._scene, self._id, json.dumps({"params": updated}))
        self._ctx.touch(self._scene, self._id, "changed")


class _TransformMembers:
    __slots__ = ()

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
        self._release_position()
        self.place(x, y)

    def _release_position(self) -> None:
        """Before a plain point replaces the position: drops an expression on an axis or on both."""
        self._release("x")
        self._release("y")
        if self._ctx.doc.definition(self._scene, self._id, "pos")[0] == "expr":
            self._ctx.doc.unbind(self._scene, self._id, "pos")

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

    def _set_box(self, w, h) -> None:
        self._write(w=_length(f"{self._id}.w", None, w), h=_length(f"{self._id}.h", None, h))

    def _set_size(self, key: str, index: int, value) -> None:
        data = self._data()
        kind = data["kind"]
        spec = _MEMBERS[key]
        if kind not in spec["kinds"]:
            raise AttributeError(f"a {kind}'s size comes from its content")
        if value is None:
            # Only the kinds the member table lists can be automatic: an image follows the other
            # side and its proportions, a group sizes to its content.
            if kind not in spec["automatic"]:
                _native.automatic_size(key, kind)
            self._write(**{key: None})
            return
        if isinstance(value, dict) and kind == "component":
            raise checks.wrong_type(f"{self._id}.{key}", None, "a positive number", value)
        if isinstance(value, dict) or isinstance(data.get(key), dict):
            # Relative lengths are stored as given, as is any length replacing one.
            self._write(**{key: value})
            return
        # The stored size is local, and the element or a group above may scale it. Turning an
        # element does not change its sides, so the scale comes from the transform, not the box.
        scale = self._ctx.doc.size_scale(self._scene, self._id)[index - 2]
        local = value / (scale or 1)
        if self._ctx.doc.is_animated(self._scene, self._id, [key]):
            # Recording, or the size already has keys: a key at the playhead (feature 024).
            self._edit(**{key: local})
        else:
            self._write(**{key: local})

    @property
    def w(self):
        """The width of the element's box in slide pixels. Rectangles, ellipses and images can be
        resized by setting it, and a group given a fixed width (`None` sizes it to its content
        again). The size of all of these, and of components, is animatable with `key()`. An
        image's `None` makes it automatic. Other kinds take their size from their content.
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
        # Fading and clipping change what shows, not where the element turns or scales about.
        leaves_pivot = set(changes) <= {"opacity", *_CLIP_PARTS}
        if self._ctx.doc.is_animated(self._scene, self._id, list(changes)):
            pivot = {} if leaves_pivot else self._hold_pivot(data)
            if pivot:
                self._ctx.doc.set_transform(self._scene, self._id, json.dumps(pivot))
            self._edit(**changes)
            return
        merged = {**_TRANSFORM_DEFAULTS, **data, **changes}
        if set(changes) <= set(_CLIP_PARTS):
            pass
        elif (merged["scale_x"], merged["scale_y"], merged["rotation"]) == (1, 1, 0):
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
    def clip(self):
        """How much of each side is cut away, as `(left, top, right, bottom)` fractions from 0 to 1
        of the element's drawn area (stroke and arrow heads included; for a group, of its
        children). A side at 0 is not cut. Set a 4-tuple, one number for all four sides, or `None`
        for no clip. Animatable with `key()`, which also takes `clip=`; see `wipe_in` and `reveal`.
        """
        return tuple(_number(self._value_of(part)) for part in _CLIP_PARTS)

    @clip.setter
    @_labelled(_element_label("clip", False))
    def clip(self, value):
        member = f"{self._id}.clip"
        if value is None:
            sides = (0, 0, 0, 0)
        elif isinstance(value, (tuple, list)):
            if len(value) != 4:
                raise checks.wrong_type(member, None, "a number, None or (left, top, right, bottom)", value)
            sides = tuple(value)
        elif checks.is_number(value):
            sides = (value,) * 4
        else:
            raise checks.wrong_type(member, None, "a number, None or (left, top, right, bottom)", value)
        for part, side in zip(_CLIP_PARTS, sides):
            checks.fraction(member, part.removeprefix("clip_"), side)
        self._write_transform(**dict(zip(_CLIP_PARTS, sides)))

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


class _LifetimeMembers:
    __slots__ = ()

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

    def _wipe(self, side: str):
        kind, direction, ms = self._ctx.doc.wipe(self._scene, self._id, side)
        if kind == "none":
            return None
        if kind == "custom":
            return "custom"
        return direction, _number(ms / 1000)

    def _set_wipe(self, side: str, value) -> None:
        member = f"{self._id}.wipe_{side}"
        wipe = _wipe_form(member, value)
        direction, ms = wipe if wipe else (None, 0)
        try:
            self._ctx.doc.set_wipe(self._scene, self._id, side, direction, ms)
        except ValueError as error:
            raise ValueError(f"{member}: {error}") from None
        self._ctx.touch(self._scene, self._id, "changed")

    @property
    def wipe_in(self):
        """How the element is wiped in when it is born, as `(direction, seconds)`, or `None`.
        `"custom"` when its clip is animated another way at that point.

        Directions are `"right"`, `"left"`, `"down"`, `"up"`, `"center-x"`, `"center-y"` and
        `"center"`: the way the moving edge travels, so a wipe in to the right reveals the element
        from its left edge. Set `(direction, seconds)`, a direction alone (0.3 seconds), or `None`.
        It writes ordinary clip keys at the start of the segment the element is born in; `None`
        removes only those. A fade in can be used with it.
        """
        return self._wipe("in")

    @wipe_in.setter
    @_labelled(_element_label("wipe_in", False))
    def wipe_in(self, value) -> None:
        self._set_wipe("in", value)

    @property
    def wipe_out(self):
        """How the element is wiped out before it dies, as `(direction, seconds)`, or `None`.
        `"custom"` when its clip is animated another way at that point.

        A wipe out to the right hides the element from its left edge. It writes clip keys that
        end at the end of the segment the element dies in (the last one if it never dies), at the
        segment's length without them, so a wipe on an empty segment makes it that long. Takes the
        forms of `wipe_in`.
        """
        return self._wipe("out")

    @wipe_out.setter
    @_labelled(_element_label("wipe_out", False))
    def wipe_out(self, value) -> None:
        self._set_wipe("out", value)

    def _reveal(self, show: bool, direction, duration, at, ease) -> None:
        member = f"{self._id}.{'reveal' if show else 'hide'}()"
        checks.choice(member, "direction", direction, WIPE_DIRECTIONS)
        checks.non_negative(member, "duration", duration)
        if at is not None:
            checks.non_negative(member, "at", at)
        if ease is not None:
            checks.choice(member, "ease", ease, _EASINGS)
        at_ms = None if at is None else at * 1000
        self._ctx.doc.reveal(self._scene, self._id, direction, round(duration * 1000), show, at_ms, ease)
        self._ctx.touch(self._scene, self._id, "changed")

    @_labelled(_element_label("reveal", True))
    def reveal(self, direction="right", duration=0.3, at=None, ease=None) -> None:
        """Reveals the element along `direction` over `duration` seconds from `at` seconds into the
        playhead's segment (the playhead's time by default).

        It writes clip keys so the element is hidden before `at` and whole from `at + duration`.
        Other keys stay. `ease` defaults to the project's transition easing. See `wipe_in`
        for the directions.
        """
        self._reveal(True, direction, duration, at, ease)

    @_labelled(_element_label("hide", True))
    def hide(self, direction="right", duration=0.3, at=None, ease=None) -> None:
        """Hides the element along `direction` over `duration` seconds from `at` seconds into the
        playhead's segment: whole before `at`, hidden from `at + duration`. Takes the arguments
        of `reveal()`.
        """
        self._reveal(False, direction, duration, at, ease)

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
    def born_here(self, fade=0.3, wipe=None) -> None:
        """Makes the element appear in the playhead's segment.

        With `fade` in seconds (0.3 by default) it also fades in. Pass `fade=None` to appear at once.
        With `wipe` (the forms `wipe_in` takes) it is also wiped in. The B key does the same in
        the editor, and Shift+B without the fade.
        """
        if fade is not None:
            checks.non_negative(f"{self._id}.born_here()", "fade", fade)
        fade_ms = None if fade is None else round(fade * 1000)
        direction, wipe_ms = _wipe_form(f"{self._id}.born_here()", wipe, "wipe") or (None, 0)
        self._ctx.doc.born_here(self._scene, self._id, fade_ms, direction, wipe_ms)
        self._ctx.touch(self._scene, self._id, "changed")


def _clip_member(part: str):
    side = part.removeprefix("clip_")

    def getter(self):
        return _number(self._value_of(part))

    @_labelled(_element_label(part, False))
    def setter(self, value):
        checks.fraction(f"{self._id}.{part}", None, value)
        self._write_transform(**{part: value})

    getter.__doc__ = (
        f"How much of the {side} side is cut away, as a fraction from 0 (none) to 1 (all) of the "
        f"element's drawn area. A side at 0 is not cut. Animatable with `key()`, and bindable "
        f"with `expr()`. See `clip`."
    )
    return property(getter, setter, doc=getter.__doc__)


for _part in _CLIP_PARTS:
    setattr(_TransformMembers, _part, _clip_member(_part))


class _ZoomMembers:
    """A group's, row's or column's zoom (feature 036): its children magnified inside its box."""

    __slots__ = ()

    def _camera(self):
        self._data_of(_GROUP_KINDS, "zoom")
        return self._ctx.doc.camera_of(self._scene, self._id)

    @property
    def zoom(self) -> float:
        """How much a group, row or column magnifies its children inside its box: 1 shows them as
        they are, 2 twice as large about `focus`. The box itself and the layout around it never
        change. Animatable with `key()` (it changes geometrically, so 1→4 is 2 halfway), and
        bindable with an expression. A group with a zoom other than 1 is a zoom group: it cuts its
        children at its box unless `zoom_clip` is False.
        """
        return _number(self._camera()[0])

    @zoom.setter
    @_labelled(_element_label("zoom", False))
    def zoom(self, value):
        self._data_of(_GROUP_KINDS, "zoom")
        checks.positive(f"{self._id}.zoom", None, value)
        if self._ctx.doc.is_animated(self._scene, self._id, ["zoom"]):
            self._edit(zoom=value)
        else:
            self._write(zoom=value)

    @property
    def focus(self) -> Point:
        """The point of a group's content drawn at the centre of its box, as `(x, y)` in the
        group's own coordinates (where its children are placed). Assign `None` to go back to the
        centre of the box. Animatable with `key()`; keyed together with `zoom`, a zoom heads
        straight for the focus. Bindable with an expression, which may read the group's children:
        `zoom1.focus = code1.ref.tag("ret").center`.
        """
        x, y = self._camera()[1]
        return Point(_number(x), _number(y))

    @focus.setter
    @_labelled(_element_label("focus", False))
    def focus(self, value):
        self._data_of(_GROUP_KINDS, "focus")
        if value is None:
            self._write(focus=None)
            return
        x, y = checks.point(f"{self._id}.focus", None, value)
        if self._ctx.doc.is_animated(self._scene, self._id, ["focus"]):
            self._edit(focus=[x, y])
        else:
            self._write(focus=[x, y])

    @property
    def zoom_clip(self) -> bool:
        """Whether a zoom group cuts its children at its box: True by default. Groups that are not
        zoomed never cut their children. Not animatable.
        """
        return self._data_of(_GROUP_KINDS, "zoom_clip").get("zoom_clip", True)

    @zoom_clip.setter
    @_labelled(_element_label("zoom_clip", False))
    def zoom_clip(self, value):
        self._data_of(_GROUP_KINDS, "zoom_clip")
        checks.boolean(f"{self._id}.zoom_clip", None, value)
        self._write(zoom_clip=value)

    def _zoom_timing(self, member: str, duration, at, ease) -> tuple[int, float | None]:
        checks.number(member, "duration", duration)
        if duration < 0:
            raise ValueError("zoom_to: duration must be 0 or more")
        if at is not None:
            checks.non_negative(member, "at", at)
        if ease is not None:
            checks.choice(member, "ease", ease, _EASINGS)
        return round(duration * 1000), None if at is None else at * 1000

    @_labelled(_element_label("zoom_to", True))
    def zoom_to(self, target, pad=40, fit="contain", duration=0.6, at=None, ease=None) -> None:
        """Zooms the group onto `target` (an element inside it, a tag or lines of one, or a
        reference such as `code1.ref.tag("ret")`) so it fills the box, `pad` slide pixels in from
        the edges at the final zoom.

        `fit` is `"contain"` (all of it shows), `"width"` or `"height"`. It writes `zoom` and
        `focus` keys at `at` (seconds into the playhead's segment, the playhead's time by default)
        and `at + duration`, which move together so the target heads straight for the centre.
        Keys elsewhere stay; a duration of 0 writes one key. `ease` defaults to the project's
        transition easing. One undo step.
        """
        member = f"{self._id}.zoom_to()"
        self._data_of(_GROUP_KINDS, "zoom_to")
        target_id, tag, lines = _zoom_target(member, self._ctx, self._scene, target)
        checks.non_negative(member, "pad", pad)
        if fit not in ("contain", "width", "height"):
            raise ValueError('zoom_to: fit must be "contain", "width" or "height"')
        ms, at_ms = self._zoom_timing(member, duration, at, ease)
        self._ctx.doc.zoom_to(self._scene, self._id, target_id, tag, lines, float(pad), fit, ms, at_ms, ease)
        self._ctx.touch(self._scene, self._id, "changed")

    @_labelled(_element_label("zoom_out", True))
    def zoom_out(self, duration=0.6, at=None, ease=None) -> None:
        """Zooms the group back to 1× and its focus to the centre of its box, with the timing of
        `zoom_to()`. One undo step."""
        member = f"{self._id}.zoom_out()"
        self._data_of(_GROUP_KINDS, "zoom_out")
        ms, at_ms = self._zoom_timing(member, duration, at, ease)
        self._ctx.doc.zoom_out(self._scene, self._id, ms, at_ms, ease)
        self._ctx.touch(self._scene, self._id, "changed")


_GROUP_KINDS = ("group", "row", "column")

_REFERENCE = re.compile(
    r'^⟨([a-z]+[0-9]+)⟩(?:\.tag\("([^"]*)"\)|\.line\((\d+)\)|\.lines\((\d+), (\d+)\))?$'
)


def _zoom_target(member: str, ctx, scene: str, target):
    """The element ID, tag and lines a zoom helper's target names."""
    from .element import Element
    from .geometry import Part

    if isinstance(target, Element):
        return target._id, None, None
    if isinstance(target, Part):
        return target._element._id, target._tag, target._lines
    if isinstance(target, Expr):
        found = _REFERENCE.match(target._text)
        if found:
            element, tag, line, first, last = found.groups()
            if line is not None:
                return element, None, (int(line), int(line))
            if first is not None:
                return element, None, (int(first), int(last))
            return element, tag, None
    raise checks.wrong_type(member, "target", "an element, tag or lines, or a reference to one", target)


class _KeyMembers:
    __slots__ = ()

    @_labelled(_element_label("key", True))
    def key(self, *names, at=None, segment=None, ease=None, hold=False, **values) -> None:
        """Sets keyframes for one or more properties, such as `box.key(x=900, at=1.5)`.

        `at` is seconds from the start of the segment, and `segment` a number or cue name. Both default
        to the playhead. `ease` is `linear`, `ease-in`, `ease-out`, `ease-in-out` or `step`. With
        `hold=True`, each named property is keyed with the value of its last keyframe before that
        moment, so it stays still until then (`box.key("x", at=0.6, hold=True)`). The
        animatable properties are `x`, `y`, `scale` (or `scale_x` and `scale_y`), `rotation`, `opacity`,
        `clip` (or `clip_left`, `clip_top`, `clip_right` and `clip_bottom`),
        `fill` (a color or a `gradient()`; gradients with the same number of stops blend stop by
        stop, and a color blends into a gradient), `stroke_color`, `stroke_width`, `dash` (patterns with the same number of lengths
        blend length by length; others hold until the later keyframe), `dash_offset`, a path's or
        arrow's `shape`, an arrow's `end_x` and `end_y`, and a group's `w`, `h`, `align` (or `align_x` and `align_y`), `zoom` and `focus`. A name given alone, such as `p.key("shape")`, keys the value the property has at that moment, so `box.key("x", at=0.3)` holds where `box` is at 0.3 s. A `shape` is a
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
            for part in _PARTS.get(name, (name,)):
                if part in _BINDABLE and self._ctx.doc.definition(self._scene, self._id, part)[0] == "expr":
                    text = self._ctx.doc.definition(self._scene, self._id, part)[1]
                    raise ValueError(
                        f'{self._id}.{part} is bound to "{text}"; unbind it first'
                    )
        for name, value in values.items():
            if name == "fill":
                values[name] = checks.fill(member, name, value)
            elif name == "stroke_color":
                checks.color(member, name, value)
            elif name == "opacity" or name in _CLIP_PARTS:
                checks.fraction(member, name, value)
            elif name == "clip":
                if isinstance(value, (tuple, list)):
                    if len(value) != 4:
                        raise checks.wrong_type(member, name, "a number or (left, top, right, bottom)", value)
                    sides = tuple(value)
                else:
                    sides = (value,) * 4
                for part, side in zip(_CLIP_PARTS, sides):
                    checks.fraction(member, part, side)
            elif name in ("scale_x", "scale_y", "stroke_width"):
                checks.positive(member, name, value)
            elif name == "scale":
                if isinstance(value, (tuple, list)):
                    checks.pair(member, name, value, "a number or (scale_x, scale_y)")
                else:
                    checks.positive(member, name, value)
            elif name == "dash":
                values[name] = _dash_lengths(member, name, value)
            elif name == "shape":
                if not isinstance(value, (list, tuple)):
                    raise checks.wrong_type(member, name, "a list of points or Nodes", value)
            elif name in ("w", "h", "zoom"):
                checks.positive(member, name, value)
            elif name == "focus":
                values[name] = list(checks.point(member, name, value))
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
                parts.extend(_PARTS.get(name, (name,)))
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
            for part in _PARTS.get(name, (name,)):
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
        if "clip" in changes:
            clip = changes.pop("clip")
            sides = clip if isinstance(clip, (tuple, list)) else (clip,) * 4
            changes |= dict(zip(_CLIP_PARTS, sides))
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
            parts.extend(_PARTS.get(name, (name,)))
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


# Names this module uses only while its code runs, from modules that also need it: the
# package gives them to it once every module is loaded (see `__init__.py`).
_LATE = {
    "scene": ('SceneRef',),
    "timeline": ('_EASES', '_KEYABLE', '_segment_position',),
}
