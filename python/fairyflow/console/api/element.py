"""The element of a slide, as the console sees it."""

from __future__ import annotations

import json
import typing

from .. import checks, expr as expressions
from ..expr import Bound, Const, Expr, Keys, fill

from ._common import _element_label, _labelled, _number
from ._fields import CONTAINERS, GROUPS, RUNS, _BINDABLE, _HALF, _SHAPES, _align_value, _dash_field, _dash_offset_field, _field, _font_name, _line_cap_field, _paint_field, _shown_kind, _stroke_field, _stroke_part, _style_field, _with_component_box
from .geometry import Part, _BOX_EDGES, _Boxed
from .members import _ComponentMembers, _KeyMembers, _LifetimeMembers, _PathMembers, _TransformMembers, _ZoomMembers

if typing.TYPE_CHECKING:  # what `_LATE` hands over at run time, and names only annotations use
    from ._common import Context
    from .collection import Collection, _copy_to, _copy_to_clipboard, _cut, _duplicate, _reorder, _siblings, _ungroup
    from .project import Slide
    from .scene import SceneRef
    from .styles import Style
    from .variables import Vars


# The appearance properties a style gives, as `inherit()` names them.
_APPEARANCE = (
    "fill", "stroke_color", "stroke_width", "dash", "dash_offset", "line_cap", "corner_radius",
    "start_head", "start_head_size", "end_head", "end_head_size", "font", "size", "weight",
    "italic", "color", "theme",
)


def _no_math_member(member: str) -> str:
    return f"{member}: math elements have no {member}"


def _shown_value(value):
    """A property set on an element, as the console shows it."""
    if checks.is_number(value):
        return _number(value)
    return [_number(v) for v in value] if isinstance(value, list) else value


class Element(_PathMembers, _ComponentMembers, _TransformMembers, _ZoomMembers, _LifetimeMembers, _KeyMembers, _Boxed):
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
            if kind == "math":
                raise AttributeError(_no_math_member(member))
            raise AttributeError(f"a {kind} has no {member}")
        return data

    def _write(self, action: str = "changed", **changes) -> None:
        self._ctx.doc.set_fields(self._scene, self._id, json.dumps(changes))
        self._ctx.touch(self._scene, self._id, action)

    def _box(self):
        return self._ctx.doc.bounds(self._scene, self._id)

    def _label(self) -> str:
        return self._id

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
    def style(self) -> str | None:
        """The style the element takes its appearance from, such as `"connector"`, or `None` for
        the built-in style of its kind. Set a style's name, or `None`; what is set on the element
        itself stays.
        """
        return self._styled("style").get("style")

    @style.setter
    @_labelled(_element_label("style", False))
    def style(self, value) -> None:
        self._styled("style")
        name = value.name if isinstance(value, Style) else value
        if name is not None:
            checks.text(f"{self._id}.style", None, name)
        self._restyle(lambda: self._ctx.doc.set_element_style(self._scene, [self._id], name))

    @property
    def overrides(self) -> dict:
        """The appearance properties set on the element itself, such as `{"stroke_width": 6}`.
        Everything else comes from its style. Read-only: set a member, or clear one with
        `inherit()`.
        """
        own = self._styled("overrides").get("own", {})
        return {name: _shown_value(value) for name, value in own.items()}

    @_labelled(_element_label("inherit", True))
    def inherit(self, *members: str) -> None:
        """Clears properties set on the element, so it takes them from its style again:
        `rect1.inherit("stroke_width")`, or `rect1.inherit()` for all of them. A keyed or bound
        property is refused.
        """
        self._styled("inherit")
        for member in members:
            checks.choice(f"{self._id}.inherit()", "members", member, _APPEARANCE)
        self._restyle(lambda: self._ctx.doc.inherit(self._scene, [self._id], list(members)))

    def _styled(self, member: str) -> dict:
        """The element's data, refusing images and containers, which have no style."""
        data = self._data()
        if data["kind"] not in ("rect", "ellipse", "path", "text", "code", "math"):
            raise AttributeError(f"{self._id}.{member}: {_shown_kind(data)}s have no style")
        return data

    def _restyle(self, change) -> None:
        before = self._ctx.doc.op_count()
        change()
        if self._ctx.doc.op_count() != before:
            self._ctx.touch(self._scene, self._id, "changed")

    corner_radius = _field("corner_radius", ("rect",), doc="A rectangle's corner radius in slide pixels.", check=checks.non_negative)

    fill = _paint_field(doc='The fill of a rectangle, ellipse or path: a CSS color such as `"red"` or `"#968ae0"`, or a\n`gradient()`. `None` means no fill. Animatable with `key()`.')

    stroke = _stroke_field(_SHAPES, doc='The outline as `(color, width)`, or `None` for no outline. Rectangles, ellipses and paths (lines and\narrows are paths); without one no heads are drawn.\nThe color and width animate separately as `stroke_color` and `stroke_width`. Its dashes and line ends\nare `dash`, `dash_offset` and `line_cap`; replacing the color and width keeps them, and `None` removes\nthem with the stroke.')

    stroke_color = _stroke_part("stroke_color", "The outline's color, on its own: setting it leaves the width as it is, and gives an element\nwithout an outline one. `None` is read when there is no outline. Animatable with `key()`.", checks.color, lambda value: value)

    stroke_width = _stroke_part("stroke_width", "The outline's width in slide pixels, on its own: setting it leaves the color as it is, and 0\nis no outline. `None` is read when there is no outline. Animatable with `key()`.", checks.non_negative, _number)

    dash = _dash_field()

    dash_offset = _dash_offset_field()

    line_cap = _line_cap_field()

    markup = _field("markup", ("text",), doc="A text element's markup: words, `<text color=… size=… font=… weight=… italic=…>` spans and\n`«name:…»` tags. Write `\\<`, `\\«` and `\\»` for the characters themselves.", check=checks.text)

    source = _field("source", ("code", "math"), doc="A code element's source code, with `«name:…»` tags marking parts to point at. A math\nelement's formula in Typst math syntax, used as written; source that does not typeset is refused.", check=checks.text)

    language = _field("language", ("code",), doc="A code element's language for highlighting, such as `python` or `rust`, or `text` for none.", check=checks.text)

    theme = _style_field("theme", ("code",), doc="A code element's highlighting theme, such as `base16-ocean.dark` or `InspiredGitHub`.", check=_font_name)

    font = _style_field("font", ("text", "code"), doc="The font family of a text or code element, such as `\"DejaVu Sans\"`, or a generic family\n(`sans-serif`, `monospace`, …) that `[fonts]` can map to a font. Spans in a text's\nmarkup override it.", check=_font_name)

    size = _with_component_box(_style_field("size", ("text", "code", "math"), doc="The font size of a text, code or math element in slide pixels. Spans in a text's markup override it.", check=checks.positive))

    weight = _style_field("weight", ("text", "code"), doc='The font weight of a text or code element, from 1 to 1000: 400 is normal and 700 bold, and\n`"normal"` and `"bold"` may be given by name. Spans in a text\'s markup override it.', check=checks.weight)

    italic = _style_field("italic", ("text", "code"), doc="Whether a text or code element is italic, `True` or `False`. Spans in a text's markup override it.", check=checks.boolean)

    color = _style_field("color", ("text", "code", "math"), doc='The color of a text, code or math element, as a CSS color such as `"red"` or `"#f5c542"`. Spans in a\ntext\'s markup override it, as colors set in a formula\'s source do. In code, highlighting colors\nwin: the color applies where the theme gives none, such as plain-text code.', check=checks.color)

    @property
    def baseline(self):
        """The y position of a formula's main baseline (its first line's) on the slide. Math
        elements and tags have one; in an expression, use `el.ref.baseline`."""
        self._data_of(("math",), "baseline")
        return _number(self._ctx.doc.formula_baseline(self._scene, self._id)[0])

    @property
    def ascent(self):
        """The distance from the top of a formula down to its baseline, in slide pixels.
        `m.y = t.ref.tag("x").baseline - m.ref.ascent` puts it on a text's baseline."""
        self._data_of(("math",), "ascent")
        return _number(self._ctx.doc.formula_baseline(self._scene, self._id)[1])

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
        for element, member in dropped:
            self._ctx.side_effects.append(
                {"kind": "binding_dropped", "element": element, "member": member}
            )
        if dropped:
            self._ctx.counts["removed the binding of"] += len({element for element, _ in dropped})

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
        # Only reached when `name` is not a member: a child of this group by that name, else by
        # that ID (as the console's own names go, names first).
        if not name.startswith("_") and name not in ("children",):
            try:
                kind = self._data()["kind"]
                # A member another kind has: say so, rather than that there is no such name.
                if kind == "math" and isinstance(getattr(type(self), name, None), property):
                    raise AttributeError(_no_math_member(name))
                if kind in CONTAINERS:
                    children = self.children
                    for child in children:
                        if child.name == name:
                            return child
                    for child in children:
                        if child._id == name:
                            return child
            except (LookupError, ValueError, KeyError):
                pass
        raise AttributeError(f"'{type(self).__name__}' object has no attribute '{name}'")

    @property
    def full_name(self) -> str:
        """The element's name with its groups' names, from the top of the scene: `card.title`.
        An element on the way with no name makes it `ids.rect3`, the element's ID. (`path` is an
        image's file.)"""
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

    @_labelled(_element_label("place", True))
    def place(self, x, y) -> None:
        """Fixes the element at `(x, y)` in slide pixels, replacing any binding."""
        checks.number(f"{self._id}.place()", "x", x)
        checks.number(f"{self._id}.place()", "y", y)
        self._ctx.doc.place(self._scene, self._id, x, y)
        self._ctx.touch(self._scene, self._id, "moved")

    @_labelled(_element_label("move", True))
    def move(self, dx, dy) -> None:
        """Moves the element by `dx`, `dy` slide pixels, as dragging it on the canvas does.

        Where an expression holds the position, the move changes the number at the end of the
        expression, so the element still follows its target: `title.y + 50` moved down by 30
        becomes `title.y + 80`. An expression with no such number is left as it is, and the element
        stays on that axis. A pinned path moves whole, except an end that an expression holds.
        """
        checks.number(f"{self._id}.move()", "dx", dx)
        checks.number(f"{self._id}.move()", "dy", dy)
        self._ctx.doc.move_by(self._scene, [self._id], dx, dy)
        self._ctx.touch(self._scene, self._id, "moved")

    @_labelled(_element_label("expand", True))
    def expand(self) -> None:
        """Makes the element fill its parent: `w` and `h` become `"fill"` and it is placed at
        `(0, 0)` of its parent, the parent's top left corner (the slide's, at the top level),
        wherever the parent is. For rectangles, ellipses, images and groups; other elements take
        their size from their content. A child of a row or column cannot expand: its position comes
        from the run; use stretch across instead.
        """
        kind = self._data()["kind"]
        if kind not in ("rect", "ellipse", "image", "group"):
            raise AttributeError(f"a {kind}'s size comes from its content, so it cannot expand")
        parents = []
        parent = self.parent
        while parent is not None:
            parents.append(parent)
            parent = parent.parent
        # Inside a component, the first edit below is refused with the component's reason.
        in_component = any(p.kind == "component" for p in parents)
        if parents and not in_component and parents[0].direction is not None:
            raise ValueError("In a row or column, use stretch across instead.")
        self.w = "fill"
        self.h = "fill"
        self._ctx.doc.place_in_parent(self._scene, self._id, 0, 0)
        self._ctx.touch(self._scene, self._id, "moved")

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
        self._ctx.doc.move_by(self._scene, [self._id], dx, dy)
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


def _bindable(name: str, *keys: str) -> None:
    """Lets a setter of `Element` take an expression, and releases an expression that a plain
    value replaces."""
    original = getattr(Element, name)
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
    ("clip_left", ()), ("clip_top", ()), ("clip_right", ()), ("clip_bottom", ()),
    ("fill", ()), ("gap", ()), ("padding", ()), ("scale", ("scale_x", "scale_y")),
    ("pivot", ()), ("dash_offset", ()), ("zoom", ()), ("focus", ()),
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


# Names this module uses only while its code runs, from modules that also need it: the
# package gives them to it once every module is loaded (see `__init__.py`).
_LATE = {
    "collection": ('Collection', '_copy_to', '_copy_to_clipboard', '_cut', '_duplicate', '_reorder', '_siblings', '_ungroup',),
    "project": ('Slide',),
    "scene": ('SceneRef',),
    "styles": ('Style',),
    "variables": ('Vars',),
}
