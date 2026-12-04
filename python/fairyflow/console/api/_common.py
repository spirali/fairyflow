"""Helpers shared by the console API: labelled errors, the console context, constants."""

from __future__ import annotations

from collections import Counter
import functools
import json
import re
import typing

from .. import checks, functions
from ..expr import rel
from fairyflow import _native

if typing.TYPE_CHECKING:  # what `_LATE` hands over at run time, and names only annotations use
    from .geometry import Point


SLIDE = "$slide"


_CLIP_PARTS = ("clip_left", "clip_top", "clip_right", "clip_bottom")
_TRANSFORM_DEFAULTS = {
    "scale_x": 1, "scale_y": 1, "rotation": 0, "opacity": 1,
    "clip_left": 0, "clip_top": 0, "clip_right": 0, "clip_bottom": 0,
}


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
                # A core refusal already starts with the member's own name (`weight: …`).
                member = text.rsplit(".", 1)[-1].removesuffix("()")
                if message.startswith((text, f"{member}:")):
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


HEAD_STYLES = tuple(_native.HEAD_STYLES)


_NO_HEAD = {"style": "none", "size": _native.DEFAULT_HEAD_SIZE}


_DEFAULT_GAP = 8


def _union(boxes) -> tuple[float, float, float, float]:
    """The left, top, right and bottom of boxes given as `(x, y, w, h)`."""
    return (
        min(b[0] for b in boxes),
        min(b[1] for b in boxes),
        max(b[0] + b[2] for b in boxes),
        max(b[1] + b[3] for b in boxes),
    )


def _is_point(value) -> bool:
    if isinstance(value, Point):
        return True
    return (
        isinstance(value, (tuple, list))
        and len(value) == 2
        and all(checks.is_number(v) for v in value)
    )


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
        self.side_effects: list[dict] = []
        self.created: set[tuple[str, str]] = set()
        self.request: str | None = None
        self.open_scene: str | None = None
        self.selection: list[tuple[str, str]] | None = None
        # How the code loaded, when the command ran `reload_prologue()` (feature 029).
        self.code_load: dict | None = None
        # Set for a command that is only tried out, which must not act outside the document.
        self.dry_run = False

    def begin(self, doc) -> None:
        self.doc = doc
        # Color arguments are checked against the color constants, so errors name the argument.
        constants = json.loads(doc.project_json())["constants"]
        checks.project_colors = {
            name for name, value in constants if isinstance(value, dict) and "color" in value
        }
        self.counts = Counter()
        self.touched = []
        self.side_effects = []
        self.created = set()
        self.request = None
        self.open_scene = None
        self.selection = None
        self.code_load = None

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


# Names this module uses only while its code runs, from modules that also need it: the
# package gives them to it once every module is loaded (see `__init__.py`).
_LATE = {
    "geometry": ('Point',),
}
