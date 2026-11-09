"""The console's command language: thin objects over the document copy.

Objects hold only IDs and look everything up in the current command's copy, so
references stay valid across commands and fail clearly once their target is gone.
"""

from collections import Counter
from typing import NamedTuple


class ElementData(NamedTuple):
    id: str
    name: str | None
    kind: str
    x: float
    y: float
    w: float
    h: float
    fill: str
    stroke_color: str | None
    stroke_width: float
    corner_radius: float


def _number(value: float) -> float | int:
    return int(value) if float(value).is_integer() else value


class Context:
    """State shared by the console's objects for the running command."""

    def __init__(self):
        self.doc = None
        self.counts: Counter = Counter()
        self.touched: list[tuple[str, str]] = []
        self.created: set[tuple[str, str]] = set()
        self.request: str | None = None
        self.open_scene: str | None = None

    def begin(self, doc) -> None:
        self.doc = doc
        self.counts = Counter()
        self.touched = []
        self.created = set()
        self.request = None
        self.open_scene = None

    def touch(self, scene: str, element: str, action: str) -> None:
        self.touched.append((scene, element))
        self.counts[action] += 1

    def summary(self) -> str | None:
        parts = []
        for action, count in self.counts.items():
            noun = "scene" if action.endswith(" scene") else "element"
            verb = action.removesuffix(" scene")
            parts.append(f"{verb} {count} {noun}{'' if count == 1 else 's'}")
        return ", ".join(parts) or None


class Element:
    __slots__ = ("_ctx", "_scene", "_id")

    def __init__(self, ctx: Context, scene: str, element: str):
        self._ctx = ctx
        self._scene = scene
        self._id = element

    def _data(self) -> ElementData:
        return ElementData(*self._ctx.doc.element(self._scene, self._id))

    def _write(self, action: str = "changed", **changes) -> None:
        data = self._data()._asdict()
        data.update(changes)
        stroke = None
        if data["stroke_color"] is not None:
            stroke = (data["stroke_color"], data["stroke_width"])
        self._ctx.doc.set_rect(
            self._scene,
            self._id,
            data["x"],
            data["y"],
            data["w"],
            data["h"],
            data["fill"],
            stroke,
            data["corner_radius"],
        )
        self._ctx.touch(self._scene, self._id, action)

    @property
    def id(self) -> str:
        return self._id

    @property
    def kind(self) -> str:
        return self._data().kind

    @property
    def scene(self) -> "SceneRef":
        return SceneRef(self._ctx, self._scene)

    @property
    def x(self):
        return _number(self._data().x)

    @x.setter
    def x(self, value):
        self._write(x=value)

    @property
    def y(self):
        return _number(self._data().y)

    @y.setter
    def y(self, value):
        self._write(y=value)

    @property
    def w(self):
        return _number(self._data().w)

    @w.setter
    def w(self, value):
        self._write(w=value)

    @property
    def h(self):
        return _number(self._data().h)

    @h.setter
    def h(self, value):
        self._write(h=value)

    @property
    def corner_radius(self):
        return _number(self._data().corner_radius)

    @corner_radius.setter
    def corner_radius(self, value):
        self._write(corner_radius=value)

    @property
    def fill(self) -> str:
        return self._data().fill

    @fill.setter
    def fill(self, value: str):
        self._write(fill=value)

    @property
    def stroke(self):
        data = self._data()
        if data.stroke_color is None:
            return None
        return (data.stroke_color, _number(data.stroke_width))

    @stroke.setter
    def stroke(self, value):
        if value is None:
            self._write(stroke_color=None, stroke_width=0)
        else:
            color, width = value
            self._write(stroke_color=color, stroke_width=width)

    @property
    def name(self) -> str | None:
        return self._data().name

    @name.setter
    def name(self, value: str | None):
        self._ctx.doc.rename_element(self._scene, self._id, value)
        self._ctx.touch(self._scene, self._id, "renamed")

    def move(self, dx, dy) -> None:
        data = self._data()
        self._ctx.doc.set_position(self._scene, self._id, data.x + dx, data.y + dy)
        self._ctx.touch(self._scene, self._id, "moved")

    def delete(self) -> None:
        self._ctx.touch(self._scene, self._id, "deleted")
        self._ctx.doc.remove_element(self._scene, self._id)

    def __eq__(self, other) -> bool:
        return (
            isinstance(other, Element)
            and (self._scene, self._id) == (other._scene, other._id)
        )

    def __hash__(self) -> int:
        return hash((self._scene, self._id))

    def __repr__(self) -> str:
        return f"<{self.kind} {self._id}>"


class Collection:
    __slots__ = ("_elements",)

    def __init__(self, elements):
        self._elements = list(elements)

    def find(self, predicate) -> "Collection":
        return Collection(e for e in self._elements if predicate(e))

    def move(self, dx, dy) -> None:
        for element in self._elements:
            element.move(dx, dy)

    def delete(self) -> None:
        for element in self._elements:
            element.delete()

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
    __slots__ = ("_ctx", "_id")

    def __init__(self, ctx: Context, scene: str):
        self._ctx = ctx
        self._id = scene

    @property
    def id(self) -> str:
        return self._id

    @property
    def name(self) -> str:
        return self._ctx.doc.scene_name(self._id)

    @name.setter
    def name(self, value: str):
        self._ctx.doc.rename_scene(self._id, value)
        self._ctx.counts["renamed scene"] += 1

    @property
    def elements(self) -> Collection:
        ids = self._ctx.doc.element_ids(self._id)
        return Collection(Element(self._ctx, self._id, e) for e in ids)

    def find(self, predicate) -> Collection:
        return self.elements.find(predicate)

    def pick(self, *names: str) -> Collection:
        by_name = dict(self._ctx.doc.element_names(self._id))
        known = set(self._ctx.doc.element_ids(self._id))
        picked = []
        for name in names:
            element = by_name.get(name, name)
            if element not in known:
                raise LookupError(f"no element called {name}")
            picked.append(Element(self._ctx, self._id, element))
        return Collection(picked)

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
        element = self._ctx.doc.insert_rect(
            self._id, x, y, w, h, fill, stroke, stroke_width, corner_radius, name
        )
        self._ctx.created.add((self._id, element))
        self._ctx.counts["created"] += 1
        return Element(self._ctx, self._id, element)

    def open(self) -> None:
        self._ctx.doc.scene_name(self._id)
        self._ctx.open_scene = self._id

    def duplicate(self, name=None, history=False) -> "SceneRef":
        scene = self._ctx.doc.duplicate_scene(self._id, name, history)
        self._ctx.counts["duplicated scene"] += 1
        return SceneRef(self._ctx, scene)

    def move_to(self, index: int) -> None:
        self._ctx.doc.move_scene(self._id, index)
        self._ctx.counts["moved scene"] += 1

    def delete(self) -> None:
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
    __slots__ = ("_ctx",)

    def __init__(self, ctx: Context):
        self._ctx = ctx

    @property
    def scenes(self) -> Scenes:
        return Scenes(self._ctx)

    @property
    def resolution(self) -> tuple[int, int]:
        return tuple(self._ctx.doc.resolution())

    def add_scene(self, name=None) -> SceneRef:
        scene = self._ctx.doc.add_scene(self._ctx.doc.current_scene(), name)
        self._ctx.counts["added scene"] += 1
        return SceneRef(self._ctx, scene)

    def __repr__(self) -> str:
        return f"<project with {len(self.scenes)} scenes>"


def bindings(ctx: Context) -> dict:
    """The names every command starts with, for the current scene."""
    current = ctx.doc.current_scene()
    scene = SceneRef(ctx, current)
    names = {
        "scene": scene,
        "sel": Collection(Element(ctx, current, e) for e in ctx.doc.selection()),
        "project": Project(ctx),
        "Rect": scene.Rect,
    }
    for element in ctx.doc.element_ids(current):
        names[element] = Element(ctx, current, element)
    for name, element in ctx.doc.element_names(current):
        names[name] = Element(ctx, current, element)
    return names
