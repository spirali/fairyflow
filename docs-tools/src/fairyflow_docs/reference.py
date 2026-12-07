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
    kind: str  # "function" | "method" | "property" | "read-only property" | "attribute" | "constructor" | "constant"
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
    # More classes, each in a section of its own after the page's own entries.
    more: tuple = ()
    # Markdown written after the intro, for pages that are not made of entries.
    body: str = ""
    # A table of the entries, with the first sentence of each, before them.
    summary: bool = False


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


def _slot_doc(cls: type, name: str) -> str | None:
    """The docstring of a slot, from a `__slots__` dict as `help()` reads it."""
    for klass in cls.__mro__:
        slots = vars(klass).get("__slots__")
        if isinstance(slots, dict) and name in slots:
            return inspect.cleandoc(slots[name]) if slots[name] else None
    return None


def class_entries(cls: type) -> list[Entry]:
    """The public members of `cls`, including inherited ones, but not object's."""
    entries = []
    for name in sorted(dir(cls)):
        if name.startswith("_") or not any(name in vars(k) for k in cls.__mro__ if k is not object):
            continue
        attr = inspect.getattr_static(cls, name)
        if inspect.ismemberdescriptor(attr):
            entries.append(Entry(name, "attribute", "", _slot_doc(cls, name)))
        elif isinstance(attr, property):
            kind = "property" if attr.fset is not None else "read-only property"
            entries.append(Entry(name, kind, "", inspect.getdoc(attr) if attr.__doc__ else None))
        elif isinstance(attr, staticmethod):
            entries.append(Entry(name, "method", _signature(attr.__func__, False), inspect.getdoc(attr.__func__)))
        elif isinstance(attr, classmethod):
            entries.append(Entry(name, "method", _signature(attr.__func__, True), inspect.getdoc(attr.__func__)))
        elif inspect.isfunction(attr):
            entries.append(Entry(name, "method", _signature(attr, True), attr.__doc__ and inspect.getdoc(attr)))
    return entries


def _entry_markdown(prefix: str, entry: Entry, used: set | None = None) -> str:
    anchor = _anchor(prefix, entry.name, used or set())
    doc = entry.doc or "!!! todo \"Not documented yet\""
    if entry.kind in ("method", "function", "constructor") and entry.signature:
        # The heading, which the page's table of contents lists, gets the bare name; the full
        # signature follows as code.
        signature = f"{entry.name}{entry.signature}"
        return f"### `{entry.name}()` {{#{anchor}}}\n\n*{entry.kind}*\n\n```python\n{signature}\n```\n\n{doc}\n"
    return f"### `{entry.name}` {{#{anchor}}}\n\n*{entry.kind}*\n\n{doc}\n"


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


def _first_sentence(doc: str | None) -> str:
    text = " ".join((doc or "").split("\n\n")[0].split())
    end = text.find(". ")
    return text if end < 0 else text[: end + 1]


def _anchor(prefix: str, name: str, lowercase_names: set[str]) -> str:
    """An entry's anchor. `ff.Color` and `ff.color()` would share one; the function keeps it."""
    anchor = f"{prefix}-{name}".lower().replace("_", "-")
    if name[:1].isupper() and anchor in lowercase_names:
        anchor += "-type"
    return anchor


def _lowercase_anchors(prefix: str, entries: list[Entry]) -> set[str]:
    return {f"{prefix}-{e.name}".lower().replace("_", "-") for e in entries if not e.name[:1].isupper()}


def _summary_table(slug: str, entries: list[Entry]) -> str:
    used = _lowercase_anchors(slug, entries)
    rows = [f"| [`{e.name}`](#{_anchor(slug, e.name, used)}) | {_first_sentence(e.doc)} |" for e in entries]
    return "| Name | What it does |\n|---|---|\n" + "\n".join(rows) + "\n"


def render_page(page: Page) -> str:
    parts = [f"# {page.title}\n", page.intro.strip() + "\n"]
    if page.body:
        parts.append(page.body.strip() + "\n")
    if page.cls is not None and page.cls.__doc__:
        parts.append(inspect.getdoc(page.cls) + "\n")
    entries = page_entries(page)
    if page.summary:
        parts.append(_summary_table(page.slug, entries))
    used = _lowercase_anchors(page.slug, entries)
    for entry in entries:
        parts.append(_entry_markdown(page.slug, entry, used))
    for cls in page.more:
        name = public_name(cls)
        parts.append(f"## {name} {{#{page.slug}-{name.lower()}}}\n")
        if cls.__doc__:
            parts.append(inspect.getdoc(cls) + "\n")
        for entry in class_entries(cls):
            parts.append(_entry_markdown(f"{page.slug}-{name}", entry))
    return "\n".join(parts)


# Classes that the stub and the console know by another name.
PUBLIC_NAMES = {"ColorValue": "Color", "SceneRef": "Scene", "NodeRef": "Node"}


def public_name(cls: type) -> str:
    return PUBLIC_NAMES.get(cls.__name__, cls.__name__)


def _data_attributes(cls: type) -> list[str]:
    """Public class attributes that are not properties or methods: constants such as `ff.pi`,
    which `class_entries` cannot document from a docstring."""
    found = set()
    for klass in cls.__mro__:
        if klass in (object, str) or issubclass(klass, BaseException) and klass.__module__ == "builtins":
            continue
        for name, attr in vars(klass).items():
            if name.startswith("_") or name in ("__slots__",):
                continue
            if isinstance(attr, (property, staticmethod, classmethod)) or inspect.isfunction(attr) \
                    or inspect.ismemberdescriptor(attr):
                continue
            found.add(name)
    return sorted(found)


def missing_docstrings(pages: list[Page]) -> list[str]:
    missing = []
    for page in pages:
        owner = page.title
        if page.cls is not None and not page.cls.__doc__:
            missing.append(owner)
        for entry in page_entries(page):
            if not entry.doc:
                missing.append(f"{owner}.{entry.name}" if page.cls is not None else entry.name)
        if page.cls is not None:
            missing.extend(f"{owner}.{n}" for n in _data_attributes(page.cls) if n not in page.names)
        for cls in page.more:
            name = public_name(cls)
            if not cls.__doc__:
                missing.append(name)
            missing.extend(f"{name}.{e.name}" for e in class_entries(cls) if not e.doc)
            missing.extend(f"{name}.{n}" for n in _data_attributes(cls))
    return sorted(set(missing))


def undocumented(pages: list[Page], public: set[str]) -> list[str]:
    """The public names (console names, `ff` members and classes) that no page documents."""
    covered = set()
    for page in pages:
        covered.update(page.names)
        for cls in (page.cls, *page.more):
            if cls is not None:
                covered.add(cls.__name__)
                covered.add(public_name(cls))
                if page.slug == "ff":
                    covered.update(e.name for e in class_entries(cls))
    return sorted(f"{name} (not in the reference)" for name in public - covered)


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


def generate(pages: list[Page], out_dir: Path, public: set[str] = frozenset()) -> list[str]:
    """Writes the reference pages into `out_dir` and returns undocumented names: those without a
    docstring, and the `public` names that no page documents."""
    out_dir.mkdir(parents=True, exist_ok=True)
    for old in out_dir.glob("*.md"):
        old.unlink()
    (out_dir / "index.md").write_text(index_markdown(pages))
    for page in pages:
        (out_dir / f"{page.slug}.md").write_text(render_page(page))
    return missing_docstrings(pages) + undocumented(pages, set(public))


CONSTRUCTORS = (
    "Rect", "Ellipse", "Line", "Arrow", "Path", "Text", "Code", "Math", "Image", "Drawing", "Group",
    "Row", "Column", "Col", "Component",
)


def _language_page() -> Page:
    """The expression language: what an expression can use, with the functions from their table."""
    from fairyflow.console.expr import LANGUAGE_FUNCTIONS

    rows = "\n".join(
        f"| `{name}({params})` | {doc} |" for name, (params, doc) in LANGUAGE_FUNCTIONS.items()
    )
    body = f"""
Expressions are what a property is bound to: typed after `=` in the properties panel, given to
`expr("...")`, or built from `.ref` values in the console. They are a small language of their own,
evaluated the same way in the editor, exports and the player. See [Expressions](../guides/expressions.md)
for how to use them.

## Values and operators

Numbers, points such as `(10, 20)`, colors such as `"#ff8800"`, text in quotes, `true` and
`false`. Operators: `+ - * / %`, comparisons `== != < <= > >=`, and `and`, `or`, `not`.
Points add and subtract, and multiply or divide by a number.

## Names

| Name | What it is |
|---|---|
| `title`, `card.title` | An element by name, and a child through its group. A bare name is looked up in the enclosing groups, then the scene. |
| `ids.rect3` | Any element by its ID, wherever it is in the scene. |
| `self`, `parent` | The element the expression belongs to, and its group. |
| `slide` | The slide's own box. |
| a constant's name | A constant from `project.toml`. See [Project files](../guides/project-files.md#constants). |
| a variable's name | A variable of an enclosing group or the slide. See [Variables](../guides/variables.md). |
| `fill`, `rel(f)` | For `w` and `h`: the parent's whole content box, and a fraction of it. |
| `scene.step`, `scene.steps`, `scene.progress` | Where playback is in this scene: the step (segment) from 0, how many there are, and 0 to 1 through the scene. |
| `deck.scene`, `deck.scenes`, `deck.step`, `deck.steps`, `deck.progress` | The same over the whole presentation. See [Steps and progress](../guides/expressions.md#steps-and-progress). |

## Members of an element

| Member | What it is |
|---|---|
| `x y w h` | Position and size. |
| `left right top bottom center_x center_y` | Edges and middle lines. |
| `center top_left top_right bottom_left bottom_right left_center right_center top_center bottom_center` | Anchors, as points. |
| `point(fx, fy)` | The point at fractions of the box: `point(0.5, 1)` is the bottom center. |
| `edge_toward(p, gap)` | Where a line toward the point `p` leaves the outline, `gap` beyond it. |
| `tag("name")`, `line(n)` | The box of a tag, or of line `n`, of a text or code element. |
| `start end at(t) tangent(t)` | Of an open path or arrow: its ends, and the point and direction `t` of the way along. |
| `params.name`, `ports.name`, `outputs.name` | Of a component. See [Programmable components](../guides/components.md). |
| `outputs.previous.name`, `outputs.at_end(n).name` | A component output at the end of the segment before, or of segment `n` (a number from 1 or a cue name). |

Members are in the reader's own coordinates, so a binding inside a group reads positions in
that group.

## Functions

| Function | Value |
|---|---|
{rows}
| `if(condition, a, b)` | `a` when `condition` holds, else `b`; only the chosen branch is evaluated. |
| `str(value)` | The value as text. |
| `color(text)` | The text as a color. |

Every function is also in the console as `ff.<name>()`: see [ff](ff.md). An expression can also
call a Python function registered with `@ff.function`; see
[Python functions](../guides/expressions.md#python-functions).
"""
    return Page("expressions", "Expression language", "What an expression can use: names, members, operators and functions.", body=body)


def console_pages() -> list[Page]:
    """The reference layout for FairyFlow's console API."""
    from fairyflow.console import api, components, expr, runtime
    from fairyflow.console import gradient as gradient_module

    top = {
        "scene": ("read-only property", None, "The current scene. See [Scene](scene.md)."),
        "sel": ("read-only property", None, "The canvas selection, as a collection. See [Collections](collection.md)."),
        "project": ("read-only property", None, "The open project. See [Project](project.md)."),
        "slide": ("read-only property", None, "The slide's own box, for expressions such as `title.center = slide.ref.center`. See [Slide](slide.md)."),
        "playhead": ("read-only property", None, "Where the current scene is shown. See [Playhead](playhead.md)."),
        "ff": ("read-only property", None, "The expression functions and the decorators for Python functions and components: `ff.sin()`, `@ff.component`. Project code writes `import fairyflow as ff`. See [ff](ff.md)."),
        "cue": ("function", api._cue_function(None), None),
        "paste": ("function", api._paste_function(None), None),
        "expr": ("function", expr.expr, None),
        "fill": ("constant", None, "For `w` and `h`: the whole content box of the parent, as in `rect.w = fill` or `rect.w = fill - 40`. `rect.w = \"fill\"` works too. See [Sizes](../guides/expressions.md#sizes-fill-and-rel)."),
        "rel": ("constructor", expr.rel, None),
        "gradient": ("constructor", gradient_module.gradient, None),
        "Gradient": ("constructor", None, "The type of what `gradient()` makes. See [Values](values.md#values-gradient)."),
        "export_package": ("function", api._export_package_function(None), None),
        "export_pdf": ("function", api._export_pdf_function(None), None),
        "ExportError": ("constructor", None, "Raised when an export writes nothing: its message lists every missing image and font and every Python function that failed."),
        "grid": ("function", api.SceneRef.grid, None),
        "Node": ("constructor", api.Node, None),
        "Collection": ("constructor", None, "`Collection(elements)` builds a collection from an iterable of elements and collections, such as `Collection(e for e in scene.all_elements if e.kind == \"text\")`, so a member can be set on all of them at once. See [Collections](collection.md)."),
        "undo": ("function", runtime.Runtime._undo, None),
        "redo": ("function", runtime.Runtime._redo, None),
        "reload_prologue": ("function", runtime.Runtime._reload_prologue, None),
    }
    constructors = {name: ("constructor", getattr(api.SceneRef, name), None) for name in CONSTRUCTORS}
    namespace = type(expr.ff)
    ff_constants = {
        "pi": ("constant", None, "π, for angles in radians."),
        "tau": ("constant", None, "2π, a full turn in radians."),
        "BUILTIN_FUNCTIONS": ("constant", None, "The names of the expression language's own functions, which a registered Python function cannot take."),
        "Color": ("constructor", None, inspect.getdoc(expr.ColorValue) + " Use it as a parameter type: `tint: ff.Color = \"#f80\"`."),
        "GenContext": ("constructor", None, "The type of a generator's first parameter, for `c: ff.GenContext`. See [Components](components.md#components-gencontext)."),
        "CycleError": ("constructor", None, inspect.getdoc(namespace.CycleError) or "Raised when expressions depend on each other in a circle."),
    }
    pages = [
        Page("constructors", "Element constructors", "`Rect`, `Text`, `Code`, `Math`, `Image`, `Group` and the others: the names that create elements in the current scene. Each returns the new [element](element.md).", names=constructors, summary=True),
        Page("names", "Top-level names", "The names every command starts with besides the [constructors](constructors.md), plus every element ID and name of the current scene.", names=top, summary=True),
        Page("scene", "Scene", "The current scene (`scene`) and other scenes from `project.scenes`.", cls=api.SceneRef),
        Page("element", "Element", "An element of a scene: what constructors return and what element IDs name.", cls=api.Element),
        Page("collection", "Collections", "Several elements at once: `sel`, `scene.find(...)` and generator results.", cls=api.Collection),
        Page("part", "Part", "A tag or some lines of a text or code element, for expressions and highlights.", cls=api.Part),
        Page("node", "Node", "One node of a path or arrow, from `p.nodes[i]`, and the `Node` value for `Path()`.", cls=api.NodeRef, more=(api.NodeList,)),
        Page("point", "Point", "A point in slide pixels, such as `box.center` or `arrow.end`.", cls=api.Point),
        Page("segment", "Segment", "One span between cues, from `scene.segments`.", cls=api.Segment),
        Page("segments", "Segments", "The segments of a scene, by number or cue name.", cls=api.Segments),
        Page("playhead", "Playhead", "The playhead of the current scene.", cls=api.Playhead),
        Page("components", "Components", "A component's generator context `c`, and `params`, `ports` and `outputs` of a placed component. See [Programmable components](../guides/components.md).", more=(components.GenContext, api.Params, api.Param, api.Ports, api.PortPoint, api.Outputs, components.Range)),
        Page("variables", "Variables and constants", "Group and slide variables (`g.vars`, `slide.vars`) and the project's constants (`project.constants`). See [Variables](../guides/variables.md).", more=(api.Vars, api.Var, api.Constants)),
        Page("values", "Values", "Values that properties take and give: expressions, gradients, and how a property gets its value (`element.definition(prop)`).", more=(expr.Expr, gradient_module.Gradient, expr.Definition, expr.Const, expr.Keys, expr.Bound)),
        _language_page(),
        Page("ff", "ff", "The `ff` namespace.", cls=namespace, names=ff_constants),
        Page("project", "Project", "The open project: scenes, styles, constants, resolution and external editors.", cls=api.Project),
        Page("styles", "Styles", "The project's styles, as `project.styles`. See [Styles](../guides/styles.md).", cls=api.Styles),
        Page("style", "Style", "One style, such as `project.styles.connector`.", cls=api.Style),
        Page("scenes", "Scenes", "The project's scenes, in order.", cls=api.Scenes),
        Page("slide", "Slide", "The slide's own box.", cls=api.Slide),
    ]
    return sorted(pages, key=lambda page: PAGE_ORDER.index(page.slug))


# The order of the pages in the reference index, the same as in zensical.toml's nav.
PAGE_ORDER = [
    "constructors", "names", "expressions", "ff",
    "scene", "scenes", "element", "collection", "part", "node", "point",
    "segment", "segments", "playhead",
    "components", "variables", "values",
    "project", "styles", "style", "slide",
]


def public_names() -> set[str]:
    """Everything a console user or project code can name: the console's names, the members of
    `ff`, and the classes of the generated stub (`python/fairyflow/__init__.pyi`)."""
    import re

    import fairyflow
    from fairyflow.console import expr
    from fairyflow.console.api.project import _CONSOLE_NAMES

    names = set(_CONSOLE_NAMES)
    names.update(n for n in vars(type(expr.ff)) if not n.startswith("_"))
    stub = Path(fairyflow.__file__).with_name("__init__.pyi").read_text()
    stub_classes = set(re.findall(r"^class (\w+)", stub, re.MULTILINE))
    return names | stub_classes


def generate_console_reference(out_dir: Path) -> list[str]:
    return generate(console_pages(), out_dir, public_names())
