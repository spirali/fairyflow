"""The project's styles, as `project.styles`."""

from __future__ import annotations

import json
import typing

from .. import checks
from ..gradient import Gradient

from ._common import _labelled, _number

if typing.TYPE_CHECKING:  # what `_LATE` hands over at run time, and names only annotations use
    from ._common import Context
    from .element import Element


def _style_data(ctx: Context) -> dict:
    """Every style by name, built-in ones first, then in file order."""
    return {style["name"]: style for style in json.loads(ctx.doc.project_json())["styles"]}


def _changing(ctx: Context, action):
    """Runs a change of the styles and counts it, if it changed something."""
    before = ctx.doc.op_count()
    result = action()
    if ctx.doc.op_count() != before:
        ctx.counts["changed setting"] += 1
    return result


def _shown(value):
    """A stored property value as the console shows it."""
    if isinstance(value, dict) and "linear" in value:
        return Gradient.from_json(value)
    if checks.is_number(value):
        return _number(value)
    if isinstance(value, list):
        return [_number(v) for v in value]
    return value


def _stored(member: str, name: str, value) -> str:
    """A property value as JSON, refusing what no style property can hold."""
    if name == "dash" and value is None:
        value = []
    if isinstance(value, Gradient):
        if name != "fill":
            checks._not_a_gradient(member, None, value)
        value = value.to_json()
    if isinstance(value, tuple):
        value = list(value)
    try:
        return json.dumps(value, allow_nan=False)
    except (TypeError, ValueError):
        raise checks.wrong_type(member, None, "a color, a number, text or a list", value) from None


def _style_name(member: str, argument: str, value) -> str | None:
    """A style given by name or as a style object, or `None`."""
    if value is None:
        return None
    if isinstance(value, Style):
        return value._name
    return checks.text(member, argument, value)


def _property(name: str, doc: str):
    def getter(self):
        return _shown(self._data()["props"].get(name))

    @_labelled(lambda self: f"project.styles.{self._name}.{name}")
    def setter(self, value):
        stored = _stored(f"project.styles.{self._name}.{name}", name, value)
        _changing(self._ctx, lambda: self._ctx.doc.set_style_prop(self._name, name, stored))

    @_labelled(lambda self: f"project.styles.{self._name}.{name}")
    def deleter(self):
        _changing(self._ctx, lambda: self._ctx.doc.set_style_prop(self._name, name, None))

    return property(getter, setter, deleter, doc=doc)


class Style:
    """A style, such as `project.styles.connector`: a named set of appearance properties that
    elements share. A property reads as the value the style sets, or `None` when the style leaves
    it to its `base` or the built-in style. Assign a value to set it, and `del` it to inherit it
    again. Color properties take a color constant's name, and number and dash properties a number
    or dash constant's name.
    """

    __slots__ = ("_ctx", "_name")

    def __init__(self, ctx: Context, name: str):
        object.__setattr__(self, "_ctx", ctx)
        object.__setattr__(self, "_name", name)

    def _data(self) -> dict:
        found = _style_data(self._ctx).get(self._name)
        if found is None:
            raise LookupError(f"project.styles has no {self._name}")
        return found

    @property
    def name(self) -> str:
        """The style's name. Change it with `rename()`."""
        return self._name

    @property
    def base(self) -> str | None:
        """The style this one takes its unset properties from, or `None` for the built-in style of
        each element's kind. Built-in styles have none.
        """
        return self._data()["base"]

    @base.setter
    @_labelled(lambda self: f"project.styles.{self._name}.base")
    def base(self, value) -> None:
        base = _style_name(f"project.styles.{self._name}.base", None, value)
        _changing(self._ctx, lambda: self._ctx.doc.set_style_base(self._name, base))

    @property
    def chain(self) -> list[str]:
        """This style, its base, its base's base and so on, nearest first."""
        self._data()
        return self._ctx.doc.style_chain(self._name)

    @_labelled(lambda self: f"project.styles.{self._name}.rename()")
    def rename(self, name: str) -> None:
        """Renames the style. The elements that use it and the styles based on it follow."""
        checks.text("rename()", "name", name)
        _changing(self._ctx, lambda: self._ctx.doc.rename_style(self._name, name))
        object.__setattr__(self, "_name", name)

    @_labelled(lambda self: f"project.styles.{self._name}.delete()")
    def delete(self) -> None:
        """Deletes the style. Nothing changes how it looks: elements that used it get its values
        as their own, and styles based on it take them over. The same as
        `del project.styles.name`.
        """
        _changing(self._ctx, lambda: self._ctx.doc.delete_style(self._name))

    @_labelled(lambda self: f"project.styles.{self._name}.update_from()")
    def update_from(self, element: Element) -> None:
        """Moves what is set on `element`, which uses this style, into the style: "Update style
        from selection". Every other element using the style follows.
        """
        checks.element_of("update_from()", "element", element, Element)
        _changing(
            self._ctx,
            lambda: self._ctx.doc.update_style_from(self._name, element._scene, element._id),
        )

    fill = _property("fill", 'The fill of shapes: a color, a `gradient()`, or `"none"` for no fill.')
    stroke_color = _property("stroke_color", "The outline color of shapes and lines.")
    stroke_width = _property("stroke_width", "The outline width in slide pixels; 0 is no outline.")
    dash = _property("dash", "The dash pattern, such as `[12, 6]`; `[]` is solid.")
    dash_offset = _property("dash_offset", "How far along its dash pattern an outline starts.")
    line_cap = _property("line_cap", 'How line ends are drawn: `"flat"`, `"round"` or `"square"`.')
    corner_radius = _property("corner_radius", "A rectangle's corner radius in slide pixels.")
    start_head = _property("start_head", "The head at an open path's start, such as `\"dot\"`.")
    start_head_size = _property("start_head_size", "The length of the head at the start.")
    end_head = _property("end_head", "The head at an open path's end, such as `\"triangle\"`.")
    end_head_size = _property("end_head_size", "The length of the head at the end.")
    font = _property("font", "The font family of text and code. Never read as a constant's name.")
    size = _property("size", "The font size of text and code in slide pixels.")
    weight = _property("weight", "The font weight of text and code, from 1 to 1000.")
    italic = _property("italic", "Whether text and code are italic.")
    color = _property("color", "The color of text and code.")
    theme = _property("theme", "The highlighting theme of code.")

    def __setattr__(self, name, value):
        if not isinstance(getattr(type(self), name, None), property):
            raise AttributeError(f"project.styles.{self._name}: {name} is not a style property")
        object.__setattr__(self, name, value)

    def __eq__(self, other) -> bool:
        return isinstance(other, Style) and other._name == self._name

    def __hash__(self) -> int:
        return hash(self._name)

    def __repr__(self) -> str:
        data = self._data()
        values = dict(data["props"])
        if data["base"] is not None:
            values = {"base": data["base"], **values}
        listed = ", ".join(f"{k}={_shown(v)!r}" for k, v in values.items())
        return f"<style {self._name}: {listed or 'nothing set'}>"


class Styles:
    """The project's styles from project.toml: `project.styles.connector` or
    `project.styles["connector"]`. Iterating gives their names, built-in ones first. The built-in
    styles `shape`, `line`, `arrow`, `text` and `code` give elements their look when they name no
    other style.
    """

    __slots__ = ("_ctx",)

    def __init__(self, ctx: Context):
        object.__setattr__(self, "_ctx", ctx)

    def _find(self, name: str) -> Style:
        names = list(_style_data(self._ctx))
        if name not in names:
            raise AttributeError(f"project.styles has no {name}; it has {names or 'none'}")
        return Style(self._ctx, name)

    def __getattr__(self, name):
        if name.startswith("_"):
            raise AttributeError(name)
        return self._find(name)

    def __getitem__(self, name) -> Style:
        return self._find(checks.text("project.styles[]", None, name))

    def __setattr__(self, name, value):
        raise AttributeError(
            f"project.styles.{name}: make a style with project.styles.new({name!r})"
        )

    def __delattr__(self, name):
        self._find(name).delete()

    def __delitem__(self, name):
        self.__getitem__(name).delete()

    @_labelled("project.styles.new()")
    def new(self, name: str, base=None, **properties) -> Style:
        """Adds a style called `name`, based on the style `base` if given, with the properties
        given, such as `project.styles.new("connector", base="line", stroke_width=4)`.
        """
        member = "project.styles.new()"
        checks.text(member, "name", name)
        base = _style_name(member, "base", base)
        stored = {
            key: json.loads(_stored(member, key, value)) for key, value in properties.items()
        }
        _changing(self._ctx, lambda: self._ctx.doc.new_style(name, base, json.dumps(stored)))
        return Style(self._ctx, name)

    @_labelled("project.styles.from_element()")
    def from_element(self, element: Element, name: str) -> Style:
        """Makes a style called `name` of what is set on `element`, based on the element's style,
        and gives the element that style, so it looks the same: "New style from selection".
        """
        member = "project.styles.from_element()"
        checks.element_of(member, "element", element, Element)
        checks.text(member, "name", name)
        _changing(
            self._ctx, lambda: self._ctx.doc.new_style_from(element._scene, element._id, name)
        )
        return Style(self._ctx, name)

    def __iter__(self):
        return iter(_style_data(self._ctx))

    def __contains__(self, name):
        return name in _style_data(self._ctx)

    def __len__(self):
        return len(_style_data(self._ctx))

    def __repr__(self):
        return f"<project.styles: {', '.join(_style_data(self._ctx))}>"


# Names this module uses only while its code runs, from modules that also need it: the
# package gives them to it once every module is loaded (see `__init__.py`).
_LATE = {
    "element": ('Element',),
}
