"""The project, the slide, and the names the console starts with."""

from __future__ import annotations

import contextlib
import json
import sys
import typing
from pathlib import Path as _Path

from .. import checks
from ..expr import Expr, expr, ff, fill, rel
from ..gradient import Gradient, gradient
from fairyflow._live import Live as _Live

from ._common import _labelled
from .export import _export_bindings
from .geometry import _Boxed
from .paths import Node

if typing.TYPE_CHECKING:  # what `_LATE` hands over at run time, and names only annotations use
    from ._common import Context
    from .collection import Collection, _paste_function
    from .element import Element
    from .scene import SceneRef, Scenes
    from .styles import Styles
    from .timeline import Playhead
    from .variables import Constants, Vars


class Project:
    """The open project, as `project`."""
    __slots__ = ("_ctx",)

    def __init__(self, ctx: Context):
        self._ctx = ctx

    @property
    def constants(self) -> Constants:
        """The project's `[constants]` from project.toml, read-only. A color constant reads as an
        `ff.color(...)`, a point as `(x, y)` and a dash pattern as a list of lengths.
        """
        return Constants(self._ctx)

    @property
    def styles(self) -> Styles:
        """The project's styles from project.toml, such as `project.styles.connector`."""
        return Styles(self._ctx)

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
        return json.loads(self._ctx.doc.project_json())["background"]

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
        """Opens prologue.py in the editor once the command has finished. Saving it there reloads
        the project's code, as saving it anywhere does, once the project is trusted.
        """
        self._ctx.request = "edit_prologue"

    def setup_code_editor(self) -> None:
        """Writes `pyrightconfig.json` in the project, so that code editors that use Pyright (VS
        Code, Neovim, Zed, Helix) find the `fairyflow` package and complete its names. Nothing else
        is written, running it again changes nothing, and an existing file with other content is
        left as it is.
        """
        if self._ctx.dry_run:
            return
        folder = _Path(self._ctx.doc.project_root())
        # The folder that holds the `fairyflow` package.
        package = _Path(__file__).resolve().parents[3]
        wanted = {
            "extraPaths": [str(package)],
            "pythonVersion": f"{sys.version_info.major}.{sys.version_info.minor}",
        }
        text = json.dumps(wanted, indent=2, sort_keys=True) + "\n"
        path = folder / "pyrightconfig.json"
        try:
            with path.open("x", encoding="utf-8") as file:
                file.write(text)
        except FileExistsError:
            if path.read_bytes() != text.encode():
                raise ValueError(
                    "project.setup_code_editor(): pyrightconfig.json already exists with other "
                    f"content, so it was left as it is. It would be written as:\n{text}"
                ) from None
            print("pyrightconfig.json is already set up.")
            return
        print(
            "Wrote pyrightconfig.json: code editors that use Pyright (VS Code, Neovim, Zed, "
            "Helix) now\nfind the fairyflow package. Running this again changes nothing."
        )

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
    ff._ctx = ctx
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
        "ff": ff,
        "fill": fill,
        "rel": rel,
        "gradient": gradient,
        "Gradient": Gradient,
    }
    for constructor in (
        "Rect", "Ellipse", "Line", "Arrow", "Path", "Text", "Code", "Math", "Image", "Drawing", "Group",
        "Row", "Column", "Col", "Component",
    ):
        names[constructor] = getattr(scene, constructor)
    names.update(_export_bindings(ctx))
    return names


# Every name the console binds, which project code imports from `fairyflow` (feature 029, R-06).
_CONSOLE_NAMES = frozenset({
    "scene", "sel", "project", "slide", "playhead", "cue", "paste", "grid", "Node",
    "Collection", "expr", "ff", "fill", "rel", "gradient", "Gradient", "Rect", "Ellipse", "Line", "Arrow", "Path",
    "Text", "Code", "Math", "Image", "Drawing", "Group", "Row", "Column", "Col", "Component",
    "export_package", "export_pdf", "ExportError", "undo", "redo", "reload_prologue",
})

# The names of the command, generator or load that is running, which the names imported from
# `fairyflow` look up each time they are used.
_CURRENT: dict = {}


@contextlib.contextmanager
def _using(names: dict):
    """Makes `names` what imported console names refer to, and puts the earlier ones back."""
    before = dict(_CURRENT)
    _set_current(names)
    try:
        yield
    finally:
        _set_current(before)


def _set_current(names: dict) -> None:
    _CURRENT.clear()
    _CURRENT.update(names)


def _unwrap(value):
    """The object behind a name imported from `fairyflow`; any other value as it is."""
    return value._live_target() if type(value) is _Live else value


def element_names(ctx: Context) -> dict:
    """The elements of the current scene by name, for the names that belong to one element. Used
    where a plain mapping is needed, as in the preview; the console looks names up as it runs
    (`runtime.ConsoleGlobals`)."""
    current = ctx.doc.current_scene()
    seen: dict[str, list[str]] = {}
    for element, name in ((e, n) for n, e in ctx.doc.element_names(current)):
        seen.setdefault(name, []).append(element)
    # Every element is also known by its ID, as in the console; a name wins over an ID.
    found = {
        element: Element(ctx, current, element) for element in ctx.doc.all_element_ids(current)
    }
    found.update(
        {name: Element(ctx, current, ids[0]) for name, ids in seen.items() if len(ids) == 1}
    )
    return found


# Names this module uses only while its code runs, from modules that also need it: the
# package gives them to it once every module is loaded (see `__init__.py`).
_LATE = {
    "collection": ('Collection', '_paste_function',),
    "element": ('Element',),
    "scene": ('SceneRef', 'Scenes',),
    "styles": ('Styles',),
    "timeline": ('Playhead',),
    "variables": ('Constants', 'Vars',),
}
