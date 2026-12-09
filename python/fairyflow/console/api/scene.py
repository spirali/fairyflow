"""A scene and the scenes of a project."""

from __future__ import annotations

import json
import typing

from .. import checks, components
from ..expr import Expr, fill

from ._common import HEAD_STYLES, _content_sized, _curved_body, _is_point, _labelled
from ._fields import GROUPS, RUNS, _align_value, _font_name, _dash_lengths, _is_auto, _length, _line_cap, _offset_value, _optional_length, _position, _shown_kind
from .params import _param_json
from .paths import _nodes_json

if typing.TYPE_CHECKING:  # what `_LATE` hands over at run time, and names only annotations use
    from ._common import Context
    from .collection import Collection, _arrange, _flatten_checked, _free_name, _grid, _group
    from .element import Element
    from .timeline import Segments, _segment_position


# What the text, code and math constructors set on the element itself, checked as the element's
# own members check them.
_TEXT_LOOK_CHECKS = {
    "font": _font_name, "size": checks.positive, "weight": checks.weight,
    "italic": checks.boolean, "color": checks.color,
}


def _text_looks(member: str, **values) -> dict:
    """The given font, size, weight, italic and color, checked, as the element stores them."""
    return {
        key: _TEXT_LOOK_CHECKS[key](member, key, value)
        for key, value in values.items()
        if value is not None
    }


def _camera_timing(member: str, duration, at, ease) -> tuple[int, float | None]:
    """A zoom helper's duration in milliseconds and start, checked."""
    from .members import _EASINGS

    checks.number(member, "duration", duration)
    if duration < 0:
        raise ValueError("zoom_to: duration must be 0 or more")
    if at is not None:
        checks.non_negative(member, "at", at)
    if ease is not None:
        checks.choice(member, "ease", ease, _EASINGS)
    return round(duration * 1000), None if at is None else at * 1000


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

    # ---- the slide camera (feature 036) ----------------------------------

    @property
    def zoom(self) -> float:
        """How much the slide camera magnifies the whole slide: 1 shows it as it is, 2 twice as
        large about `focus`. The background stays; elements keep their positions in slide
        coordinates. Animatable with `scene.key(zoom=…)` and bindable with `scene.bind()`.
        """
        return float(self._ctx.doc.scene_camera(self._id)[0])

    @zoom.setter
    @_labelled("scene.zoom")
    def zoom(self, value) -> None:
        if isinstance(value, Expr):
            self.bind("zoom", value)
            return
        checks.positive("scene.zoom", None, value)
        self._ctx.doc.set_scene_camera(self._id, zoom=float(value))
        self._ctx.counts["changed scene"] += 1

    @property
    def focus(self):
        """The point of the slide drawn at its centre by the slide camera, as `(x, y)` in slide
        coordinates. Assign `None` to go back to the centre of the slide. Animatable with
        `scene.key(focus=…)` and bindable with `scene.bind()`.
        """
        from .geometry import Point

        x, y = self._ctx.doc.scene_camera(self._id)[1]
        return Point(float(x), float(y))

    @focus.setter
    @_labelled("scene.focus")
    def focus(self, value) -> None:
        if isinstance(value, Expr):
            self.bind("focus", value)
            return
        if value is None:
            self._ctx.doc.set_scene_camera(self._id, clear_focus=True)
        else:
            x, y = checks.point("scene.focus", None, value)
            self._ctx.doc.set_scene_camera(self._id, focus=(float(x), float(y)))
        self._ctx.counts["changed scene"] += 1

    @_labelled("scene.key")
    def key(self, zoom=None, focus=None, at=None, segment=None, ease=None) -> None:
        """Keys the slide camera's `zoom` and `focus` at `at` seconds into `segment` (the
        playhead's moment by default). Only the camera can be keyed on the scene."""
        member = "scene.key()"
        if zoom is None and focus is None:
            raise checks.wrong_value(member, None, "zoom or focus", None)
        if zoom is not None:
            checks.positive(member, "zoom", zoom)
        if focus is not None:
            focus = tuple(float(v) for v in checks.point(member, "focus", focus))
        if at is not None:
            checks.non_negative(member, "at", at)
        index = None if segment is None else _segment_position(self._ctx, self._id, segment)
        self._ctx.doc.key_scene_camera(
            self._id,
            zoom=None if zoom is None else float(zoom),
            focus=focus,
            at_ms=None if at is None else at * 1000,
            segment=index,
            ease=ease,
        )
        self._ctx.counts["changed scene"] += 1

    @_labelled("scene.bind")
    def bind(self, name: str, expr) -> None:
        """Binds the slide camera's `zoom` or `focus` to an expression in slide coordinates, such
        as `scene.bind("focus", title.ref.center)`; `None` unbinds it, keeping its value."""
        if name not in ("zoom", "focus"):
            raise AttributeError(f'scene.bind(): scene has no member "{name}"')
        text = None if expr is None else str(expr)
        self._ctx.doc.bind_scene_camera(self._id, name, text)
        self._ctx.counts["changed scene"] += 1

    def keys(self, name: str) -> list:
        """The slide camera's keyframes of `zoom` or `focus`, as `(segment, seconds, value, ease)`
        tuples."""
        if name not in ("zoom", "focus"):
            raise AttributeError(f'scene.keys(): scene has no member "{name}"')
        found = []
        for index, ms, value, ease in self._ctx.doc.scene_camera_keys(self._id, name):
            parsed = json.loads(value)
            shown = float(parsed) if isinstance(parsed, (int, float)) else tuple(parsed)
            found.append((index + 1, ms / 1000, shown, ease.replace("_", "-")))
        return found

    def _edit_camera_keys(self, member, kind, names, at, segment, amount=None, about=None, ease=None):
        """Runs one edit of the slide camera's keys, as a group's key-editing members do."""
        for name in names:
            if name not in ("zoom", "focus"):
                raise AttributeError(f'scene has no member "{name}"')
        times = None if at is None else [t * 1000 for t in checks.times(member, "at", at)]
        index = None if segment is None else _segment_position(self._ctx, self._id, segment)
        count = self._ctx.doc.edit_keys(
            self._id, "slide0", list(names), times, index, kind, amount,
            None if about is None else about * 1000, ease, True,
        )
        if not count:
            raise LookupError(f"{member}: the slide camera has no matching keyframes in that segment")
        self._ctx.counts["changed scene"] += 1

    @_labelled("scene.shift_keys")
    def shift_keys(self, by, *names, at=None, segment=None) -> None:
        """Moves the slide camera's keyframes by `by` seconds, as a group's `shift_keys()` does."""
        member = "scene.shift_keys()"
        by = checks.number(member, "by", by)
        self._edit_camera_keys(member, "shift", names, at, segment, amount=by * 1000)

    @_labelled("scene.stretch_keys")
    def stretch_keys(self, factor, *names, about=None, at=None, segment=None) -> None:
        """Scales the slide camera's keyframe times by `factor` about `about` seconds."""
        member = "scene.stretch_keys()"
        factor = checks.positive(member, "factor", factor)
        if about is not None:
            about = checks.non_negative(member, "about", about)
        self._edit_camera_keys(member, "stretch", names, at, segment, amount=factor, about=about)

    @_labelled("scene.ease_keys")
    def ease_keys(self, ease, *names, at=None, segment=None) -> None:
        """Sets how the slide camera's keyframes are approached."""
        from .timeline import _EASES

        member = "scene.ease_keys()"
        checks.choice(member, "ease", ease, _EASES)
        self._edit_camera_keys(member, "ease", names, at, segment, ease=ease)

    @_labelled("scene.clear_keys")
    def clear_keys(self, *names, at=None, segment=None) -> None:
        """Removes the slide camera's keyframes in one segment."""
        self._edit_camera_keys("scene.clear_keys()", "delete", names, at, segment)

    @_labelled("scene.zoom_to")
    def zoom_to(self, target, pad=40, fit="contain", duration=0.6, at=None, ease=None) -> None:
        """Zooms the slide camera onto `target` (an element, a tag or lines of one, or a
        reference to one) so it fills the slide, `pad` pixels in from the edges at the final
        zoom. Takes the arguments of a group's `zoom_to()`. One undo step."""
        from .members import _zoom_target

        member = "scene.zoom_to()"
        target_id, tag, lines = _zoom_target(member, self._ctx, self._id, target)
        checks.non_negative(member, "pad", pad)
        if fit not in ("contain", "width", "height"):
            raise ValueError('zoom_to: fit must be "contain", "width" or "height"')
        ms, at_ms = _camera_timing(member, duration, at, ease)
        self._ctx.doc.zoom_to(self._id, None, target_id, tag, lines, float(pad), fit, ms, at_ms, ease)
        self._ctx.counts["changed scene"] += 1

    @_labelled("scene.zoom_out")
    def zoom_out(self, duration=0.6, at=None, ease=None) -> None:
        """Zooms the slide camera back to 1× and the slide centre, with the timing of
        `zoom_to()`. One undo step."""
        ms, at_ms = _camera_timing("scene.zoom_out()", duration, at, ease)
        self._ctx.doc.zoom_out(self._id, None, ms, at_ms, ease)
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
        """An element by its name or dotted path, such as `scene["card.title"]`. Each part is a
        name, else an ID; `scene["ids.rect3"]` is the element with that ID anywhere in the scene."""
        if not isinstance(path, str):
            raise checks.wrong_type("scene[]", None, "a name or dotted path such as 'card.title'", path)
        found = None
        level = list(self.elements)
        parts = path.split(".")
        if len(parts) == 2 and parts[0] == "ids":
            if parts[1] not in self._ctx.doc.all_element_ids(self._id):
                raise LookupError(f"scene[]: no element with ID {parts[1]!r}")
            return Element(self._ctx, self._id, parts[1])
        for part in parts:
            found = next((e for e in level if e.name == part), None)
            if found is None:
                found = next((e for e in level if e._id == part), None)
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

    def _check_dashes(self, member: str, dash, dash_offset, line_cap) -> None:
        if dash is not None:
            _dash_lengths(member, "dash", dash)
        if dash_offset is not None:
            _offset_value(member, "dash_offset", dash_offset)
        if line_cap is not None:
            _line_cap(member, "line_cap", line_cap)

    def _shape(self, member: str, kind: str, x, y, name, style, **fields) -> Element:
        """Creates a shape or path. What is given is set on the element itself; the rest follows
        its style. Dashes and line ends need an outline.
        """
        checks.optional_text(member, "style", style)
        if fields.get("dash") is not None:
            fields["dash"] = list(fields["dash"])
        element = self._create(kind, x, y, name, style=style, **fields)
        dashes = ("dash", "dash_offset", "line_cap")
        if any(fields.get(d) is not None for d in dashes) and element._data().get("stroke") is None:
            raise ValueError(f"{member}: dash needs a stroke; give stroke= too")
        return element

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
        dash=None,
        dash_offset=None,
        line_cap=None,
        style=None,
    ) -> Element:
        """Creates a rectangle `w` by `h` slide pixels with its top left at `(x, y)`, or, with no
        position, placed by its parent (centered on the slide at the top level). `w` and `h` may be
        relative to the parent: `rel(0.5)`, or `"fill"` for all of it.

        `fill` and `stroke` are CSS colors or color constants (`fill` may also be a `gradient()`),
        `stroke_width` and `corner_radius` slide pixels. `dash` is a list of dash and gap lengths such as `[12, 6]` (`[]` for solid),
        `dash_offset` shifts it, and `line_cap` is `"flat"`, `"round"` or `"square"`. `style` names
        a style (`project.styles`); without it the built-in `shape` style applies. Values given
        here are set on the element itself, and the rest follow its style. `name` gives the element
        a name.
        """
        _position("Rect()", x, y)
        w = _length("Rect()", "w", w)
        h = _length("Rect()", "h", h)
        fill = checks.optional_fill("Rect()", "fill", fill)
        checks.optional_color("Rect()", "stroke", stroke)
        if stroke_width is not None:
            checks.non_negative("Rect()", "stroke_width", stroke_width)
        if corner_radius is not None:
            checks.non_negative("Rect()", "corner_radius", corner_radius)
        checks.name("Rect()", "name", name)
        self._check_dashes("Rect()", dash, dash_offset, line_cap)
        return self._shape(
            "Rect()", "rect", x, y, name, style, w=w, h=h, fill=fill, stroke_color=stroke,
            stroke_width=stroke_width, corner_radius=corner_radius, dash=dash,
            dash_offset=dash_offset, line_cap=line_cap,
        )

    @_labelled('Ellipse()')
    def Ellipse(
        self, x=None, y=None, w=200, h=100, fill=None, stroke=None, stroke_width=None, name=None,
        dash=None, dash_offset=None, line_cap=None, style=None,
    ) -> Element:
        """Creates an ellipse in a box `w` by `h` slide pixels with top left `(x, y)`, or placed by
        its parent when no position is given.

        `fill` and `stroke` are CSS colors (`fill` may also be a `gradient()`) and `stroke_width`
        is in slide pixels. `dash`,
        `dash_offset` and `line_cap` set the outline's dashes and line ends, and `style` names a
        style, as on `Rect()`.
        """
        _position("Ellipse()", x, y)
        w = _length("Ellipse()", "w", w)
        h = _length("Ellipse()", "h", h)
        fill = checks.optional_fill("Ellipse()", "fill", fill)
        checks.optional_color("Ellipse()", "stroke", stroke)
        if stroke_width is not None:
            checks.non_negative("Ellipse()", "stroke_width", stroke_width)
        checks.name("Ellipse()", "name", name)
        self._check_dashes("Ellipse()", dash, dash_offset, line_cap)
        return self._shape(
            "Ellipse()", "ellipse", x, y, name, style, w=w, h=h, fill=fill, stroke_color=stroke,
            stroke_width=stroke_width, dash=dash, dash_offset=dash_offset, line_cap=line_cap,
        )

    @_labelled('Line()')
    @_content_sized
    def Line(
        self, x=None, y=None, x2=200, y2=0, stroke=None, stroke_width=None, name=None,
        dash=None, dash_offset=None, line_cap=None, style=None,
    ) -> Element:
        """Creates a line from `(x, y)` to `(x2, y2)`, with a `stroke` color and `stroke_width`: a path
        with two corner nodes and no heads. Set `end_head` to turn it into an arrow. `dash`,
        `dash_offset` and `line_cap` set its dashes and line ends, and `style` names a style, as on
        `Rect()`; without it the built-in `line` style applies.

        With no `(x, y)`, the line runs from its own origin to `(x2, y2)` and is placed by its parent.
        """
        _position("Line()", x, y)
        checks.number("Line()", "x2", x2)
        checks.number("Line()", "y2", y2)
        checks.optional_color("Line()", "stroke", stroke)
        checks.optional_positive("Line()", "stroke_width", stroke_width)
        checks.name("Line()", "name", name)
        self._check_dashes("Line()", dash, dash_offset, line_cap)
        ox, oy = (0, 0) if x is None else (x, y)
        shape = {"closed": False, "nodes": [{"x": 0, "y": 0}, {"x": x2 - ox, "y": y2 - oy}]}
        return self._shape(
            "Line()", "path", x, y, name, style, shape=shape, stroke_color=stroke,
            stroke_width=stroke_width, dash=dash, dash_offset=dash_offset, line_cap=line_cap,
        )

    @_labelled("Path()")
    @_content_sized
    def Path(
        self, nodes, closed=False, x=None, y=None, fill=None, stroke=None, stroke_width=None, name=None,
        dash=None, dash_offset=None, line_cap=None, style=None,
    ) -> Element:
        """Creates a Bézier path through `nodes`, each a point `(x, y)` for a corner or a `Node`.

        Positions are relative to `(x, y)`, the path's origin on the slide; with no `(x, y)` the path
        is placed by its parent. A `closed` path joins its
        last node to its first, and only a closed path shows its `fill`, a color or a `gradient()`.
        `dash`, `dash_offset` and
        `line_cap` set the outline's dashes and line ends, and `style` names a style, as on
        `Rect()`. Without it, an open path uses the built-in `line` style and a closed one `shape`.
        """
        member = "Path()"
        shape = {"closed": checks.boolean(member, "closed", closed), "nodes": _nodes_json(member, nodes)}
        _position(member, x, y)
        fill = checks.optional_fill(member, "fill", fill)
        checks.optional_color(member, "stroke", stroke)
        checks.optional_positive(member, "stroke_width", stroke_width)
        checks.name(member, "name", name)
        self._check_dashes(member, dash, dash_offset, line_cap)
        return self._shape(
            member, "path", x, y, name, style, shape=shape, fill=fill, stroke_color=stroke,
            stroke_width=stroke_width, dash=dash, dash_offset=dash_offset, line_cap=line_cap,
        )

    @_labelled("Arrow()")
    @_content_sized
    def Arrow(
        self,
        start,
        end,
        start_head=None,
        end_head=None,
        head_size=None,
        stroke=None,
        stroke_width=None,
        curve=None,
        name=None,
        dash=None,
        dash_offset=None,
        line_cap=None,
        style=None,
    ) -> Element:
        """Creates an arrow from `start` to `end`: a path with heads whose body stretches between its
        two ends.

        Each end is a point `(x, y)`. Heads are `none`, `triangle`, `chevron`
        or `dot`, `head_size` slide pixels long. `curve` bends the arrow to the left of its direction
        by that fraction of its length (negative bends right). `dash`, `dash_offset` and `line_cap`
        set the body's dashes and line ends, as on `Rect()`; heads are always solid. An arrow takes
        what is not given from its `style`, if one is named, and from the built-in `arrow` style,
        which has an end head.
        """
        member = "Arrow()"
        start = checks.point(member, "start", start)
        end = checks.point(member, "end", end)
        if start_head is not None:
            checks.choice(member, "start_head", start_head, HEAD_STYLES)
        if end_head is not None:
            checks.choice(member, "end_head", end_head, HEAD_STYLES)
        checks.optional_positive(member, "head_size", head_size)
        checks.optional_color(member, "stroke", stroke)
        checks.optional_positive(member, "stroke_width", stroke_width)
        checks.optional_number(member, "curve", curve)
        checks.name(member, "name", name)
        self._check_dashes(member, dash, dash_offset, line_cap)
        start_point = start if _is_point(start) else (0, 0)
        end_point = end if _is_point(end) else start_point
        return self._shape(
            member, "path", start_point[0], start_point[1], name, style,
            arrow=True, end=[end_point[0], end_point[1]], shape=_curved_body(curve),
            stroke_color=stroke, stroke_width=stroke_width, start_head=start_head,
            start_head_size=head_size, end_head=end_head, end_head_size=head_size, dash=dash,
            dash_offset=dash_offset, line_cap=line_cap,
        )

    @_labelled('Text()')
    @_content_sized
    def Text(
        self, markup, x=None, y=None, font=None, size=None, weight=None, italic=None, color=None,
        name=None, style=None,
    ) -> Element:
        """Creates a text element from `markup` with its top left at `(x, y)`, or, with no position,
        placed by its parent (centered on the slide at the top level).

        `font`, `size`, `weight`, `italic` and `color` set the look of the whole text on the element
        itself: `Text("Results", size=72, weight="bold")`. What is not given comes from `style`;
        without it the built-in `text` style applies. Markup is plain words plus
        `<text color='red' size='60' font='…' weight='bold' italic='true'>…</text>` spans, for a
        part of the text, and `«name:…»` tags. Break lines with newlines.
        """
        checks.text("Text()", "markup", markup)
        _position("Text()", x, y)
        looks = _text_looks("Text()", font=font, size=size, weight=weight, italic=italic, color=color)
        checks.name("Text()", "name", name)
        checks.optional_text("Text()", "style", style)
        return self._create("text", x, y, name, style=style, markup=markup, **looks)

    @_labelled('Code()')
    @_content_sized
    def Code(
        self, source, language="text", x=None, y=None, theme=None, font=None, size=None,
        weight=None, italic=None, color=None, name=None, style=None,
    ) -> Element:
        """Creates a highlighted code element at `(x, y)`, or placed by its parent when no position
        is given.

        `language` picks the highlighting (`text` for none). `theme`, `font`, `size`, `weight`,
        `italic` and `color` are set on the element itself; what is not given comes from `style`,
        and without it from the built-in `code` style. Highlighting colors win over `color`, which
        shows where the theme gives none. Mark parts with `«name:…»` tags to point at them later.
        """
        checks.text("Code()", "source", source)
        checks.text("Code()", "language", language)
        _position("Code()", x, y)
        checks.optional_text("Code()", "theme", theme)
        looks = _text_looks("Code()", font=font, size=size, weight=weight, italic=italic, color=color)
        checks.name("Code()", "name", name)
        checks.optional_text("Code()", "style", style)
        return self._create(
            "code", x, y, name, style=style, source=source, language=language, theme=theme, **looks,
        )

    @_labelled('Math()')
    @_content_sized
    def Math(self, source, x=None, y=None, size=None, color=None, name=None, style=None) -> Element:
        """Creates a formula from `source`, Typst math syntax such as `"x = sqrt(b^2 - 4 a c)"`, with
        its top left at `(x, y)`, or, with no position, placed by its parent (centered on the slide
        at the top level).

        `source` is what goes between `$…$` in a Typst document; write its line break `\\` in a
        Python string. Source that does not typeset is refused. `size` and `color` are set on the
        element itself; what is not given comes from `style`, and without it from the built-in
        `text` style.
        """
        checks.text("Math()", "source", source)
        _position("Math()", x, y)
        looks = _text_looks("Math()", size=size, color=color)
        checks.name("Math()", "name", name)
        checks.optional_text("Math()", "style", style)
        return self._create("math", x, y, name, style=style, source=source, **looks)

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
        (a function registered with `@ff.component`, or its name) builds from `params` and a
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
        found = generator if isinstance(generator, str) else getattr(generator, "__fairyflow_component__", None)
        registered = components.REGISTRY.get(found) if found else None
        if registered is None:
            raise LookupError(
                f"no component generator named {found or generator!r}; "
                "register one with @ff.component"
            )
        unknown = sorted(set(params) - {p.name for p in registered.params})
        if unknown:
            raise TypeError(f"{found} has no parameter {unknown[0]!r}")
        stored = [
            _param_json(found, p.name, p.type, params.get(p.name, p.default), p.range, p.choices)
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


# Names this module uses only while its code runs, from modules that also need it: the
# package gives them to it once every module is loaded (see `__init__.py`).
_LATE = {
    "collection": ('Collection', '_arrange', '_flatten_checked', '_free_name', '_grid', '_group',),
    "element": ('Element',),
    "timeline": ('Segments', '_segment_position',),
}
