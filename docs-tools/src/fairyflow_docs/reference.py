"""Generates the API reference from the console API's docstrings (research R10).

The console binds its names per scene at run time. For example, `Rect` is the
method `SceneRef.Rect` and `sel` is a `Collection`. The reference therefore
documents names as users type them, not as Python class paths.
"""

from __future__ import annotations

import inspect
from dataclasses import dataclass, field
from pathlib import Path


@dataclass
class Entry:
    name: str
    kind: str  # "function" | "method" | "property" | "read-only property" | "constructor"
    signature: str
    doc: str | None


@dataclass
class Page:
    slug: str
    title: str
    intro: str
    cls: type | None = None
    # Top-level names documented on this page: name -> (kind, callable or None, note)
    names: dict = field(default_factory=dict)


def _signature(func, drop_first: bool) -> str:
    try:
        signature = inspect.signature(func)
    except (TypeError, ValueError):
        return "(...)"
    params = list(signature.parameters.values())
    if drop_first and params:
        params = params[1:]
    clean = [p.replace(annotation=inspect.Parameter.empty) for p in params]
    return str(signature.replace(parameters=clean, return_annotation=inspect.Signature.empty))


def class_entries(cls: type) -> list[Entry]:
    """The public members of `cls`, including inherited ones, but not object's."""
    entries = []
    for name in sorted(dir(cls)):
        if name.startswith("_") or not any(name in vars(k) for k in cls.__mro__ if k is not object):
            continue
        attr = inspect.getattr_static(cls, name)
        if isinstance(attr, property):
            kind = "property" if attr.fset is not None else "read-only property"
            entries.append(Entry(name, kind, "", inspect.getdoc(attr) if attr.__doc__ else None))
        elif isinstance(attr, staticmethod):
            entries.append(Entry(name, "method", _signature(attr.__func__, False), inspect.getdoc(attr.__func__)))
        elif isinstance(attr, classmethod):
            entries.append(Entry(name, "method", _signature(attr.__func__, True), inspect.getdoc(attr.__func__)))
        elif inspect.isfunction(attr):
            entries.append(Entry(name, "method", _signature(attr, True), attr.__doc__ and inspect.getdoc(attr)))
    return entries


def _entry_markdown(prefix: str, entry: Entry) -> str:
    call = f"{entry.name}{entry.signature}" if entry.kind in ("method", "function", "constructor") else entry.name
    anchor = f"{prefix}-{entry.name}".lower().replace("_", "-")
    doc = entry.doc or "!!! todo \"Not documented yet\""
    return f"### `{call}` {{#{anchor}}}\n\n*{entry.kind}*\n\n{doc}\n"


def page_entries(page: Page) -> list[Entry]:
    entries = []
    for name, (kind, func, note) in page.names.items():
        if func is None:
            entries.append(Entry(name, kind, "", note))
        else:
            params = list(inspect.signature(func).parameters)
            drop = kind == "constructor" or (params[:1] == ["self"])
            entries.append(Entry(name, kind, _signature(func, drop), func.__doc__ and inspect.getdoc(func)))
    if page.cls is not None:
        entries.extend(class_entries(page.cls))
    return entries


def render_page(page: Page) -> str:
    parts = [f"# {page.title}\n", page.intro.strip() + "\n"]
    if page.cls is not None and page.cls.__doc__:
        parts.append(inspect.getdoc(page.cls) + "\n")
    for entry in page_entries(page):
        parts.append(_entry_markdown(page.slug, entry))
    return "\n".join(parts)


def missing_docstrings(pages: list[Page]) -> list[str]:
    missing = []
    for page in pages:
        owner = page.title
        if page.cls is not None and not page.cls.__doc__:
            missing.append(owner)
        for entry in page_entries(page):
            if not entry.doc:
                missing.append(f"{owner}.{entry.name}" if page.cls is not None else entry.name)
    return sorted(set(missing))


def index_markdown(pages: list[Page]) -> str:
    lines = [
        "# API reference\n",
        (
            "Every name the console offers, generated from the same docstrings that "
            "`help()` shows in the console. For a guided tour, see the [API tour](../api-tour.md).\n"
        ),
    ]
    for page in pages:
        lines.append(f"- [{page.title}]({page.slug}.md): {page.intro.strip().splitlines()[0]}")
    return "\n".join(lines) + "\n"


def generate(pages: list[Page], out_dir: Path) -> list[str]:
    """Writes the reference pages into `out_dir` and returns undocumented names."""
    out_dir.mkdir(parents=True, exist_ok=True)
    for old in out_dir.glob("*.md"):
        old.unlink()
    (out_dir / "index.md").write_text(index_markdown(pages))
    for page in pages:
        (out_dir / f"{page.slug}.md").write_text(render_page(page))
    return missing_docstrings(pages)


CONSTRUCTORS = ("Rect", "Ellipse", "Line", "Arrow", "Path", "Text", "Code", "Image", "Drawing", "Group", "Row", "Column", "Col")


def console_pages() -> list[Page]:
    """The reference layout for FairyFlow's console API."""
    from fairyflow.console import api, runtime
    from fairyflow.console import gradient as gradient_module

    top = {
        "scene": ("read-only property", None, "The current scene. See [Scene](scene.md)."),
        "sel": ("read-only property", None, "The canvas selection, as a collection. See [Collections](collection.md)."),
        "project": ("read-only property", None, "The open project. See [Project](project.md)."),
        "slide": ("read-only property", None, "The slide's own box, for expressions such as `title.center = slide.ref.center`. See [Slide](slide.md)."),
        "playhead": ("read-only property", None, "Where the current scene is shown. See [Playhead](playhead.md)."),
        "cue": ("function", api._cue_function(None), None),
        "paste": ("function", api._paste_function(None), None),
        "export_package": ("function", api._export_package_function(None), None),
        "export_pdf": ("function", api._export_pdf_function(None), None),
        "ExportError": ("constructor", None, "Raised when an export writes nothing: its message lists every missing image and font and every Python function that failed."),
        "grid": ("function", api.SceneRef.grid, None),
        "Node": ("constructor", api.Node, None),
        "rel": ("constructor", api.rel, None),
        "gradient": ("constructor", gradient_module.gradient, None),
        "Collection": ("constructor", None, "`Collection(elements)` builds a collection from an iterable of elements and collections, such as `Collection(e for e in scene.all_elements if e.kind == \"text\")`, so a member can be set on all of them at once. See [Collections](collection.md)."),
        "undo": ("function", runtime.Runtime._undo, None),
        "redo": ("function", runtime.Runtime._redo, None),
        "reload_prologue": ("function", runtime.Runtime._reload_prologue, None),
    }
    for name in CONSTRUCTORS:
        top[name] = ("constructor", getattr(api.SceneRef, name), None)
    return [
        Page("names", "Top-level names", "The names every command starts with, plus element constructors and every element ID of the current scene.", names=top),
        Page("scene", "Scene", "The current scene (`scene`) and other scenes from `project.scenes`.", cls=api.SceneRef),
        Page("element", "Element", "An element of a scene: what constructors return and what element IDs name.", cls=api.Element),
        Page("collection", "Collections", "Several elements at once: `sel`, `scene.find(...)` and generator results.", cls=api.Collection),
        Page("part", "Part", "A tag or some lines of a text or code element, for expressions and highlights.", cls=api.Part),
        Page("node", "Node", "One node of a path or arrow, from `p.nodes[i]`, and the `Node` value for `Path()`.", cls=api.NodeRef),
        Page("point", "Point", "A point in slide pixels, such as `box.center` or `arrow.end`.", cls=api.Point),
        Page("segment", "Segment", "One span between cues, from `scene.segments`.", cls=api.Segment),
        Page("segments", "Segments", "The segments of a scene, by number or cue name.", cls=api.Segments),
        Page("playhead", "Playhead", "The playhead of the current scene.", cls=api.Playhead),
        Page("project", "Project", "The open project: scenes, styles, constants, resolution and external editors.", cls=api.Project),
        Page("styles", "Styles", "The project's styles, as `project.styles`. See [Styles](../guides/styles.md).", cls=api.Styles),
        Page("style", "Style", "One style, such as `project.styles.connector`.", cls=api.Style),
        Page("scenes", "Scenes", "The project's scenes, in order.", cls=api.Scenes),
        Page("slide", "Slide", "The slide's own box.", cls=api.Slide),
    ]


def generate_console_reference(out_dir: Path) -> list[str]:
    return generate(console_pages(), out_dir)
