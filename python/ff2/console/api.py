"""The console's command language: thin objects over the document copy.

Objects hold only IDs and look everything up in the current command's copy, so
references stay valid across commands and fail clearly once their target is gone.
"""

from __future__ import annotations

import json
from collections import Counter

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
_ANCHOR_DOCS = {
    'center': 'The middle of the box, as an anchor.',
    'left': 'The middle of the left edge, as an anchor.',
    'right': 'The middle of the right edge, as an anchor.',
    'top': 'The middle of the top edge, as an anchor.',
    'bottom': 'The middle of the bottom edge, as an anchor.',
    'top_left': 'The top left corner, as an anchor.',
    'top_right': 'The top right corner, as an anchor.',
    'bottom_left': 'The bottom left corner, as an anchor.',
    'bottom_right': 'The bottom right corner, as an anchor.',
}
_ANCHOR_TAIL = '\n\nRead it to point at this spot, adding an offset with `+ (dx, dy)`. On an element, assigning\nan anchor places this spot by a relation that follows its target, such as\n`label.{name} = box.right + (10, 0)`.'
_TRANSFORM_DEFAULTS = {"scale_x": 1, "scale_y": 1, "rotation": 0, "opacity": 1}


def _number(value: float) -> float | int:
    """Hides the rounding noise of rotations, and writes whole numbers plainly."""
    rounded = round(float(value), 4)
    return int(rounded) if rounded.is_integer() else rounded


def _anchor_point(box, anchor: str) -> tuple[float, float]:
    x, y, w, h = box
    horizontal = {"left": x, "right": x + w}
    vertical = {"top": y, "bottom": y + h}
    parts = anchor.split("_")
    px, py = x + w / 2, y + h / 2
    for part in parts:
        px = horizontal.get(part, px)
        py = vertical.get(part, py)
    return (px, py)


class Context:
    """State shared by the console's objects for the running command."""

    def __init__(self):
        self.doc = None
        self.counts: Counter = Counter()
        self.touched: list[tuple[str, str]] = []
        self.created: set[tuple[str, str]] = set()
        self.request: str | None = None
        self.open_scene: str | None = None
        self.selection: list[tuple[str, str]] | None = None

    def begin(self, doc) -> None:
        self.doc = doc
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


class Anchor:
    """A named point of something on the slide, optionally with an offset."""

    __slots__ = ("_owner", "_name", "_dx", "_dy")

    def __init__(self, owner, name: str, dx=0, dy=0):
        self._owner = owner
        self._name = name
        self._dx = dx
        self._dy = dy

    def _point(self) -> tuple[float, float]:
        return self._owner._anchor_position(self._name)

    @property
    def x(self):
        """The anchor's x position on the slide, including any offset added with `+ (dx, dy)`."""
        return _number(self._point()[0] + self._dx)

    @property
    def y(self):
        """The anchor's y position on the slide, including any offset added with `+ (dx, dy)`."""
        return _number(self._point()[1] + self._dy)

    def __add__(self, offset) -> "Anchor":
        dx, dy = offset
        return Anchor(self._owner, self._name, self._dx + dx, self._dy + dy)

    def __repr__(self) -> str:
        return f"<{self._name} of {self._owner!r}: ({self.x}, {self.y})>"


class _Anchored:
    """Something with a box on the slide, whose anchors can be read."""

    __slots__ = ()

    def _anchor_position(self, name: str) -> tuple[float, float]:
        return _anchor_point(self._box(), name)


def _anchor_property(name: str):
    def getter(self) -> Anchor:
        return Anchor(self, name)

    def setter(self, target) -> None:
        self._relate(name, target)

    return property(getter, setter, doc=_ANCHOR_DOCS[name] + _ANCHOR_TAIL.format(name=name))


for _name in ANCHORS:
    setattr(_Anchored, _name, _anchor_property(_name))


class Part(_Anchored):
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

    def _reference(self) -> tuple[str | None, dict]:
        reference = {"ref": self._element._id}
        if self._tag is not None:
            reference["tag"] = self._tag
        else:
            reference["lines"] = list(self._lines)
        return self._element._scene, reference

    def _anchor_position(self, name: str) -> tuple[float, float]:
        if name == "baseline":
            element = self._element
            found = element._ctx.doc.tag_baseline(element._scene, element._id, self._tag)
            if found is None:
                raise LookupError(f"{element.id} no longer has the tag {self._tag}")
            return found
        return _anchor_point(self._box(), name)

    def _relate(self, _name, _target) -> None:
        raise AttributeError("a tag or line cannot be placed; place its element")

    @property
    def baseline(self) -> Anchor:
        """The tag's baseline as an anchor, for lining things up with the text. Only tags have one."""
        if self._tag is None:
            raise AttributeError("only a tag has a baseline")
        return Anchor(self, "baseline")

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


def _field(key: str, kinds: tuple[str, ...], doc: str | None = None):
    """A stored field available on some kinds of element."""

    def getter(self):
        data = self._data_of(kinds, key)
        value = data.get(key)
        return _number(value) if isinstance(value, (int, float)) and not isinstance(value, bool) else value

    def setter(self, value):
        self._data_of(kinds, key)
        self._write(**{key: value})

    return property(getter, setter, doc=doc)


def _paint_field(doc: str | None = None):
    kinds = ("rect", "ellipse")

    def getter(self):
        self._data_of(kinds, "fill")
        return self._value_of("fill")

    def setter(self, value):
        self._data_of(kinds, "fill")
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

    def setter(self, value):
        self._data_of(kinds, "stroke")
        if value is None:
            self._write(stroke=None)
            return
        color, width = value
        if self._ctx.doc.is_animated(self._scene, self._id, names):
            self._edit(stroke_color=color, stroke_width=width)
        else:
            self._write(stroke={"color": color, "width": width})

    return property(getter, setter, doc=doc)


class Element(_Anchored):
    """An element of a scene: a shape, text, code, image, group or stack.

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
        if data["kind"] not in kinds:
            raise AttributeError(f"a {data['kind']} has no {member}")
        return data

    def _write(self, action: str = "changed", **changes) -> None:
        self._ctx.doc.set_fields(self._scene, self._id, json.dumps(changes))
        self._ctx.touch(self._scene, self._id, action)

    def _box(self):
        return self._ctx.doc.bounds(self._scene, self._id)

    def _reference(self) -> tuple[str | None, dict]:
        return self._scene, {"ref": self._id}

    def _relate(self, own_anchor: str, target) -> None:
        if not isinstance(target, Anchor):
            raise TypeError("assign an anchor, such as box.right")
        scene, reference = target._owner._reference()
        if scene is not None and scene != self._scene:
            raise ValueError("a relation can only refer to something in the same scene")
        placement = {
            "at": {
                "own_anchor": own_anchor,
                "anchor": target._name,
                "dx": target._dx,
                "dy": target._dy,
                **reference,
            }
        }
        self._ctx.doc.set_placement(self._scene, self._id, json.dumps(placement))
        self._ctx.touch(self._scene, self._id, "moved")

    @property
    def id(self) -> str:
        """The element's automatic ID, such as `rect3`. It never changes."""
        return self._id

    @property
    def kind(self) -> str:
        """What the element is: `rect`, `ellipse`, `line`, `text`, `code`, `image`, `group` or `stack`."""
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
        """The group or stack that holds the element, or `None` at the top of the scene."""
        parent, _ = self._ctx.doc.locate(self._scene, self._id)
        return None if parent is None else Element(self._ctx, self._scene, parent)

    @property
    def x(self):
        """The element's x position in slide pixels. Setting it fixes the element in place, replacing
        any relation, as `place()` does.
        """
        return _number(self._ctx.doc.position(self._scene, self._id)[0])

    @x.setter
    def x(self, value):
        self.place(value, self._ctx.doc.position(self._scene, self._id)[1])

    @property
    def y(self):
        """The element's y position in slide pixels. Setting it fixes the element in place, replacing
        any relation, as `place()` does.
        """
        return _number(self._ctx.doc.position(self._scene, self._id)[1])

    @y.setter
    def y(self, value):
        self.place(self._ctx.doc.position(self._scene, self._id)[0], value)

    def _set_size(self, key: str, index: int, value) -> None:
        data = self._data()
        if data["kind"] not in ("rect", "ellipse", "image"):
            raise AttributeError(f"a {data['kind']}'s size comes from its content")
        box = self._box()
        current = data.get(key)
        # The stored size is local, and a group above may scale it.
        scale = box[index] / current if current else 1
        self._write(**{key: value / (scale or 1)})

    @property
    def w(self):
        """The width of the element's box in slide pixels. Rectangles, ellipses and images can be
        resized by setting it. Other kinds take their size from their content.
        """
        return _number(self._box()[2])

    @w.setter
    def w(self, value):
        self._set_size("w", 2, value)

    @property
    def h(self):
        """The height of the element's box in slide pixels. Rectangles, ellipses and images can be
        resized by setting it. Other kinds take their size from their content.
        """
        return _number(self._box()[3])

    @h.setter
    def h(self, value):
        self._set_size("h", 3, value)

    corner_radius = _field("corner_radius", ("rect",), doc="A rectangle's corner radius in slide pixels.")
    fill = _paint_field(doc='The fill color of a rectangle or ellipse, as a CSS color such as `"red"` or `"#968ae0"`.\nAnimatable with `key()`.')
    stroke = _stroke_field(("rect", "ellipse", "line"), doc='The outline as `(color, width)`, or `None` for no outline. Rectangles, ellipses and lines.\nThe color and width animate separately as `stroke_color` and `stroke_width`.')
    markup = _field("markup", ("text",), doc="A text element's markup: words, `<text color=… size=… font=… weight=… italic=…>` spans and\n`«name:…»` tags. Write `\\<`, `\\«` and `\\»` for the characters themselves.")
    source = _field("source", ("code",), doc="A code element's source code, with `«name:…»` tags marking parts to point at.")
    language = _field("language", ("code",), doc="A code element's language for highlighting, such as `python` or `rust`, or `text` for none.")
    theme = _field("theme", ("code",), doc="A code element's highlighting theme, or `None` for the project default.")
    font = _field("font", ("code",), doc="A code element's font family, or `None` for the project's code font.")
    size = _field("size", ("code",), doc="A code element's font size in slide pixels, or `None` for the default.")
    path = _field("path", ("image",), doc="An image's file, relative to the project folder or absolute. PNG, SVG and Krita files work.")
    direction = _field("direction", ("stack",), doc="A stack's direction: `column` (top to bottom) or `row` (left to right).")
    align = _field("align", ("stack",), doc='How a stack lines up its children across its direction: `start`, `center` or `end`.')
    gap = _field("gap", ("stack",), doc="The space between a stack's children, in slide pixels.")
    reserve = _field("reserve", ("stack",), doc='Whether a stack keeps room for children outside their lifetime, so revealing them one by one\nnever shifts the others. True by default.')

    @property
    def x2(self):
        """A line's end point x, in slide pixels."""
        data = self._data_of(("line",), "x2")
        return _number(self.x + data["dx"])

    @x2.setter
    def x2(self, value):
        self._data_of(("line",), "x2")
        self._write(dx=value - self.x)

    @property
    def y2(self):
        """A line's end point y, in slide pixels."""
        data = self._data_of(("line",), "y2")
        return _number(self.y + data["dy"])

    @y2.setter
    def y2(self, value):
        self._data_of(("line",), "y2")
        self._write(dy=value - self.y)

    def _edit(self, **changes) -> None:
        self._ctx.doc.edit(self._scene, self._id, json.dumps(changes))
        self._ctx.touch(self._scene, self._id, "changed")

    def _value_of(self, name: str):
        return json.loads(self._ctx.doc.value_of(self._scene, self._id, name))

    def _hold_pivot(self, data: dict) -> dict:
        """The pivot a group needs so that moving a child does not shift the rest."""
        if data["kind"] != "group" or data.get("pivot_x") is not None:
            return {}
        x, y, w, h = self._ctx.doc.local_bounds(self._scene, self._id)
        return {"pivot_x": x + w / 2, "pivot_y": y + h / 2}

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
    def rotation(self, value):
        self._write_transform(rotation=value)

    @property
    def opacity(self):
        """Opacity from 0 (invisible) to 1. Animatable with `key()`. An element that is merely
        transparent still exists; see `born` and `dies` for when it exists at all.
        """
        return _number(self._value_of("opacity"))

    @opacity.setter
    def opacity(self, value):
        self._write_transform(opacity=value)

    @property
    def scale(self):
        """Scale factor, 1 by default. Set a number, or `(sx, sy)` for different horizontal and vertical
        scales. Animatable with `key()`.
        """
        sx, sy = self._value_of("scale_x"), self._value_of("scale_y")
        return _number(sx) if sx == sy else (_number(sx), _number(sy))

    @scale.setter
    def scale(self, value):
        sx, sy = value if isinstance(value, (tuple, list)) else (value, value)
        self._write_transform(scale_x=sx, scale_y=sy)

    @property
    def children(self) -> Collection:
        """The elements inside a group or stack, in order."""
        self._data_of(("group", "stack"), "children")
        ids = self._ctx.doc.children(self._scene, self._id)
        return Collection((Element(self._ctx, self._scene, e) for e in ids), self._ctx)

    @property
    def name(self) -> str | None:
        """The element's own name, such as `title`, or `None`. A named element is also a global name
        in the console. Set `None` to remove the name.
        """
        return self._data().get("name")

    @name.setter
    def name(self, value: str | None):
        self._ctx.doc.rename_element(self._scene, self._id, value)
        self._ctx.touch(self._scene, self._id, "renamed")

    def tag(self, name: str) -> Part:
        """A tagged part of a text or code element, marked `«name:…»` in its source.

        Use it in relations, such as `label.left = code1.tag("ret").right + (10, 0)`.
        """
        self._data_of(("text", "code"), "tag")
        return Part(self, tag=name)

    def line(self, number: int) -> Part:
        """One line of a code element, numbered from 1, for relations and highlights."""
        return self.lines(number, number)

    def lines(self, first: int, last: int) -> Part:
        """Lines `first` to `last` of a code element, numbered from 1 and inclusive."""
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

    def born_here(self, fade=0.3) -> None:
        """Makes the element appear in the playhead's segment.

        With `fade` in seconds (0.3 by default) it also fades in. Pass `fade=None` to appear at once.
        The B key does the same in the editor, and Shift+B without the fade.
        """
        fade_ms = None if fade is None else round(fade * 1000)
        self._ctx.doc.born_here(self._scene, self._id, fade_ms)
        self._ctx.touch(self._scene, self._id, "changed")

    def key(self, *, at=None, segment=None, ease=None, **values) -> None:
        """Sets keyframes for one or more properties, such as `box.key(x=900, at=1.5)`.

        `at` is seconds from the start of the segment, and `segment` a number or cue name. Both default
        to the playhead. `ease` is `linear`, `ease-in`, `ease-out`, `ease-in-out` or `step`. The
        animatable properties are `x`, `y`, `scale` (or `scale_x` and `scale_y`), `rotation`, `opacity`,
        `fill`, `stroke_color` and `stroke_width`.
        """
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
        index = None if segment is None else self._segment(segment)
        ms = None if at is None else at * 1000
        for name, value in changes.items():
            doc.set_key(self._scene, self._id, name, json.dumps(value), index, ms, ease)
        self._ctx.touch(self._scene, self._id, "changed")

    def keys(self, name: str) -> list:
        """The keyframes of one property, as `(segment, seconds, value, ease)` tuples."""
        found = []
        for index, ms, value, ease in self._ctx.doc.keys(self._scene, self._id, name):
            parsed = json.loads(value)
            shown = _number(parsed) if isinstance(parsed, (int, float)) else parsed
            found.append((index + 1, ms / 1000, shown, ease.replace("_", "-")))
        return found

    def clear_key(self, name: str, at=None, segment=None) -> None:
        """Removes keyframes of one property: the one at `at` seconds in `segment`, or the whole track
        when `at` is not given.
        """
        index = None if segment is None else self._segment(segment)
        ms = None if at is None else at * 1000
        self._ctx.doc.clear_key(self._scene, self._id, name, index, ms)
        self._ctx.touch(self._scene, self._id, "changed")

    def place(self, x, y) -> None:
        """Fixes the element at `(x, y)` in slide pixels, replacing any relation."""
        self._ctx.doc.place(self._scene, self._id, x, y)
        self._ctx.touch(self._scene, self._id, "moved")

    def move(self, dx, dy) -> None:
        """Moves the element by `dx`, `dy` slide pixels. On an element placed by a relation, it changes
        the relation's offset, so the element still follows its target.
        """
        self._ctx.doc.move_by(self._scene, self._id, dx, dy)
        self._ctx.touch(self._scene, self._id, "moved")

    def select(self) -> None:
        """Selects this element on the canvas when the command finishes."""
        self._ctx.selection = [(self._scene, self._id)]

    def delete(self) -> None:
        """Deletes the element, and its children if it is a group or stack."""
        self._ctx.touch(self._scene, self._id, "deleted")
        self._ctx.doc.remove_element(self._scene, self._id)

    def center_on_slide(self, keep=False) -> None:
        """Moves the element to the middle of the slide.

        With `keep=True` it is placed by a relation to `slide.center` instead, so it stays centered
        when its size changes.
        """
        w, h = self._ctx.doc.resolution()
        if keep:
            self.center = Slide(self._ctx).center
            return
        box = self._box()
        self.move(w / 2 - (box[0] + box[2] / 2), h / 2 - (box[1] + box[3] / 2))

    def add(self, element: "Element", index=None) -> None:
        """Adds `element` to this stack, at the end or at position `index` from 0."""
        self._data_of(("stack",), "add")
        if element._scene != self._scene:
            raise ValueError("a stack can only hold elements of its own scene")
        if "at" in element._data():
            element.place(*self._ctx.doc.position(element._scene, element._id))
        self._ctx.doc.reparent(self._scene, element._id, self._id, index)
        self._ctx.touch(self._scene, element._id, "moved")

    def move_child(self, element: "Element", index: int) -> None:
        """Moves a child of this stack to position `index`, counted from 0."""
        self._data_of(("stack",), "move_child")
        parent, _ = self._ctx.doc.locate(self._scene, element._id)
        if parent != self._id:
            raise ValueError(f"{element.id} is not in this stack")
        self._ctx.doc.reparent(self._scene, element._id, self._id, index)
        self._ctx.touch(self._scene, element._id, "moved")

    def ungroup(self) -> Collection:
        """Dissolves a group or stack, leaving its children in place. Returns the children."""
        data = self._data_of(("group", "stack"), "ungroup")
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
}


def _segment_position(ctx: Context, scene: str, value) -> int:
    """The 0-based position of a segment given as a 1-based number or a cue name."""
    segments = ctx.doc.segments(scene)
    if isinstance(value, str):
        for index, (cue, _) in enumerate(segments):
            if cue == value:
                return index
        raise LookupError(f"no cue called {value}")
    if not 1 <= value <= len(segments):
        raise ValueError(f"this scene has segments 1 to {len(segments)}, not {value}")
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
    def cue(self, name: str | None):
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
            return Segment(self._ctx, self._scene, _segment_position(self._ctx, self._scene, key))
        count = self._count()
        index = key + count if key < 0 else key
        if not 0 <= index < count:
            raise IndexError("no such segment")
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
        self.go(value, self.time)

    @property
    def time(self):
        """The playhead's time within its segment, in seconds."""
        return _number(self._ctx.doc.playhead()[1] / 1000)

    @time.setter
    def time(self, value):
        self.go(self.segment, value)

    def go(self, segment, time=0) -> None:
        """Moves the playhead to `segment` (a number from 1 or a cue name), `time` seconds in."""
        index = _segment_position(self._ctx, self._ctx.doc.current_scene(), segment)
        self._ctx.doc.set_playhead(index, time * 1000)

    def __repr__(self) -> str:
        return f"<playhead at segment {self.segment}, {self.time} s>"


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
    if parent is not None and json.loads(doc.element_json(scene, parent))["kind"] == "stack":
        raise ValueError("a stack's children cannot be grouped")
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
    if is_group and (data["scale_x"] != 1 or data["scale_y"] != 1 or data["rotation"] != 0):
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
    if is_group and data["opacity"] != 1:
        _bake_opacity(element, data["opacity"])
    parent, index = doc.locate(scene, element._id)
    origin = doc.local_position(scene, element._id)
    children = doc.children(scene, element._id)
    # Read first: a stack lays out again as each child leaves it.
    locals_before = {child: doc.local_position(scene, child) for child in children}
    freed = []
    for offset, child in enumerate(children):
        local = locals_before[child]
        stored = json.loads(doc.element_json(scene, child))
        # A sibling relation still holds afterwards, since they stay siblings.
        doc.reparent(scene, child, parent, index + offset)
        if "at" not in stored:
            placement = {"x": origin[0] + local[0], "y": origin[1] + local[1]}
            doc.set_placement(scene, child, json.dumps(placement))
        ctx.touch(scene, child, "moved")
        freed.append(Element(ctx, scene, child))
    doc.remove_element(scene, element._id)
    return Collection(freed, ctx)


def _grid(ctx: Context, template: Element, cols: int, rows: int, gap, at) -> Collection:
    if cols < 1 or rows < 1:
        raise ValueError("a grid needs at least one row and one column")
    _, _, w, h = template._box()
    cells = []
    for row in range(rows):
        for col in range(cols):
            if (row, col) == (0, 0):
                cell = template
            else:
                copy = ctx.doc.duplicate_element(template._scene, template._id)
                ctx.created.add((template._scene, copy))
                ctx.counts["created"] += 1
                cell = Element(ctx, template._scene, copy)
            _place_box(cell, at[0] + col * (w + gap), at[1] + row * (h + gap))
            cells.append(cell)
    return Collection(cells, ctx)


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
    element (`sel[0]`), and iterate or take `len()` like a list.
    """
    __slots__ = ("_elements", "_ctx")

    def __init__(self, elements, ctx: Context):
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
        return Collection((e for e in self._elements if predicate(e)), self._ctx)

    def select(self) -> None:
        """Selects these elements on the canvas when the command finishes."""
        self._ctx.selection = [(e._scene, e._id) for e in self._elements]

    def move(self, dx, dy) -> None:
        """Moves every element by `dx`, `dy` slide pixels."""
        for element in self._elements:
            element.move(dx, dy)

    def delete(self) -> None:
        """Deletes every element."""
        for element in self._elements:
            element.delete()

    def key(self, **options) -> None:
        """Sets the same keyframes on every element. Takes the arguments of `Element.key()`."""
        for element in self._elements:
            element.key(**options)

    def always(self) -> None:
        """Makes every element exist for the whole scene."""
        for element in self._elements:
            element.always()

    def born_here(self, fade=0.3) -> None:
        """Makes every element appear in the playhead's segment, fading in over `fade` seconds
        (`None` for no fade).
        """
        for element in self._elements:
            element.born_here(fade)

    def stagger_births(self, start=None, order="top", cues=False) -> None:
        """Makes the elements appear one per segment, from `start` (a segment number or cue name,
        the playhead's segment by default).

        `order` is `top` (top to bottom, the default), `left` or `id`. If the scene has too few
        segments, pass `cues=True` to add them.
        """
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
        begin = ctx.doc.playhead()[0] if start is None else _segment_position(ctx, scene, start)
        needed = begin + len(ordered) - len(ctx.doc.segments(scene))
        if needed > 0 and not cues:
            raise ValueError(f"{needed} more segments are needed; pass cues=True to add them")
        for _ in range(needed):
            ctx.doc.append_segment(scene)
        for offset, element in enumerate(ordered):
            element.born = begin + offset + 1

    def group(self, name=None) -> Element:
        """Puts the elements into a new group and returns it."""
        if not self._elements:
            raise ValueError("a group needs at least one element")
        first = self._elements[0]
        return _group(first._ctx, first._scene, self._elements, name)

    def align(self, edge: str) -> None:
        """Lines the elements up by `edge`: `left`, `center` or `right` horizontally, or `top`,
        `middle` or `bottom` vertically. Writes ordinary positions.
        """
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
        self._distribute(0, gap)

    def distribute_v(self, gap=None) -> None:
        """Spaces the elements evenly from top to bottom, keeping the outer two in place, or with a
        fixed `gap` in slide pixels.
        """
        self._distribute(1, gap)

    def arrange_grid(self, cols: int, gap=0, at=None) -> None:
        """Arranges the elements in a grid of `cols` columns, in reading order, with `gap` pixels
        between cells, starting at `at` (the current top left by default). Writes ordinary positions.
        """
        if cols < 1:
            raise ValueError("a grid needs at least one column")
        items = sorted(((e._box(), e) for e in self._elements), key=lambda p: (p[0][1], p[0][0]))
        if not items:
            return
        left, top = at if at is not None else (min(b[0] for b, _ in items), min(b[1] for b, _ in items))
        width = max(b[2] for b, _ in items)
        height = max(b[3] for b, _ in items)
        for index, (_, element) in enumerate(items):
            _place_box(
                element,
                left + (index % cols) * (width + gap),
                top + (index // cols) * (height + gap),
            )

    def __len__(self) -> int:
        return len(self._elements)

    def __iter__(self):
        return iter(self._elements)

    def __getitem__(self, index):
        return self._elements[index]

    def __repr__(self) -> str:
        count = len(self._elements)
        shown = ", ".join(e.id for e in self._elements[:8])
        more = ", …" if count > 8 else ""
        return f"<{count} element{'' if count == 1 else 's'}: {shown}{more}>"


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
    def name(self, value: str):
        self._ctx.doc.rename_scene(self._id, value)
        self._ctx.counts["renamed scene"] += 1

    @property
    def segments(self) -> Segments:
        """The scene's segments, by number from 1 or by cue name."""
        return Segments(self._ctx, self._id)

    @property
    def elements(self) -> Collection:
        """Every element at the top of the scene, in painting order."""
        ids = self._ctx.doc.element_ids(self._id)
        return Collection((Element(self._ctx, self._id, e) for e in ids), self._ctx)

    def find(self, predicate) -> Collection:
        """The scene's elements for which `predicate(element)` is true, such as
        `scene.find(lambda e: e.kind == "text")`.
        """
        return self.elements.find(predicate)

    def pick(self, *names: str) -> Collection:
        """The elements with these IDs or names, as a collection: `scene.pick("title", "rect3")`."""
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
        body = json.dumps({"kind": kind, "x": x, "y": y, **fields})
        element = self._ctx.doc.insert(self._id, body, name)
        self._ctx.created.add((self._id, element))
        self._ctx.counts["created"] += 1
        return Element(self._ctx, self._id, element)

    def _defaults(self) -> dict:
        return json.loads(self._ctx.doc.defaults_json())

    def _stroke(self, stroke, stroke_width, defaults) -> dict | None:
        color = stroke if stroke is not None else defaults["stroke"]
        width = stroke_width if stroke_width is not None else defaults["stroke_width"]
        return {"color": color, "width": width} if color is not None and width > 0 else None

    def Rect(
        self,
        x=0,
        y=0,
        w=200,
        h=100,
        fill=None,
        stroke=None,
        stroke_width=None,
        corner_radius=None,
        name=None,
    ) -> Element:
        """Creates a rectangle with its top left at `(x, y)`, `w` by `h` slide pixels.

        `fill` and `stroke` are CSS colors, `stroke_width` and `corner_radius` slide pixels. Unset
        values come from the project defaults. `name` gives the element a name.
        """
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

    def Ellipse(
        self, x=0, y=0, w=200, h=100, fill=None, stroke=None, stroke_width=None, name=None
    ) -> Element:
        """Creates an ellipse in the box with top left `(x, y)`, `w` by `h` slide pixels.

        `fill` and `stroke` are CSS colors and `stroke_width` is in slide pixels.
        """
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

    def Line(self, x=0, y=0, x2=200, y2=0, stroke=None, stroke_width=None, name=None) -> Element:
        """Creates a line from `(x, y)` to `(x2, y2)`, with a `stroke` color and `stroke_width`."""
        defaults = self._defaults()
        color = stroke or defaults["stroke"] or defaults["fill"]
        width = stroke_width if stroke_width is not None else (defaults["stroke_width"] or 2)
        return self._create(
            "line", x, y, name, dx=x2 - x, dy=y2 - y, stroke={"color": color, "width": width}
        )

    def Text(self, markup, x=0, y=0, name=None) -> Element:
        """Creates a text element at `(x, y)` from `markup`.

        Markup is plain words plus `<text color='red' size='60' font='…' weight='bold' italic='true'>…</text>`
        spans and `«name:…»` tags. Break lines with newlines.
        """
        return self._create("text", x, y, name, markup=markup)

    def Code(
        self, source, language="text", x=0, y=0, theme=None, font=None, size=None, name=None
    ) -> Element:
        """Creates a highlighted code element at `(x, y)`.

        `language` picks the highlighting (`text` for none). `theme`, `font` and `size` override the
        project defaults. Mark parts with `«name:…»` tags to point at them later.
        """
        return self._create(
            "code", x, y, name, source=source, language=language, theme=theme, font=font, size=size
        )

    def Image(self, path, x=0, y=0, w=None, h=None, name=None) -> Element:
        """Places an image file at `(x, y)`: PNG, SVG or Krita (`.kra`).

        `path` is relative to the project folder or absolute. With neither `w` nor `h` the image keeps
        its own size. With one of them it keeps its aspect ratio. The image reloads when the file changes.
        """
        return self._create("image", x, y, name, path=str(path), w=w, h=h)

    def Drawing(self, name=None, w=400, h=300, x=None, y=None, open=True) -> Element:
        """Creates an empty drawing named `name`, saved as assets/<name>.kra,
        `w` by `h` slide units and centered unless `x` and `y` are given, and
        opens it in Krita unless `open` is false."""
        path, width, height, cx, cy = self._ctx.doc.create_drawing(self._id, name, float(w), float(h))
        element = self.Image(
            path, cx if x is None else x, cy if y is None else y, width, height, name
        )
        if open:
            element.edit()
        return element

    def Group(self, *elements, name=None) -> Element:
        """Puts elements (or collections) into a new group, which moves, scales and fades them together."""
        return _group(self._ctx, self._id, _flatten(elements), name)

    def Stack(
        self, *elements, direction="column", align="start", gap=0, x=0, y=0, reserve=True, name=None
    ) -> Element:
        """Creates a stack that lays out its children in a `direction` (`column` or `row`), with
        `align` (`start`, `center` or `end`) and `gap` pixels between them, at `(x, y)`.

        With `reserve` (the default), it keeps room for children outside their lifetime, so revealing
        them one by one never shifts the layout.
        """
        stack = self._create(
            "stack", x, y, name, direction=direction, align=align, gap=gap, reserve=reserve
        )
        for element in _flatten(elements):
            stack.add(element)
        return stack

    def grid(self, template, cols, rows, gap=0, at=(0, 0)) -> Collection:
        """Copies `template` into a grid of `cols` by `rows` elements, with `gap` pixels between cells
        and the top left at `at`. Returns all cells, the template first. The copies are ordinary
        elements, so to change the grid, undo and run it again.
        """
        return _grid(self._ctx, template, cols, rows, gap, at)

    def open(self) -> None:
        """Shows this scene in the editor when the command finishes."""
        self._ctx.doc.scene_name(self._id)
        self._ctx.open_scene = self._id

    def duplicate(self, name=None, history=False) -> "SceneRef":
        """Copies the scene after itself, under `name` or a generated one. With `history=True` the copy
        also gets this scene's console history. Returns the copy.
        """
        scene = self._ctx.doc.duplicate_scene(self._id, name, history)
        self._ctx.counts["duplicated scene"] += 1
        return SceneRef(self._ctx, scene)

    def move_to(self, index: int) -> None:
        """Moves the scene to position `index` in the scene list, counted from 0."""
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
        if isinstance(key, str):
            for scene in self._refs():
                if scene.name == key:
                    return scene
            raise LookupError(f"no scene called {key}")
        return self._refs()[key]

    def __repr__(self) -> str:
        return repr(self._refs())


class Project:
    """The open project, as `project`."""
    __slots__ = ("_ctx",)

    def __init__(self, ctx: Context):
        self._ctx = ctx

    @property
    def scenes(self) -> Scenes:
        """The project's scenes, in order, by position or name."""
        return Scenes(self._ctx)

    @property
    def resolution(self) -> tuple[int, int]:
        """The slide size in pixels, such as `(1920, 1080)`. Every scene shares it."""
        return tuple(self._ctx.doc.resolution())

    @property
    def editors(self) -> dict:
        """The program for each file extension the project sets. Others use the defaults."""
        return {
            extension: program[0] if len(program) == 1 else program
            for extension, program in json.loads(self._ctx.doc.editors()).items()
        }

    @editors.setter
    def editors(self, value: dict) -> None:
        if not isinstance(value, dict):
            raise TypeError("editors is a dict of extension to program, such as {'svg': 'inkscape'}")
        before = self._ctx.doc.editors()
        self._ctx.doc.set_editors(json.dumps(value))
        if self._ctx.doc.editors() != before:
            self._ctx.counts["changed setting"] += 1

    def add_scene(self, name=None) -> SceneRef:
        """Adds an empty scene after the current one, under `name` or a generated one, and returns it."""
        scene = self._ctx.doc.add_scene(self._ctx.doc.current_scene(), name)
        self._ctx.counts["added scene"] += 1
        return SceneRef(self._ctx, scene)

    def __repr__(self) -> str:
        return f"<project with {len(self.scenes)} scenes>"


class Slide(_Anchored):
    """The slide itself, usable as a reference."""

    __slots__ = ("_ctx",)

    def __init__(self, ctx: Context):
        self._ctx = ctx

    def _reference(self) -> tuple[str | None, dict]:
        return None, {"ref": SLIDE}

    def _box(self):
        w, h = self._ctx.doc.resolution()
        return (0, 0, w, h)

    def __repr__(self) -> str:
        return "<slide>"


def _cue_function(ctx: Context):
    def cue(name=None) -> None:
        """Adds a cue at the playhead, optionally named.

        On a static segment it adds a new empty segment after the playhead. Inside an animated
        segment it splits that segment at the playhead.
        """
        ctx.doc.add_cue(name)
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
        "grid": scene.grid,
    }
    for constructor in (
        "Rect", "Ellipse", "Line", "Text", "Code", "Image", "Drawing", "Group", "Stack"
    ):
        names[constructor] = getattr(scene, constructor)
    for element in ctx.doc.all_element_ids(current):
        names[element] = Element(ctx, current, element)
    for name, element in ctx.doc.element_names(current):
        names[name] = Element(ctx, current, element)
    return names
